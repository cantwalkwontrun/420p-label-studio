//! The offer uses GitHub's bounded release text. Only an explicit click on
//! Install can carry a restart request through a verified download.
use crate::{LabelApp, PendingDocumentAction, app_updates};
use eframe::egui::{
    self, Align, Color32, Context, Layout, Rect, RichText, Stroke, Ui, Vec2, pos2, vec2,
};

#[derive(Default)]
pub(super) enum Flow {
    #[default]
    Offer,
    Downloading(String),
    Error,
}

#[derive(Clone, Copy, PartialEq)]
enum Action {
    Later,
    Install,
    Details,
    Cancel,
}

impl LabelApp {
    pub(super) fn app_update_notice_version(&self) -> Option<&str> {
        if self.app_update_receiver.is_some()
            || self.app_update_restarting
            || self.app_update_exit_after_download
            || self.allow_close
            || self.pending_document_action.is_some()
            || self.native_import_receiver.is_some()
            || self.canvas.is_dragging()
        {
            return None;
        }
        let version = match &self.app_update_release {
            Some(r) if r.newer => r.version.as_str(),
            // resume() has already verified this newer, official package.
            None if self.app_update_startup_checked && self.official_updates() => {
                self.app_update_prepared.as_ref()?.version.as_str()
            }
            _ => return None,
        };
        (self.app_update_dismissed_version.as_deref() != Some(version)).then_some(version)
    }

    fn official_updates(&self) -> bool {
        self.app_update_repository
            .eq_ignore_ascii_case(app_updates::DEFAULT_REPOSITORY)
    }

    fn prepared_for(&self, version: &str) -> bool {
        self.official_updates()
            && self
                .app_update_prepared
                .as_ref()
                .is_some_and(|p| p.version == version)
    }

    fn can_download(&self, version: &str) -> bool {
        self.official_updates()
            && self
                .app_update_release
                .as_ref()
                .and_then(|r| r.package.as_ref())
                .is_some_and(|p| p.version == version)
    }

    pub(super) fn app_update_notice_ui(&mut self, ctx: &Context) {
        let Some(version) = self.app_update_notice_version() else {
            return;
        };
        let ready = self.prepared_for(version);
        let downloading = self.app_update_download.is_some();
        let dialog = Dialog {
            version,
            notes: self.app_update_release.as_ref().map_or("", |r| &r.notes),
            release_url: self.app_update_release.as_ref().map(|r| r.url.as_str()),
            ready,
            installable: ready || self.can_download(version),
            busy: self.update_printer_work_busy(),
            downloading,
            progress: self.app_update_progress,
            status: if downloading || matches!(self.update_flow, Flow::Error) {
                &self.app_update_status
            } else {
                ""
            },
        };
        let Some(action) = dialog.show(ctx) else {
            return;
        };
        self.handle_update_action(action, ctx);
    }

    fn handle_update_action(&mut self, action: Action, ctx: &Context) {
        let Some(version) = self.app_update_notice_version().map(str::to_owned) else {
            return;
        };
        match action {
            Action::Details => self.view_app_update(),
            Action::Later | Action::Cancel => {
                self.update_flow = Flow::Offer;
                self.app_update_dismissed_version = Some(version);
                if action == Action::Cancel {
                    self.cancel_update_download();
                }
            }
            Action::Install
                if self.app_update_download.is_none() && !self.update_printer_work_busy() =>
            {
                if self.prepared_for(&version) {
                    self.restart_from_dialog(version, ctx);
                } else if self.can_download(&version) {
                    self.start_app_update_download();
                    self.update_flow = if self.app_update_download.is_some() {
                        Flow::Downloading(version)
                    } else {
                        Flow::Error
                    };
                }
            }
            _ => {}
        }
        ctx.request_repaint();
    }

    pub(super) fn cancel_update_download(&mut self) {
        self.update_flow = Flow::Offer;
        if let Some(cancel) = &self.app_update_cancel {
            cancel.store(true, std::sync::atomic::Ordering::Release);
        }
        self.app_update_status = "Cancelling the update download…".into();
    }

