//! Native popup with a dark owner-drawn surface. Windows handles keyboard
//! navigation, submenu tracking, capture and dismissal.
use crate::{branding, recents, sdk::DeviceStatus};
use eframe::egui::{Context, ViewportCommand};
use std::{
    cell::RefCell,
    collections::VecDeque,
    path::PathBuf,
    ptr::{null, null_mut},
    rc::Rc,
    time::{Duration, Instant},
};
use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use windows_sys::{
    Win32::{
        Foundation::*,
        Graphics::Gdi::*,
        UI::{
            Accessibility::*,
            Controls::*,
            HiDpi::*,
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    },
    w,
};

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Show,
    New,
    Open,
    Recent(PathBuf),
    Convert,
    Refresh,
    Settings,
    Updates,
    About,
    Exit,
}

pub struct Tray {
    icon: TrayIcon,
    light: NotificationLight,
    owner: Rc<Owner>,
}

#[derive(Default)]
struct NotificationLight {
    displayed: Option<bool>,
    retry_at: Option<Instant>,
}

impl NotificationLight {
    fn sync(&mut self, desired: Option<bool>, now: Instant, apply: impl FnOnce() -> bool) {
        if desired == self.displayed {
            self.retry_at = None;
        } else if self.retry_at.is_none_or(|when| now >= when) {
            if apply() {
                self.displayed = desired;
                self.retry_at = None;
            } else {
                // Explorer can briefly reject changes during a shell restart.
                self.retry_at = Some(now + Duration::from_secs(2));
            }
        }
    }
}

// tray-icon dispatches on the thread that created the single notification icon.
// Keep its callback free of handles once that icon has been destroyed.
thread_local! {
    static CURRENT: RefCell<Option<Rc<Owner>>> = const { RefCell::new(None) };
}

struct Owner {
    hwnd: HWND,
    ctx: Context,
    status: RefCell<Option<(Instant, bool, String)>>,
    pending: RefCell<VecDeque<Command>>,
    popup: RefCell<Option<Rc<Popup>>>,
}

const SHOW_MENU: u32 = WM_APP + 81;

impl Tray {
    pub fn new(ctx: &Context) -> Result<Self, String> {
        let icon = notification_icon(None)?;
        let icon = TrayIconBuilder::new()
            .with_icon(icon)
            .with_tooltip(branding::APP_NAME)
            .with_menu_on_left_click(false)
            .with_menu_on_right_click(false)
            .build()
            .map_err(|e| e.to_string())?;
        // A hidden top-level owner can take focus even when Studio is hidden.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        if hwnd.is_null() {
            return Err(std::io::Error::last_os_error().to_string());
        }
        let owner = Rc::new(Owner {
            hwnd,
            ctx: ctx.clone(),
            status: RefCell::default(),
            pending: RefCell::default(),
            popup: RefCell::default(),
        });
        if unsafe { SetWindowSubclass(hwnd, Some(proc), 1, 0) } == 0 {
            return Err("Could not initialise the tray menu.".into());
        }
        CURRENT.set(Some(owner.clone()));
        TrayIconEvent::set_event_handler(Some(on_tray_event));
        Ok(Self {
            icon,
            owner,
            light: NotificationLight::default(),
        })
    }

    pub fn next(&self) -> Option<Command> {
        next_command(&self.owner.pending, &self.owner.ctx)
    }

    pub fn expire_status(&mut self) {
        let mut status = self.owner.status.borrow_mut();
        if status
            .as_ref()
            .is_some_and(|(time, ..)| time.elapsed().as_secs() >= 60)
        {
            status.take();
        } else if self.light.retry_at.is_none() {
            return;
        }
        let connected = status.as_ref().map(|(_, connected, _)| *connected);
        drop(status);
        self.sync_light(connected);
    }

    pub fn set_status(&mut self, status: Option<&DeviceStatus>) {
        self.owner
            .status
            .replace(status.map(|s| (Instant::now(), s.connected, status_line(s))));
        self.sync_light(status.map(|s| s.connected));
    }

    fn sync_light(&mut self, connected: Option<bool>) {
        let now = Instant::now();
        self.light.sync(connected, now, || {
            notification_icon(connected).is_ok_and(|icon| self.icon.set_icon(Some(icon)).is_ok())
        });
        if let Some(when) = self.light.retry_at {
            self.owner
                .ctx
                .request_repaint_after(when.saturating_duration_since(now));
        }
    }
}