    pub(super) fn finish_dialog_download(&mut self, verified: bool, ctx: &Context) {
        let Flow::Downloading(version) = std::mem::take(&mut self.update_flow) else {
            return;
        };
        if self.app_update_exit_after_download || self.app_update_notice_version() != Some(&version)
        {
            return;
        }
        if !verified {
            self.update_flow = Flow::Error;
            return;
        }
        if !self.prepared_for(&version) {
            self.app_update_status =
                "The downloaded version does not match this update. Check for updates again."
                    .into();
            self.update_flow = Flow::Error;
            return;
        }
        // A job may have started during transfer. Never schedule a delayed
        // restart behind it. Leave Install available when the job finishes.
        if !self.update_printer_work_busy() {
            self.restart_from_dialog(version, ctx);
        }
    }

    fn restart_from_dialog(&mut self, version: String, ctx: &Context) {
        self.update_flow = Flow::Offer;
        self.app_update_dismissed_version = Some(version);
        self.request_document_action(PendingDocumentAction::InstallUpdate, ctx);
        if !self.app_update_restarting && self.pending_document_action.is_none() {
            self.show_preferences = true;
            self.app_update_scroll_requested = true;
        }
    }
}

struct Dialog<'a> {
    version: &'a str,
    notes: &'a str,
    release_url: Option<&'a str>,
    ready: bool,
    installable: bool,
    busy: bool,
    downloading: bool,
    progress: Option<(u64, u64)>,
    status: &'a str,
}

struct Palette {
    panel: Color32,
    footer: Color32,
    border: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    glow: Color32,
    tile: Color32,
    badge: Color32,
    action: Color32,
    ink: Color32,
    outline: Color32,
    progress: Color32,
    warning: Color32,
}

// Keep the update surface consistent across editor appearances. Only the
// modal's child Ui receives these visuals, never the surrounding workspace.
const STUDIO: Palette = Palette {
    panel: Color32::from_rgb(15, 26, 40),
    footer: Color32::from_rgb(22, 37, 54),
    border: Color32::from_rgb(47, 69, 88),
    text: Color32::from_rgb(241, 248, 255),
    muted: Color32::from_rgb(183, 204, 223),
    accent: Color32::from_rgb(111, 239, 208),
    glow: Color32::from_rgb(15, 45, 55),
    tile: Color32::from_rgb(59, 32, 57),
    badge: Color32::from_rgb(255, 181, 108),
    action: Color32::from_rgb(58, 218, 190),
    ink: Color32::from_rgb(4, 36, 40),
    outline: Color32::from_rgb(89, 119, 144),
    progress: Color32::from_rgb(8, 104, 97),
    warning: Color32::from_rgb(255, 198, 122),
};

impl Dialog<'_> {
    fn show(&self, ctx: &Context) -> Option<Action> {
        let screen = ctx.content_rect().size();
        let width = (screen.x - 40.).clamp(280., 556.);
        let colors = &STUDIO;
        let id = egui::Id::new("studio-whats-new");
        let frame = egui::Frame::NONE
            .fill(colors.panel)
            .corner_radius(16)
            .stroke(Stroke::new(1., colors.border))
            .shadow(egui::Shadow {
                offset: [0, 10],
                blur: 36,
                spread: 0,
                color: Color32::from_black_alpha(88),
            });
        let modal = egui::Modal::new(id)
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(145))
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                let visuals = ui.visuals_mut();
                *visuals = egui::Visuals::dark();
                visuals.override_text_color = Some(colors.text);
                visuals.extreme_bg_color = colors.panel;
                visuals.selection.bg_fill = colors.progress;
                visuals.selection.stroke.color = colors.accent;
                visuals.hyperlink_color = colors.accent;
                visuals.widgets.inactive.bg_fill = colors.outline;
                visuals.widgets.hovered.bg_fill = colors.accent;
                visuals.widgets.active.bg_fill = colors.action;
                let pad = if width < 460. { 16 } else { 28 };
                self.header(ui, width, pad as f32, colors);
                let max_notes = (screen.y - 316.).clamp(64., 248.);
                egui::Frame::NONE
                    .inner_margin(egui::Margin {
                        left: pad,
                        right: pad,
                        top: 0,
                        bottom: 16,
                    })
                    .show(ui, |ui| {
                        egui::ScrollArea::vertical()
                            .id_salt(("notes", self.version))
                            .auto_shrink([false, true])
                            .max_height(max_notes)
                            .show(ui, |ui| {
                                ui.set_min_height(max_notes.min(157.));
                                if !self.status.is_empty() && !self.downloading {
                                    ui.add_space(12.);
                                    ui.label(
                                        RichText::new(self.status).size(14.).color(colors.warning),
                                    );
                                }
                                notes(ui, self.notes, self.ready, colors);
                            });
                    });
                egui::Frame::NONE
                    .inner_margin(egui::Margin {
                        left: pad,
                        right: pad,
                        top: 0,
                        bottom: 22,
                    })
                    .show(ui, |ui| {
                        let body = width - 2. * pad as f32;
                        ui.set_width(body);
                        let (line, _) =
                            ui.allocate_exact_size(vec2(body, 1.), egui::Sense::hover());
                        ui.painter().rect_filled(line, 0, colors.border);
                        ui.add_space(14.);
                        self.footer(ui, colors)
                    })
                    .inner
            });
        #[cfg(test)]
        ctx.data_mut(|d| d.insert_temp(id, modal.response.rect));
        if !self.downloading && modal.should_close() {
            Some(Action::Later)
        } else {
            modal.inner
        }
    }

    fn header(&self, ui: &mut Ui, width: f32, pad: f32, c: &Palette) {
        let (r, _) = ui.allocate_exact_size(vec2(width, 108.), egui::Sense::hover());
        let p = ui.painter();
        let mut mesh = egui::Mesh::default();
        // A soft wash behind the badge, confined to the inside of the frame.
        mesh.colored_vertex(r.left_bottom(), c.panel);
        let corner = r.min + Vec2::splat(16.);
        for i in 0..=8 {
            let angle = std::f32::consts::PI + std::f32::consts::FRAC_PI_2 * i as f32 / 8.;
            mesh.colored_vertex(corner + Vec2::angled(angle) * 16., c.glow);
        }
        mesh.colored_vertex(r.center_top(), c.panel);
        mesh.colored_vertex(r.center_bottom(), c.panel);
        for i in 1..11 {
            mesh.add_triangle(0, i, i + 1);
        }
        p.add(egui::Shape::mesh(mesh));
        let tile = Rect::from_min_size(r.min + vec2(pad, 24.), Vec2::splat(60.));
        p.rect_filled(tile, 17, c.tile);
        let mark = crate::studio_icon::texture(ui.ctx());
        p.image(
            mark.id(),
            tile.shrink(3.),
            Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
            Color32::WHITE,
        );
        update_arrow(p, tile.right_bottom() - vec2(6., 6.), c);
        let start = tile.right() + 18.;
        let area = Rect::from_min_max(
            pos2(start, r.top() + 19.),
            pos2(r.right() - pad, r.bottom()),
        );
        let mut title = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(area)
                .layout(Layout::top_down(Align::Min)),
        );
        title.label(RichText::new("What’s new").size(28.).strong().color(c.text));
        title.add_space(9.);
        title.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.;
            ui.label(
                RichText::new(concat!("v", env!("CARGO_PKG_VERSION"), " installed"))
                    .size(14.)
                    .color(c.muted),
            );
            let (arrow, _) = ui.allocate_exact_size(vec2(14., 18.), egui::Sense::hover());
            let tip = arrow.center() + vec2(5., 0.);
            let stroke = Stroke::new(1.3, c.muted);
            ui.painter()
                .line_segment([tip - vec2(11., 0.), tip], stroke);
            ui.painter().add(egui::Shape::line(
                vec![tip - vec2(4., 4.), tip, tip - vec2(4., -4.)],
                stroke,
            ));
            let state = if self.ready { "verified" } else { "available" };
            ui.label(
                RichText::new(format!("v{} {state}", self.version))
                    .size(14.)
                    .strong()
                    .color(c.accent),
            );
        });
    }

    fn footer(&self, ui: &mut Ui, c: &Palette) -> Option<Action> {
        let info = if self.downloading {
            self.status
        } else if !self.installable {
            "Automatic installation is unavailable for this release. Open update details for the GitHub download link."
        } else if self.busy {
            "Finish the current printer or file operation before installing. Studio will restart after verification."
        } else {
            "Studio will verify the download and restart. You’ll be asked about unsaved labels or contacts first."
        };
        let width = ui.available_width();
        egui::Frame::NONE
            .fill(c.footer)
            .corner_radius(11)
            .inner_margin(egui::Margin::symmetric(12, 11))
            .show(ui, |ui| {
                ui.set_width(width - 24.);
                ui.horizontal_top(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(16., 20.), egui::Sense::hover());
                    ui.painter()
                        .circle_stroke(r.center(), 6.5, Stroke::new(1.2, c.accent));
                    ui.painter().text(
                        r.center(),
                        egui::Align2::CENTER_CENTER,
                        "i",
                        egui::FontId::proportional(12.),
                        c.accent,
                    );
                    ui.add_space(10.);
                    ui.add(egui::Label::new(RichText::new(info).size(14.).color(c.muted)).wrap());
                });
            });
        ui.add_space(12.);
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if self.downloading {
                let cancel = button(ui, "Cancel download", 150., false, true, c);
                ui.add_space(16.);
                if let Some((done, total)) = self.progress.filter(|&(_, n)| n > 0) {
                    ui.add(
                        egui::ProgressBar::new((done as f32 / total as f32).clamp(0., 1.))
                            .show_percentage()
                            .desired_width(ui.available_width().min(300.)),
                    );
                } else {
                    ui.add(egui::Spinner::new().color(c.accent));
                }
                return cancel.then_some(Action::Cancel);
            }
            let primary = if self.installable {
                "Install update"
            } else {
                "Update details"
            };
            let install = button(ui, primary, 152., true, !self.installable || !self.busy, c);
            ui.add_space(12.);
            let later = button(ui, "Later", 76., false, true, c);
            // Only the repository- and tag-checked URL from GitHub is clickable.
            if let Some(url) = self.release_url.filter(|url| !url.is_empty())
                && ui.available_width() >= 100.
            {
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.hyperlink_to(
                        RichText::new("Release notes").size(14.).color(c.accent),
                        url,
                    );
                });
            }
            if later {
                Some(Action::Later)
            } else if install {
                Some(if self.installable {
                    Action::Install
                } else {
                    Action::Details
                })
            } else {
                None
            }
        })
        .inner
    }
}