fn next_command(pending: &RefCell<VecDeque<Command>>, ctx: &Context) -> Option<Command> {
    let command = pending.borrow_mut().pop_front();
    if !pending.borrow().is_empty() {
        ctx.request_repaint();
    }
    command
}

fn notification_image(state: Option<bool>, edge: u32) -> Result<image::RgbaImage, String> {
    // Overlay the connection light on the lower right of the cassette.
    let mut pixels = image::load_from_memory(crate::studio_icon::PNG)
        .map_err(|e| e.to_string())?
        .into_rgba8();
    let colour = status_colour(state).to_le_bytes();
    for (x, y, pixel) in pixels.enumerate_pixels_mut() {
        let d = (x as i32 - 215).pow(2) + (y as i32 - 191).pow(2);
        if d <= 41 * 41 {
            *pixel = image::Rgba(if d <= 32 * 32 {
                [colour[0], colour[1], colour[2], 255]
            } else {
                [12, 17, 21, 255]
            });
        }
    }
    Ok(image::imageops::resize(
        &pixels,
        edge,
        edge,
        image::imageops::FilterType::Lanczos3,
    ))
}

fn notification_icon(state: Option<bool>) -> Result<Icon, String> {
    let edge = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
    Icon::from_rgba(notification_image(state, edge)?.into_raw(), edge, edge)
        .map_err(|e| e.to_string())
}

#[cfg(test)]
#[test]
fn notification_light_tracks_connection() {
    for edge in [16, 20, 24, 32, 48] {
        for state in [Some(true), Some(false), None] {
            let icon = notification_image(state, edge).unwrap();
            let [red, green, _, alpha] = icon.get_pixel(edge * 215 / 256, edge * 191 / 256).0;
            assert_eq!(alpha, 255);
            match state {
                Some(true) => assert!(green > red + 60),
                Some(false) => assert!(red > green + 60),
                None => assert!(red.abs_diff(green) < 15),
            }
            if let Some(dir) = std::env::var_os("STUDIO_ICON_PREVIEW") {
                icon.save(PathBuf::from(dir).join(format!("tray-{edge}-{red}-{green}.png")))
                    .unwrap();
            }
        }
    }
}

fn status_line(s: &DeviceStatus) -> String {
    if !s.connected {
        return "Disconnected".into();
    }
    let mut parts = vec!["Connected".to_owned()];
    if s.available {
        if let Some(mm) = s.tape_width_mm {
            parts.push(format!("{mm} mm"));
        }
        if let Some(level) = s.battery_percent {
            parts.push(format!("{level}% battery"));
        }
    }
    parts.join("  ·  ")
}

impl Drop for Tray {
    fn drop(&mut self) {
        CURRENT.set(None);
    }
}
impl Drop for Owner {
    fn drop(&mut self) {
        unsafe {
            RemoveWindowSubclass(self.hwnd, Some(proc), 1);
            DestroyWindow(self.hwnd);
        }
    }
}

fn on_tray_event(event: TrayIconEvent) {
    let TrayIconEvent::Click {
        button,
        button_state: MouseButtonState::Up,
        position,
        ..
    } = event
    else {
        return;
    };
    let Some(owner) = CURRENT.with_borrow(Clone::clone) else {
        return;
    };
    match button {
        MouseButton::Left => owner.dispatch(Command::Show),
        // Return to tray-icon before entering the native nested menu loop.
        MouseButton::Right => unsafe {
            PostMessageW(
                owner.hwnd,
                SHOW_MENU,
                position.x as i32 as usize,
                position.y as i32 as isize,
            );
        },
        _ => {}
    }
}