fn button(ui: &mut Ui, text: &str, width: f32, primary: bool, enabled: bool, c: &Palette) -> bool {
    let fill = if primary { c.action } else { c.footer };
    let fg = if primary { c.ink } else { c.text };
    let icon = primary && text == "Install update";
    let label = if icon {
        format!("      {text}")
    } else {
        text.to_owned()
    };
    let button = egui::Button::new(RichText::new(label).size(14.).strong().color(fg))
        .fill(fill)
        .stroke(Stroke::NONE)
        .corner_radius(20)
        .min_size(vec2(width, 40.));
    let response = ui.add_enabled(enabled, button);
    if icon {
        let at = response.rect.left_center() + vec2(26., 0.);
        let stroke = Stroke::new(1.6, if enabled { fg } else { fg.gamma_multiply(0.5) });
        let line = |points: &[(f32, f32)]| {
            ui.painter().add(egui::Shape::line(
                points.iter().map(|&(x, y)| at + vec2(x, y)).collect(),
                stroke,
            ));
        };
        line(&[(0., -7.), (0., 2.)]);
        line(&[(-4., -2.), (0., 2.), (4., -2.)]);
        line(&[(-6., 3.), (-6., 6.), (6., 6.), (6., 3.)]);
    }
    if response.has_focus() || response.hovered() || !primary {
        let outline = if response.has_focus() || response.hovered() {
            c.text
        } else {
            c.outline
        };
        ui.painter().rect_stroke(
            response.rect,
            20,
            Stroke::new(1.5, outline),
            egui::StrokeKind::Inside,
        );
    }
    #[cfg(test)]
    ui.ctx()
        .data_mut(|d| d.insert_temp(egui::Id::new(text), response.rect));
    response.clicked()
}

fn update_arrow(p: &egui::Painter, center: egui::Pos2, c: &Palette) {
    p.circle_filled(center, 13., c.tile);
    p.circle_filled(center, 10.5, c.badge);
    let stroke = Stroke::new(2., c.tile);
    p.line_segment([center + vec2(0., 5.5), center - vec2(0., 5.)], stroke);
    p.add(egui::Shape::line(
        vec![
            center + vec2(-5., 0.),
            center - vec2(0., 5.),
            center + vec2(5., 0.),
        ],
        stroke,
    ));
}

fn notes(ui: &mut Ui, raw: &str, ready: bool, c: &Palette) {
    if raw.trim().is_empty() {
        ui.label(if ready {"The update is downloaded and verified. You can install it without downloading it again."}
            else {"A newer version of 420P Label Studio is available. This release has no published notes."});
        return;
    }
    for block in raw
        .replace("\r\n", "\n")
        .trim()
        .split("\n\n")
        .filter(|s| !s.trim().is_empty())
    {
        let mut text = block
            .lines()
            .map(|line| {
                let line = line.trim();
                if let Some(item) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
                    format!("•  {item}")
                } else {
                    line.to_owned()
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        let heading = text.starts_with('#') && !text.contains('\n');
        if heading {
            text = text.trim_start_matches('#').trim().to_owned();
        }
        let rich = RichText::new(text)
            .size(15.)
            .line_height(Some(23.))
            .color(c.text);
        ui.add(egui::Label::new(if heading { rich.strong() } else { rich }).wrap());
        ui.add_space(12.);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::update_package::{DownloadEvent, Prepared};
    use std::sync::mpsc;

    fn offer() -> LabelApp {
        LabelApp {
            text: "An unsaved label".into(),
            app_update_release: Some(app_updates::Release {
                version: "9.1.0".into(),
                newer: true,
                url: "https://github.com/example/studio/releases/tag/v9.1.0".into(),
                notes: "New features".into(),
                package: None,
            }),
            ..Default::default()
        }
    }

    fn prepared(version: &str) -> Prepared {
        Prepared {
            version: version.into(),
            install: "test".into(),
            files: vec![],
        }
    }

    #[test]
    fn later_keeps_the_verified_package_and_work() {
        let mut app = offer();
        app.app_update_prepared = Some(prepared("9.1.0"));
        app.handle_update_action(Action::Later, &Context::default());
        assert!(app.app_update_notice_version().is_none());
        assert!(app.prepared_for("9.1.0"));
        assert_eq!(app.text, "An unsaved label");
        assert!(!app.app_update_restarting && app.pending_document_action.is_none());
    }

    #[test]
    fn offline_resume_requires_an_official_verified_package() {
        let mut app = LabelApp {
            app_update_startup_checked: true,
            app_update_prepared: Some(prepared("9.1.0")),
            ..Default::default()
        };
        assert_eq!(app.app_update_notice_version(), Some("9.1.0"));
        app.app_update_repository = "example/other".into();
        assert!(app.app_update_notice_version().is_none());
    }

    #[test]
    fn details_only_and_stale_versions_cannot_install() {
        let mut app = offer();
        let ctx = Context::default();
        app.app_update_prepared = Some(prepared("9.0.0"));
        app.handle_update_action(Action::Install, &ctx);
        assert!(app.pending_document_action.is_none());
        app.app_update_prepared = Some(prepared("9.1.0"));
        app.app_update_repository = "example/other".into();
        app.handle_update_action(Action::Install, &ctx);
        assert!(app.pending_document_action.is_none() && app.app_update_download.is_none());
    }

    fn downloading() -> (LabelApp, mpsc::Sender<DownloadEvent>) {
        let mut app = offer();
        let (send, receive) = mpsc::channel();
        app.app_update_download = Some(receive);
        app.update_flow = Flow::Downloading("9.1.0".into());
        (app, send)
    }

    #[test]
    fn install_after_verification_still_prompts_for_unsaved_work() {
        let (mut app, tx) = downloading();
        tx.send(DownloadEvent::Finished(Ok(prepared("9.1.0"))))
            .unwrap();
        app.poll_app_update_download(&Context::default());
        assert!(matches!(
            app.pending_document_action,
            Some(PendingDocumentAction::InstallUpdate)
        ));
        assert!(app.app_update_notice_version().is_none());
        assert!(!app.allow_close && !app.app_update_restarting);
        assert_eq!(app.text, "An unsaved label");
    }

    #[test]
    fn late_cancel_and_busy_printer_prevent_automatic_restart() {
        for cancel in [true, false] {
            let ctx = Context::default();
            let (mut app, tx) = downloading();
            if cancel {
                app.handle_update_action(Action::Cancel, &ctx);
            } else {
                app.print_receiver = Some(mpsc::channel().1);
            }
            tx.send(DownloadEvent::Finished(Ok(prepared("9.1.0"))))
                .unwrap();
            app.poll_app_update_download(&ctx);
            assert!(app.prepared_for("9.1.0"));
            assert!(app.pending_document_action.is_none() && !app.app_update_restarting);
            assert!(matches!(app.update_flow, Flow::Offer));
        }
    }

    #[test]
    fn errors_and_mismatched_downloads_never_install() {
        for result in [Err("Verification failed".into()), Ok(prepared("8.0.0"))] {
            let (mut app, tx) = downloading();
            tx.send(DownloadEvent::Finished(result)).unwrap();
            app.poll_app_update_download(&Context::default());
            assert!(matches!(app.update_flow, Flow::Error));
            assert!(app.pending_document_action.is_none() && !app.app_update_restarting);
        }
    }

    #[test]
    fn update_colours_are_independent_of_the_editor_theme() {
        for appearance in crate::appearance::Appearance::OPTIONS {
            let ctx = Context::default();
            appearance.apply(&ctx);
            let editor = ctx.global_style().visuals.panel_fill;
            let mut app = offer();
            app.app_update_prepared = Some(prepared("9.1.0"));
            let mut colours = std::collections::HashSet::new();
            for time in [0., 0.5, 1.] {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        time: Some(time),
                        ..Default::default()
                    },
                    |ui| {
                        app.app_update_notice_ui(ui.ctx());
                        assert_eq!(ui.visuals().panel_fill, editor);
                    },
                );
                out.textures_delta.clear();
                colours.clear();
                for part in ctx.tessellate(out.shapes, out.pixels_per_point) {
                    if let egui::epaint::Primitive::Mesh(mesh) = part.primitive {
                        colours.extend(mesh.vertices.iter().map(|v| v.color));
                    }
                }
            }
            for colour in [
                STUDIO.panel,
                STUDIO.footer,
                STUDIO.action,
                STUDIO.tile,
                STUDIO.badge,
            ] {
                assert!(colours.contains(&colour), "{appearance:?} lost {colour:?}");
            }
        }
    }

    #[test]
    fn keyboard_and_pointer_choices_in_small_windows() {
        for (choice, appearance) in [
            (0, crate::appearance::Appearance::Light),
            (1, crate::appearance::Appearance::Dark),
            (2, crate::appearance::Appearance::Firefly),
        ] {
            let ctx = Context::default();
            appearance.apply(&ctx);
            let mut app = offer();
            app.app_update_release.as_mut().unwrap().notes = "Long release notes. ".repeat(400);
            app.app_update_prepared = Some(prepared("9.1.0"));
            let screen = Rect::from_min_size(egui::Pos2::ZERO, vec2(720., 560.));
            let run = |app: &mut LabelApp, events| {
                let mut out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        events,
                        ..Default::default()
                    },
                    |ui| app.app_update_notice_ui(ui.ctx()),
                );
                out.textures_delta.clear();
            };
            for _ in 0..4 {
                run(&mut app, vec![]);
            }
            let rect = |id| ctx.data(|d| d.get_temp::<Rect>(egui::Id::new(id))).unwrap();
            let dialog = rect("studio-whats-new");
            assert!(screen.contains_rect(dialog) && dialog.width() <= 560.);
            if choice == 0 {
                run(
                    &mut app,
                    vec![egui::Event::Key {
                        key: egui::Key::Escape,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers: egui::Modifiers::NONE,
                    }],
                );
            } else {
                let button = rect(if choice == 1 {
                    "Later"
                } else {
                    "Install update"
                });
                assert!(dialog.contains_rect(button));
                let pos = button.center();
                for pressed in [true, false] {
                    run(
                        &mut app,
                        vec![
                            egui::Event::PointerMoved(pos),
                            egui::Event::PointerButton {
                                pos,
                                button: egui::PointerButton::Primary,
                                pressed,
                                modifiers: egui::Modifiers::NONE,
                            },
                        ],
                    );
                }
            }
            assert_eq!(app.app_update_dismissed_version.as_deref(), Some("9.1.0"));
            assert_eq!(
                matches!(
                    app.pending_document_action,
                    Some(PendingDocumentAction::InstallUpdate)
                ),
                choice == 2
            );
            assert_eq!(app.text, "An unsaved label");
        }
    }
}