impl Owner {
    fn dispatch(&self, command: Command) {
        if command == Command::Exit {
            self.ctx.send_viewport_cmd(ViewportCommand::Close);
        } else {
            if command != Command::Show {
                self.pending.borrow_mut().push_back(command);
            }
            self.ctx.send_viewport_cmd(ViewportCommand::Visible(true));
            self.ctx
                .send_viewport_cmd(ViewportCommand::Minimized(false));
            self.ctx.send_viewport_cmd(ViewportCommand::Focus);
        }
        self.ctx.request_repaint();
    }

    fn show(&self, mut pt: POINT) {
        if self.popup.borrow().is_some() {
            return;
        }
        let (connected, status) = self
            .status
            .borrow()
            .as_ref()
            .filter(|(time, ..)| time.elapsed().as_secs() < 60)
            .map(|(_, connected, text)| (Some(*connected), text.clone()))
            .unwrap_or_else(|| (None, "Refresh for printer status".into()));
        let monitor = unsafe { MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as _,
            ..Default::default()
        };
        let (mut x, mut y) = (96, 96);
        let mut flags = TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY;
        unsafe {
            GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            if GetMonitorInfoW(monitor, &mut info) != 0 {
                flags |= anchor(&mut pt, info.rcWork, Scale(x).px(6));
            }
        }
        let Some(popup) = Popup::new(Scale(x), connected, status, recents::load()).map(Rc::new)
        else {
            self.dispatch(Command::Show);
            return;
        };
        self.popup.replace(Some(popup.clone()));
        let id = unsafe {
            SetForegroundWindow(self.hwnd);
            let selected = TrackPopupMenuEx(popup.menu.0, flags, pt.x, pt.y, self.hwnd, null());
            PostMessageW(self.hwnd, WM_NULL, 0, 0);
            selected as usize
        };
        self.popup.take();
        if let Some(cmd) = popup
            .rows
            .get(id.wrapping_sub(1))
            .and_then(|row| row.command.clone())
        {
            self.dispatch(cmd);
        }
    }
}

fn anchor(pt: &mut POINT, work: RECT, gap: i32) -> u32 {
    let mut flags = 0;
    if pt.x > work.left + (work.right - work.left) / 2 {
        flags |= TPM_RIGHTALIGN;
    }
    if pt.y > work.top + (work.bottom - work.top) / 2 {
        flags |= TPM_BOTTOMALIGN;
    }
    pt.x = pt.x.max(work.left + gap).min(work.right - gap);
    pt.y = pt.y.max(work.top + gap).min(work.bottom - gap);
    flags
}

unsafe extern "system" fn proc(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // Clone outside the RefCell borrow: TrackPopupMenuEx and GDI can re-enter.
    if let Some(owner) = CURRENT.with_borrow(Clone::clone).filter(|o| o.hwnd == hwnd) {
        if msg == SHOW_MENU {
            owner.show(POINT {
                x: wp as i32,
                y: lp as i32,
            });
            return 0;
        }
        if wp == 0
            && lp != 0
            && let Some(popup) = owner.popup.borrow().clone()
            && let Some(theme) = &popup.theme
        {
            // Windows supplies these structures for owner-drawn menu notifications.
            if msg == WM_MEASUREITEM {
                let m = unsafe { &mut *(lp as *mut MEASUREITEMSTRUCT) };
                if m.CtlType == ODT_MENU
                    && let Some(row) = popup.rows.get(m.itemData.wrapping_sub(1))
                {
                    m.itemWidth = theme.scale.px(254) as u32;
                    m.itemHeight = theme.height(row) as u32;
                    return 1;
                }
            } else if msg == WM_DRAWITEM {
                let d = unsafe { &*(lp as *const DRAWITEMSTRUCT) };
                if d.CtlType == ODT_MENU
                    && let Some(row) = popup.rows.get(d.itemData.wrapping_sub(1))
                {
                    theme.draw(d.hDC, d.rcItem, row, d.itemState & ODS_SELECTED != 0);
                    return 1;
                }
            }
        }
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

struct Menu(HMENU);
impl Drop for Menu {
    fn drop(&mut self) {
        unsafe {
            DestroyMenu(self.0);
        }
    }
}

struct Popup {
    menu: Menu,
    theme: Option<Theme>,
    rows: Vec<Row>,
}

struct Row {
    glyph: &'static str,
    text: String,
    command: Option<Command>,
    kind: Kind,
}

#[derive(PartialEq)]
enum Kind {
    Header(Option<bool>),
    Item,
    Recent(bool),
    Rule,
}

impl Popup {
    fn new(
        scale: Scale,
        connected: Option<bool>,
        status: String,
        paths: Vec<PathBuf>,
    ) -> Option<Self> {
        use Command::*;
        let theme = Theme::new(scale);
        let menu = Menu::new(theme.as_ref())?;
        let root = menu.0;
        let mut p = Self {
            menu,
            theme,
            rows: Vec::new(),
        };
        p.insert(
            root,
            Row {
                glyph: "",
                text: status,
                command: None,
                kind: Kind::Header(connected),
            },
            None,
        )?;
        p.rule()?;
        p.item("\u{e8a7}", "Open editor", Show)?;
        p.item("\u{e710}", "New label", New)?;
        p.item("\u{e8ec}", "Open label…", Open)?;
        let sub = if paths.is_empty() {
            None
        } else {
            let sub = Menu::new(p.theme.as_ref())?;
            for (i, path) in paths.into_iter().enumerate() {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                let text = format!("{}. {}", i + 1, name);
                p.insert(
                    sub.0,
                    Row {
                        glyph: "\u{e8ec}",
                        text,
                        command: Some(Recent(path)),
                        kind: Kind::Item,
                    },
                    None,
                )?;
            }
            Some(sub)
        };
        p.insert(
            root,
            Row {
                glyph: "\u{e81c}",
                text: "Recent labels".into(),
                command: None,
                kind: Kind::Recent(sub.is_some()),
            },
            sub,
        )?;
        p.rule()?;
        p.item("\u{e8ab}", "Convert labels…", Convert)?;
        p.item("\u{e72c}", "Refresh printer", Refresh)?;
        p.item("\u{e713}", "Settings…", Settings)?;
        p.rule()?;
        p.item("\u{e896}", "Check for updates…", Updates)?;
        p.item("\u{e946}", "About", About)?;
        p.rule()?;
        p.item("\u{e711}", "Exit", Exit)?;
        Some(p)
    }

    fn item(&mut self, glyph: &'static str, text: &str, cmd: Command) -> Option<()> {
        self.insert(
            self.menu.0,
            Row {
                glyph,
                text: text.into(),
                command: Some(cmd),
                kind: Kind::Item,
            },
            None,
        )
    }
    fn rule(&mut self) -> Option<()> {
        self.insert(
            self.menu.0,
            Row {
                glyph: "",
                text: String::new(),
                command: None,
                kind: Kind::Rule,
            },
            None,
        )
    }

    fn insert(&mut self, menu: HMENU, row: Row, submenu: Option<Menu>) -> Option<()> {
        // Retain real menu strings for assistive technology and high contrast.
        let label = if matches!(row.kind, Kind::Header(_)) {
            format!("{MODEL} — {}", row.text)
        } else {
            row.text.clone()
        };
        let mut name: Vec<_> = label.replace('&', "&&").encode_utf16().chain([0]).collect();
        let index = self.rows.len() + 1;
        let mut item = MENUITEMINFOW {
            cbSize: size_of::<MENUITEMINFOW>() as _,
            fMask: MIIM_DATA | MIIM_ID | MIIM_STATE | MIIM_FTYPE,
            fState: if row.command.is_none() && submenu.is_none() {
                MFS_DISABLED
            } else {
                MFS_ENABLED
            },
            wID: index as _,
            dwItemData: index,
            dwTypeData: name.as_mut_ptr(),
            ..Default::default()
        };
        if row.kind == Kind::Rule {
            item.fType = MFT_SEPARATOR;
        } else {
            item.fMask |= MIIM_STRING;
        }
        if let Some(sub) = &submenu {
            item.fMask |= MIIM_SUBMENU;
            item.hSubMenu = sub.0;
        }
        if self.theme.is_some() {
            item.fType |= MFT_OWNERDRAW;
            // A disabled item still takes keyboard focus. Skip the decorative header.
            if matches!(row.kind, Kind::Header(_)) {
                item.fType |= MFT_SEPARATOR;
            }
        }
        if unsafe { InsertMenuItemW(menu, u32::MAX, 1, &item) } == 0 {
            return None;
        }
        // DestroyMenu on the parent now owns the complete submenu tree.
        if let Some(sub) = submenu {
            std::mem::forget(sub);
        }
        self.rows.push(row);
        Some(())
    }
}

impl Menu {
    fn new(theme: Option<&Theme>) -> Option<Self> {
        let h = unsafe { CreatePopupMenu() };
        if h.is_null() {
            return None;
        }
        let menu = Menu(h);
        if let Some(t) = theme {
            let info = MENUINFO {
                cbSize: size_of::<MENUINFO>() as _,
                fMask: MIM_BACKGROUND,
                hbrBack: t.background.0,
                ..Default::default()
            };
            if unsafe { SetMenuInfo(h, &info) } == 0 {
                return None;
            }
        }
        Some(menu)
    }
}

#[derive(Clone, Copy)]
struct Scale(u32);
impl Scale {
    fn px(self, n: i32) -> i32 {
        (n * self.0.clamp(96, 768) as i32 + 48) / 96
    }
}

struct GdiObject(HGDIOBJ);
impl Drop for GdiObject {
    fn drop(&mut self) {
        unsafe {
            DeleteObject(self.0);
        }
    }
}

impl GdiObject {
    fn wrap(obj: HGDIOBJ) -> Option<Self> {
        if obj.is_null() { None } else { Some(Self(obj)) }
    }
}

const BG: u32 = 0x202020;
const ACTIVE: u32 = 0x383838;
const TEXT: u32 = 0xf5f5f5;
const MUTED: u32 = 0xc2c2c2;
const DIM: u32 = 0x929292;
const MODEL: &str = "DYMO 420P";
fn status_colour(connected: Option<bool>) -> u32 {
    // Windows COLORREF stores the red channel in the low byte.
    match connected {
        Some(true) => 0x78c639,
        Some(false) => 0x5c5cf1,
        None => DIM,
    }
}

struct Theme {
    scale: Scale,
    background: GdiObject,
    rule: GdiObject,
    body: GdiObject,
    title: GdiObject,
    icons: GdiObject,
}

impl Theme {
    fn new(scale: Scale) -> Option<Self> {
        let mut hc = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as _,
            ..Default::default()
        };
        unsafe {
            if SystemParametersInfoW(SPI_GETHIGHCONTRAST, hc.cbSize, (&raw mut hc).cast(), 0) == 0
                || hc.dwFlags & HCF_HIGHCONTRASTON != 0
            {
                return None;
            }
        }
        Self::dark(scale)
    }

    fn dark(scale: Scale) -> Option<Self> {
        let font = |height, weight, name| {
            GdiObject::wrap(unsafe {
                CreateFontW(
                    -scale.px(height),
                    0,
                    0,
                    0,
                    weight,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as _,
                    0,
                    0,
                    CLEARTYPE_QUALITY as _,
                    0,
                    name,
                )
            })
        };
        Some(Self {
            scale,
            background: GdiObject::wrap(unsafe { CreateSolidBrush(BG) })?,
            rule: GdiObject::wrap(unsafe { CreateSolidBrush(0x373737) })?,
            body: font(13, 400, w!("Segoe UI"))?,
            title: font(14, 600, w!("Segoe UI"))?,
            icons: font(16, 400, w!("Segoe MDL2 Assets"))?,
        })
    }

    fn height(&self, row: &Row) -> i32 {
        self.scale.px(match row.kind {
            Kind::Header(_) => 58,
            Kind::Rule => 11,
            _ if row.command == Some(Command::Exit) => 40,
            _ => 34,
        })
    }

    fn draw(&self, dc: HDC, r: RECT, row: &Row, selected: bool) {
        let px = |n| self.scale.px(n);
        let enabled = row.command.is_some() || row.kind == Kind::Recent(true);
        let active = selected && enabled;
        let mut a = r;
        if row.command == Some(Command::Exit) {
            a.bottom -= px(5);
        }
        unsafe {
            round_popup(dc, px(22));
            let saved = SaveDC(dc);
            if saved == 0 {
                return;
            }
            FillRect(dc, &r, self.background.0);
            if active {
                SelectObject(dc, GetStockObject(DC_BRUSH));
                SelectObject(dc, GetStockObject(NULL_PEN));
                SetDCBrushColor(dc, ACTIVE);
                RoundRect(
                    dc,
                    a.left + px(4),
                    a.top + 1,
                    a.right - px(3),
                    a.bottom,
                    px(10),
                    px(10),
                );
            }
            SetBkMode(dc, TRANSPARENT as _);
            let text = |font: &GdiObject, color, content: &str, mut bounds: RECT, flags| {
                let s: Vec<_> = content.encode_utf16().collect();
                SelectObject(dc, font.0);
                SetTextColor(dc, color);
                DrawTextW(
                    dc,
                    s.as_ptr(),
                    s.len() as _,
                    &mut bounds,
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | flags,
                );
            };
            let icon = RECT {
                left: a.left + px(7),
                right: a.left + px(41),
                ..a
            };
            let label = RECT {
                left: a.left + px(46),
                right: a.right - px(18),
                ..a
            };
            match row.kind {
                Kind::Rule => {
                    let top = (a.top + a.bottom) / 2;
                    FillRect(
                        dc,
                        &RECT {
                            left: a.left + px(14),
                            right: a.right - px(14),
                            top,
                            bottom: top + 1,
                        },
                        self.rule.0,
                    );
                }
                Kind::Header(connected) => {
                    let x = (icon.left + icon.right) / 2;
                    let y = (icon.top + icon.bottom) / 2;
                    let radius = px(6);
                    SelectObject(dc, GetStockObject(DC_BRUSH));
                    SelectObject(dc, GetStockObject(NULL_PEN));
                    SetDCBrushColor(dc, status_colour(connected));
                    Ellipse(dc, x - radius, y - radius, x + radius + 1, y + radius + 1);
                    text(
                        &self.title,
                        TEXT,
                        MODEL,
                        RECT {
                            top: a.top + px(10),
                            bottom: a.top + px(31),
                            ..label
                        },
                        DT_LEFT,
                    );
                    text(
                        &self.body,
                        MUTED,
                        &row.text,
                        RECT {
                            top: a.top + px(31),
                            bottom: a.top + px(51),
                            ..label
                        },
                        DT_END_ELLIPSIS,
                    );
                }
                _ => {
                    text(
                        &self.icons,
                        if enabled {
                            if active { TEXT } else { 0xdcdcdc }
                        } else {
                            DIM
                        },
                        row.glyph,
                        icon,
                        DT_CENTER,
                    );
                    text(
                        &self.body,
                        if enabled { TEXT } else { DIM },
                        &row.text,
                        label,
                        DT_END_ELLIPSIS,
                    );
                    if let Kind::Recent(_) = row.kind {
                        text(
                            &self.icons,
                            if enabled { MUTED } else { DIM },
                            "\u{e76c}",
                            RECT {
                                left: a.right - px(34),
                                right: a.right - px(10),
                                ..a
                            },
                            DT_CENTER,
                        );
                    }
                }
            }
            RestoreDC(dc, saved);
            if row.kind == Kind::Recent(true) {
                // Suppress the extra system arrow in the owner-drawn gutter.
                ExcludeClipRect(dc, a.right - px(36), a.top, a.right, a.bottom);
            }
        }
    }
}

// Restrict rounding to Windows' popup menu class, never the editor or a test DC.
fn round_popup(dc: HDC, diameter: i32) {
    unsafe {
        let window = WindowFromDC(dc);
        let mut class = [0u16; 16];
        let mut rect = RECT::default();
        if window.is_null()
            || GetClassNameW(window, class.as_mut_ptr(), 16) != 6
            || !class[..6].iter().copied().eq("#32768".encode_utf16())
            || GetWindowRgnBox(window, &mut rect) != 0
            || GetWindowRect(window, &mut rect) == 0
        {
            return;
        }
        let region = CreateRoundRectRgn(
            1,
            1,
            rect.right - rect.left,
            rect.bottom - rect.top,
            diameter,
            diameter,
        );
        if !region.is_null() && SetWindowRgn(window, region, 0) == 0 {
            DeleteObject(region);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_commands_are_serviced_in_order() {
        let ctx = Context::default();
        let queue = RefCell::new(VecDeque::from([Command::Refresh, Command::Settings]));
        assert_eq!(next_command(&queue, &ctx), Some(Command::Refresh));
        assert_eq!(next_command(&queue, &ctx), Some(Command::Settings));
        assert_eq!(next_command(&queue, &ctx), None);
    }

    #[test]
    fn expired_light_retries_without_rebuilding_on_every_frame() {
        let mut light = NotificationLight::default();
        let now = Instant::now();
        light.sync(Some(true), now, || true);
        light.sync(None, now, || false);
        assert_eq!(light.displayed, Some(true));
        light.sync(None, now, || panic!("premature retry"));
        light.sync(None, now + Duration::from_secs(2), || true);
        assert_eq!(light.displayed, None);
        assert_eq!(light.retry_at, None);
        light.sync(None, now + Duration::from_secs(3), || {
            panic!("already clear")
        });
    }

    #[test]
    fn keeps_recent_paths_even_with_duplicate_names_and_ampersands() {
        let paths = vec![PathBuf::from("a/R&D.420p"), PathBuf::from("b/R&D.420p")];
        let p = Popup::new(Scale(96), Some(false), "Disconnected".into(), paths.clone()).unwrap();
        unsafe {
            let child = GetSubMenu(p.menu.0, 5);
            assert_eq!(GetMenuItemCount(child), 2);
            if p.theme.is_some() {
                assert_ne!(GetMenuState(p.menu.0, 0, MF_BYPOSITION) & MF_SEPARATOR, 0);
            }
            for (i, path) in paths.into_iter().enumerate() {
                let id = GetMenuItemID(child, i as i32) as usize;
                assert_eq!(p.rows[id - 1].command, Some(Command::Recent(path)));
                let mut buf = [0u16; 64];
                let n = GetMenuStringW(child, i as u32, buf.as_mut_ptr(), 64, MF_BYPOSITION);
                assert!(String::from_utf16_lossy(&buf[..n as usize]).contains("R&&D.420p"));
            }
            let empty = Popup::new(Scale(96), None, String::new(), vec![]).unwrap();
            assert!(GetSubMenu(empty.menu.0, 5).is_null());
            assert_ne!(
                GetMenuState(empty.menu.0, 5, MF_BYPOSITION) & MF_DISABLED,
                0
            );
        }
    }

    #[test]
    fn status_omits_unavailable_details() {
        let mut s = DeviceStatus::disconnected();
        s.tape_width_mm = Some(9);
        s.battery_percent = Some(83);
        assert_eq!(status_line(&s), "Disconnected");
        s.connected = true;
        assert_eq!(status_line(&s), "Connected");
        s.available = true;
        assert_eq!(status_line(&s), "Connected  ·  9 mm  ·  83% battery");
    }

    #[test]
    fn positions_on_secondary_screen_above_taskbar() {
        let mut pt = POINT { x: -48, y: 1060 };
        let flags = anchor(
            &mut pt,
            RECT {
                left: -1920,
                top: 0,
                right: 0,
                bottom: 1040,
            },
            6,
        );
        assert_eq!(flags, TPM_BOTTOMALIGN | TPM_RIGHTALIGN);
        assert_eq!((pt.x, pt.y), (-48, 1034));
    }

    #[test]
    fn renders_at_multiple_dpis() {
        for dpi in [96, 144, 192] {
            let scale = Scale(dpi);
            let t = Theme::dark(scale).unwrap();
            for (state, label, name) in [
                (
                    Some(true),
                    "Connected  ·  9 mm  ·  83% battery",
                    "connected",
                ),
                (Some(false), "Disconnected", "disconnected"),
                (None, "Refresh for printer status", "unknown"),
            ] {
                let p = Popup::new(scale, state, label.into(), vec!["Sample.420p".into()]).unwrap();
                let rows: Vec<_> = p
                    .rows
                    .iter()
                    .filter(|r| !matches!(r.command, Some(Command::Recent(_))))
                    .collect();
                let w = scale.px(278);
                let h = rows.iter().map(|r| t.height(r)).sum::<i32>();
                unsafe {
                    let dc = CreateCompatibleDC(null_mut());
                    assert!(!dc.is_null());
                    let mut bits = null_mut();
                    let info = BITMAPINFO {
                        bmiHeader: BITMAPINFOHEADER {
                            biSize: size_of::<BITMAPINFOHEADER>() as _,
                            biWidth: w,
                            biHeight: -h,
                            biPlanes: 1,
                            biBitCount: 32,
                            biCompression: BI_RGB,
                            ..Default::default()
                        },
                        ..Default::default()
                    };
                    let bitmap =
                        CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
                    assert!(!bitmap.is_null());
                    let old = SelectObject(dc, bitmap);
                    let region = CreateRoundRectRgn(0, 0, w + 1, h + 1, scale.px(22), scale.px(22));
                    SelectClipRgn(dc, region);
                    let mut top = 0;
                    for row in rows {
                        let bottom = top + t.height(row);
                        let saved = SaveDC(dc);
                        t.draw(
                            dc,
                            RECT {
                                left: 0,
                                top,
                                right: w,
                                bottom,
                            },
                            row,
                            row.command == Some(Command::Open),
                        );
                        RestoreDC(dc, saved);
                        if matches!(row.kind, Kind::Header(_)) {
                            assert_eq!(
                                GetPixel(dc, scale.px(24), (top + bottom) / 2),
                                status_colour(state)
                            );
                        }
                        if row.kind != Kind::Rule {
                            assert!((top..bottom).any(|y| {
                                (scale.px(9)..scale.px(39)).any(|x| GetPixel(dc, x, y) > ACTIVE)
                            }));
                        }
                        top = bottom;
                    }
                    if let Some(path) = std::env::var_os("STUDIO_TRAY_PREVIEW") {
                        GdiFlush();
                        let pixels =
                            std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize);
                        let img = image::RgbaImage::from_fn(w as u32, h as u32, |x, y| {
                            let i = 4 * (y * w as u32 + x) as usize;
                            image::Rgba([
                                pixels[i + 2],
                                pixels[i + 1],
                                pixels[i],
                                if PtInRegion(region, x as i32, y as i32) != 0 {
                                    255
                                } else {
                                    0
                                },
                            ])
                        });
                        img.save(PathBuf::from(path).with_extension(format!("{name}.{dpi}.png")))
                            .unwrap();
                    }
                    SelectObject(dc, old);
                    DeleteObject(bitmap);
                    DeleteObject(region);
                    DeleteDC(dc);
                }
            }
        }
    }
}
