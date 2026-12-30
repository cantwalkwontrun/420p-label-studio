#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, Color32, RichText, Vec2};
mod app_updates;
mod appearance;
mod batch;
mod branding;
mod canvas_layout;
mod commands;
mod data_tools;
mod dialogs;
mod documents;
mod dymo_service;
mod features;
mod file_association;
mod guides;
mod label_conversion;
mod layout_tools;
mod monochrome;
mod native_labels;
mod preview;
mod printer;
mod project_io;
mod recents;
mod recycle;
mod sdk;
mod sequence;
mod studio_icon;
mod toolbar;
mod tray_menu;
mod update_dialog;
mod update_flow;
mod update_package;
mod updater;
mod workspace;

enum PendingDocumentAction {
    New,
    Open(std::path::PathBuf),
    Exit,
    InstallUpdate,
}
#[derive(Debug, PartialEq, Eq)]
enum SaveState {
    Complete,
    Pending,
}
struct LabelWrite {
    path: std::path::PathBuf,
    bytes: Vec<u8>,
    saved_key: Option<String>,
    continue_pending: bool,
    warning: Option<String>,
}
struct DymoExportInputs {
    frozen: Option<(std::sync::Arc<sdk::PrintSnapshot>, Vec<serde_json::Value>)>,
    source: sdk::LabelSource,
    text: String,
    objects: Vec<serde_json::Value>,
    layout: layout_tools::LayoutState,
    removed: Vec<String>,
}
impl DymoExportInputs {
    fn render(self) -> Result<Vec<u8>, String> {
        let Self { frozen, source, text, objects, layout, removed } = self;
        let (snapshot, objects) = if let Some(frozen) = frozen {
            frozen
        } else {
            let preview = if layout.is_manual() {
                sdk::preview_reconciled(source, text.clone(), objects, layout, removed)?.1?
            } else {
                sdk::preview(source, text.clone(), objects)?
            };
            (preview.snapshot, preview.objects)
        };
        sdk::export_snapshot(&snapshot, text, objects)
    }
}
enum PrintEvent {
    Single(Result<(), String>),
    Progress(batch::Progress),
    BatchDone(batch::Outcome),
}
struct PreviewAttempt {
    layout: Option<layout_tools::LayoutState>,
    preview: Result<sdk::Preview, String>,
}

#[derive(Clone, Debug, PartialEq)]
enum PreviewContextTarget {
    PrimaryText(String),
    Image(String),
    Feature(String),
    TemplateObject(String),
}
impl PreviewContextTarget {
    fn name(&self) -> &str {
        match self {
            Self::PrimaryText(name)
            | Self::Image(name)
            | Self::Feature(name)
            | Self::TemplateObject(name) => name,
        }
    }
}

#[derive(Default)]
struct ObjectCache {
    features: features::Features,
    layout: layout_tools::LayoutState,
    encoded: String,
}

struct LabelApp {
    object_cache: std::cell::RefCell<ObjectCache>,
    document_generation: u64,
    app_window: Option<std::sync::Arc<updater::WindowRegistration>>,
    app_update_repository: String,
    app_update_status: String,
    app_update_release: Option<app_updates::Release>,
    app_update_receiver: Option<std::sync::mpsc::Receiver<(String, Result<app_updates::Release, String>)>>,
    app_update_download: Option<std::sync::mpsc::Receiver<update_package::DownloadEvent>>,
    app_update_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    app_update_prepared: Option<update_package::Prepared>,
    app_update_progress: Option<(u64, u64)>,
    app_update_install_receiver: Option<std::sync::mpsc::Receiver<Result<(), String>>>,
    app_update_restarting: bool,
    app_update_acknowledge: Option<String>,
    app_update_exit_after_download: bool,
    app_update_startup_checked: bool,
    update_flow: update_dialog::Flow,
    app_update_dismissed_version: Option<String>,
    app_update_startup_message: Option<String>,
    app_update_scroll_requested: bool,
    model_picture: Option<egui::TextureHandle>,
    export_receiver: Option<std::sync::mpsc::Receiver<Result<LabelWrite, String>>>,
    text: String,
    width_mm: u8,
    copies: u16,
    service_status: String,
    status_receiver: Option<std::sync::mpsc::Receiver<Result<sdk::DeviceStatus, String>>>,
    device_status: Option<sdk::DeviceStatus>,
    device_status_time: Option<std::time::Instant>,
    template_path: String,
    native_template: Option<native_labels::NativeLabel>,
    native_import_receiver:
        Option<std::sync::mpsc::Receiver<(std::path::PathBuf, Result<native_labels::NativeLabel, String>)>>,
    conversion_receiver: Option<std::sync::mpsc::Receiver<label_conversion::Event>>,
    label_converter: label_conversion::Converter,
    preview_receiver: Option<std::sync::mpsc::Receiver<Result<PreviewAttempt, String>>>,
    preview_image: Option<egui::TextureHandle>,
    highres_design: Option<egui::TextureHandle>,
    preview_dimensions: Option<(f64, f64)>,
    printable_dimensions: Option<(f64, f64)>,
    printable_origin: Option<(f64, f64)>,
    preview_snapshot: Option<std::sync::Arc<sdk::PrintSnapshot>>,
    preview_objects: Option<Vec<serde_json::Value>>,
    all_layouts: Option<preview::Geometry>,
    pending_move: Option<canvas_layout::MoveVisual>,
    preview_paper: Color32,
    preview_has_ink: bool,
    preview_print_issue: Option<String>,
    preview_generation: u64,
    design_mode: bool,
    design_image: Option<egui::TextureHandle>,
    design_image_key: String,
    design_image_receiver: Option<std::sync::mpsc::Receiver<image::RgbaImage>>,
    right_click_selection: Option<egui::text::CCursorRange>,
    preview_context_target: Option<PreviewContextTarget>,
    show_rulers: bool,
    metric_units: bool,
    show_about: bool,
    show_preferences: bool,
    appearance: appearance::Appearance,
    settings_message: String,
    association_worker: Option<std::sync::mpsc::Receiver<Result<String, String>>>,
    show_tips: bool,
    show_layout: bool,
    show_guides: bool,
    fit_requested: bool,
    features: features::Features,
    layout: layout_tools::LayoutState,
    guides: guides::Guides,
    canvas: canvas_layout::CanvasInteraction,
    known_features: Vec<String>,
    known_image: bool,
    removed_objects: Vec<String>,
    object_layouts: Vec<serde_json::Value>,
    project_path: Option<std::path::PathBuf>,
    saved_disk_snapshot: Option<Vec<u8>>,
    saved_key: String,
    pending_document_action: Option<PendingDocumentAction>,
    data_tools: data_tools::DataTools,
    prepared_batch: Vec<String>,
    show_batch: bool,
    batch_selected: usize,
    batch_preview_receiver: Option<std::sync::mpsc::Receiver<(String, Result<sdk::Preview, String>)>>,
    batch_preview_key: Option<String>,
    printing_batch_key: Option<String>,
    batch_preview_texture: Option<egui::TextureHandle>,
    batch_status: String,
    allow_close: bool,
    preview_status: String,
    preview_base_key: Option<String>,
    threshold_image_blank: bool,
    image_path: String,
    black_and_white: bool,
    threshold: u8,
    preview_key: Option<String>,
    pending_key: Option<String>,
    print_receiver: Option<std::sync::mpsc::Receiver<PrintEvent>>,
    print_cancel: Option<std::sync::Arc<std::sync::atomic::AtomicBool>>,
    print_status: String,
    connected: Option<bool>,
    bold: bool,
    italic: bool,
    underline: bool,
    font: String,
    fonts: Vec<String>,
    fonts_receiver: Option<std::sync::mpsc::Receiver<Result<Vec<String>, String>>>,
    align: String,
    next_status_check: std::time::Instant,
    file_status: String,
    observed_key: String,
    preview_due: Option<std::time::Instant>,
    zoom: f32,
    tray: Option<tray_menu::Tray>,
    tray_error: Option<String>,
}

impl Default for LabelApp {
    fn default() -> Self {
        let template_path = built_in_template(9).unwrap_or_default();
        let mut app = Self {
            object_cache: Default::default(),
            document_generation: 0,
            app_window: None,
            app_update_repository: app_updates::DEFAULT_REPOSITORY.to_owned(),
            app_update_status: "Check GitHub for the latest app release.".into(),
            app_update_release: None,
            app_update_receiver: None,
            app_update_download: None,
            app_update_cancel: None,
            app_update_prepared: None,
            app_update_progress: None,
            app_update_install_receiver: None,
            app_update_restarting: false,
            app_update_acknowledge: None,
            app_update_exit_after_download: false,
            app_update_startup_checked: false,
            update_flow: Default::default(),
            app_update_dismissed_version: None,
            app_update_startup_message: None,
            app_update_scroll_requested: false,
            model_picture: None,
            export_receiver: None,
            text: String::new(),
            width_mm: 9,
            copies: 1,
            service_status: "Not checked".into(),
            status_receiver: None,
            device_status: None,
            device_status_time: None,
            template_path,
            native_template: None,
            native_import_receiver: None,
            conversion_receiver: None,
            label_converter: label_conversion::Converter::default(),
            preview_receiver: None,
            preview_image: None,
            highres_design: None,
            preview_dimensions: None,
            printable_dimensions: None,
            printable_origin: None,
            preview_snapshot: None,
            preview_objects: None,
            all_layouts: None,
            pending_move: None,
            preview_paper: Color32::WHITE,
            preview_has_ink: false,
            preview_print_issue: None,
            preview_generation: 0,
            design_mode: true,
            design_image: None,
            design_image_key: String::new(),
            design_image_receiver: None,
            right_click_selection: None,
            preview_context_target: None,
            show_rulers: true,
            metric_units: true,
            show_about: false,
            show_preferences: false,
            appearance: appearance::Appearance::default(),
            settings_message: String::new(),
            association_worker: None,
            show_tips: false,
            show_layout: false,
            show_guides: false,
            fit_requested: false,
            features: features::Features::default(),
            layout: layout_tools::LayoutState::default(),
            guides: guides::Guides::default(),
            canvas: canvas_layout::CanvasInteraction::default(),
            known_features: Vec::new(),
            known_image: false,
            removed_objects: Vec::new(),
            object_layouts: Vec::new(),
            project_path: None,
            saved_disk_snapshot: None,
            saved_key: String::new(),
            pending_document_action: None,
            data_tools: data_tools::DataTools::default(),
            prepared_batch: Vec::new(),
            show_batch: false,
            batch_selected: 0,
            batch_preview_receiver: None,
            batch_preview_key: None,
            printing_batch_key: None,
            batch_preview_texture: None,
            batch_status: String::new(),
            allow_close: false,
            preview_status: "Generate a preview to see the label.".into(),
            preview_base_key: None,
            threshold_image_blank: false,
            image_path: String::new(),
            black_and_white: true,
            threshold: 128,
            preview_key: None,
            pending_key: None,
            print_receiver: None,
            print_cancel: None,
            print_status: String::new(),
            connected: None,
            bold: false,
            italic: false,
            underline: false,
            font: "Segoe UI".into(),
            fonts: vec!["Segoe UI".into(), "Arial".into(), "Calibri".into()],
            fonts_receiver: None,
            align: "Center".into(),
            next_status_check: std::time::Instant::now(),
            file_status: String::new(),
            observed_key: String::new(),
            preview_due: None,
            zoom: 2.0,
            tray: None,
            tray_error: None,
        };
        app.saved_key = app.document_key();
        app
    }
}

fn text_range(text: &str, range: std::ops::Range<usize>) -> &str {
    let byte = |i| text.char_indices().nth(i).map(|(offset, _)| offset).unwrap_or(text.len());
    &text[byte(range.start)..byte(range.end)]
}

fn destination_contents(path: &std::path::Path) -> Result<Option<Vec<u8>>, String> {
    match project_io::read_label(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(format!("Cannot inspect destination: {error}")),
    }
}

fn replace_text_range(text: &mut String, range: std::ops::Range<usize>, replacement: &str) -> usize {
    let count = text.chars().count();
    let start = range.start.min(count);
    let end = range.end.max(start).min(count);
    let permitted = 500_usize.saturating_sub(count - (end - start));
    let insertion: String = replacement.chars().take(permitted).collect();
    let before = text_range(text, 0..start).to_owned();
    let after = text_range(text, end..count).to_owned();
    *text = before + &insertion + &after;
    start + insertion.chars().count()
}

impl LabelApp {
    fn draw(&mut self, ui: &mut egui::Ui) {
        if self.tray.is_none() {
            self.poll_printer(ui.ctx());
        }

        if self.opening_label(ui) {
            return;
        }
        self.poll_conversion(ui.ctx());
        ui.painter().rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);

        if self.update_in_progress(ui) {
            return;
        }
        self.handle_input(ui.ctx());
        if self.native_import_receiver.is_some() {
            ui.ctx().request_repaint();
            return;
        }
        if let Some(receiver) = &self.fonts_receiver {
            match receiver.try_recv() {
                Ok(Ok(fonts)) => {
                    self.fonts = fonts;
                    self.fonts_receiver = None;
                }
                Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.fonts_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(500))
                }
            }
        }

        self.poll_save(ui.ctx());
        if self.app_update_restarting || self.native_import_receiver.is_some() {
            ui.ctx().request_repaint();
            return;
        }
        self.poll_release_check(ui.ctx());
        if self.tray.is_none() {
            self.poll_print(ui.ctx());
        }
        self.poll_preview(ui.ctx());
        self.poll_batch_preview(ui.ctx());
        self.poll_design_image(ui.ctx());
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Frame::new().inner_margin(16).show(ui, |ui| {
                self.header_ui(ui);
                let sidebar_width = (ui.available_width() * 0.27).clamp(244.0, 296.0);
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(48.0, 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            if let Some(action) = toolbar::object_rail(ui) {
                                self.toolbar_action(action, ui.ctx());
                            }
                        },
                    );
                    self.sidebar_ui(ui, sidebar_width);
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width().max(0.0), 0.0),
                        egui::Layout::top_down(egui::Align::Min),
                        |ui| {
                            self.editor_ui(ui);
                            self.preview_ui(ui);
                            self.print_controls(ui);
                        },
                    );
                });
                ui.add_space(12.0);
                ui.separator();
                ui.collapsing("Updates", |ui| {
                    self.app_updates_ui(ui);
                });
            });
        });

        self.settings_windows(ui);
        self.data_windows(ui);
        self.layout_windows(ui);
        self.document_dialogs(ui);
        if self.app_update_restarting {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            return;
        }

        self.reconcile_objects();
        self.schedule_preview(ui.ctx());
        self.app_update_notice_ui(ui.ctx());
    }
}

impl eframe::App for LabelApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // logic also runs when the editor is hidden or minimised.
        if self.tray.is_some() {
            self.poll_print(ctx);
            self.poll_printer(ctx);
        }
        if self.native_import_receiver.is_none()
            && let Some(command) = self.tray.as_ref().and_then(tray_menu::Tray::next)
        {
            self.tray_action(command, ctx);
        }
        // eframe runs this hook even when a minimised window does not draw.
        if self.allow_close || !ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        if !self.app_update_restarting && self.native_import_receiver.is_none() {
            if self.app_update_download.is_some()
                || self.export_receiver.is_some()
                || self.conversion_receiver.is_some()
                || self.print_receiver.is_some()
            {
                self.request_document_action(PendingDocumentAction::Exit, ctx);
            } else if self.document_key() != self.saved_key || self.data_tools.has_unsaved_contacts() {
                self.pending_document_action.get_or_insert(PendingDocumentAction::Exit);
            } else {
                return;
            }
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
        if let Some(token) = self.app_update_acknowledge.take() {
            match updater::acknowledge(&token) {
                Ok(()) => {
                    self.app_update_status = format!(
                        "Updated to version {}. The previous version is kept locally for recovery.",
                        env!("CARGO_PKG_VERSION")
                    )
                }
                Err(error) => {
                    self.app_update_status = error;
                    self.allow_close = true;
                    self.app_update_restarting = true;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }
}

fn formatting_controls(
    ui: &mut egui::Ui,
    bold: &mut bool,
    italic: &mut bool,
    underline: &mut bool,
    font: &mut String,
    fonts: &[String],
    align: &mut String,
) -> (egui::Rect, egui::Rect) {
    ui.scope(|ui| {
        let control_height = ui.text_style_height(&egui::TextStyle::Button).max(ui.spacing().icon_width)
            + 2.0 * ui.spacing().button_padding.y;
        ui.spacing_mut().interact_size.y = ui.spacing().interact_size.y.max(control_height);
        ui.horizontal_wrapped(|ui| {
            let compact = ui.available_width() < 430.0;
            if compact {
                ui.spacing_mut().item_spacing.x = 4.0;
            }
            ui.toggle_value(bold, RichText::new(if compact { "B" } else { "Bold" }).strong())
                .on_hover_text("Bold");
            ui.toggle_value(italic, RichText::new(if compact { "I" } else { "Italic" }).italics())
                .on_hover_text("Italic");
            ui.toggle_value(underline, RichText::new(if compact { "U" } else { "Underline" }).underline())
                .on_hover_text("Underline");
            ui.visuals_mut().widgets.hovered.expansion = 0.0;
            ui.visuals_mut().widgets.active.expansion = 0.0;
            let font_box = egui::ComboBox::from_id_salt("font")
                .truncate()
                .selected_text(font.as_str())
                .height(240.0)
                .show_ui(ui, |ui| {
                    for item in fonts {
                        ui.selectable_value(font, item.clone(), item);
                    }
                });
            let alignment_text = if align == "Center" { "Centre" } else { align.as_str() };
            let alignment_box = egui::ComboBox::from_id_salt("alignment")
                .truncate()
                .selected_text(alignment_text)
                .show_ui(ui, |ui| {
                    for (value, label) in [("Left", "Left"), ("Center", "Centre"), ("Right", "Right")] {
                        ui.selectable_value(align, value.to_owned(), label);
                    }
                });
            (font_box.response.rect, alignment_box.response.rect)
        })
        .inner
    })
    .inner
}

fn draw_rulers(ui: &egui::Ui, label: egui::Rect, length_mm: f64, width_mm: f64, metric: bool) {
    let painter = ui.painter();
    let colour = ui.visuals().text_color();
    let stroke = egui::Stroke::new(1.0, colour);
    let font = egui::FontId::proportional(10.0);
    let unit = if metric { 1.0 } else { 25.4 };
    let length = length_mm / unit;
    let width = width_mm / unit;
    let pixels_per_unit = label.width() / length as f32;
    let steps: &[f64] = if metric {
        &[1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0]
    } else {
        &[0.0625, 0.125, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0]
    };
    let step = steps
        .iter()
        .copied()
        .find(|step| pixels_per_unit * *step as f32 >= 35.0)
        .unwrap_or(*steps.last().unwrap());
    painter.line_segment(
        [egui::pos2(label.left(), label.top() - 3.0), egui::pos2(label.right(), label.top() - 3.0)],
        stroke,
    );
    for index in 0..=(length / step).floor() as usize {
        let value = index as f64 * step;
        let x = label.left() + (value as f32 / length as f32) * label.width();
        painter.line_segment([egui::pos2(x, label.top() - 3.0), egui::pos2(x, label.top() - 9.0)], stroke);
        let text = if metric { format!("{value:.0}") } else { format_ruler_inches(value) };
        painter.text(
            egui::pos2(x, label.top() - 10.0),
            egui::Align2::CENTER_BOTTOM,
            text,
            font.clone(),
            colour,
        );
    }
    painter.line_segment(
        [egui::pos2(label.left() - 3.0, label.top()), egui::pos2(label.left() - 3.0, label.bottom())],
        stroke,
    );
    let vertical_step = if metric { 5.0 } else { 0.125 };
    for index in 0..=(width / vertical_step).floor() as usize {
        let value = index as f64 * vertical_step;
        let y = label.top() + (value as f32 / width as f32) * label.height();
        painter.line_segment([egui::pos2(label.left() - 3.0, y), egui::pos2(label.left() - 9.0, y)], stroke);
        let text = if metric { format!("{value:.0}") } else { format_ruler_inches(value) };
        painter.text(
            egui::pos2(label.left() - 11.0, y),
            egui::Align2::RIGHT_CENTER,
            text,
            font.clone(),
            colour,
        );
    }
}

fn format_ruler_inches(value: f64) -> String {
    let text = format!("{value:.4}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

fn tape_width_label(width: u8) -> &'static str {
    // Nominal cassette sizes as labelled by DYMO, not exact conversions.
    match width {
        6 => "6 mm (1/4 in)",
        9 => "9 mm (3/8 in)",
        12 => "12 mm (1/2 in)",
        19 => "19 mm (3/4 in)",
        _ => "Unknown tape size",
    }
}

fn startup_label_path(args: impl IntoIterator<Item = std::ffi::OsString>) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(args.into_iter().next()?);
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| ["420p", "dymo", "label"].iter().any(|known| e.eq_ignore_ascii_case(known)))
        .then_some(path)
}

fn open_label_dialog() -> rfd::FileDialog {
    rfd::FileDialog::new()
        .add_filter("Label files", &["420p", "dymo", "label"])
        .add_filter("420P projects", &["420p"])
        .add_filter("DYMO labels", &["dymo", "label"])
}

fn write_native_label(path: &std::path::Path, bytes: &[u8], previous: Option<&[u8]>) -> Result<(), String> {
    write_native_label_with_warning(path, bytes, previous).map(|_| ())
}

fn write_native_label_with_warning(
    path: &std::path::Path,
    bytes: &[u8],
    previous: Option<&[u8]>,
) -> Result<Option<String>, String> {
    project_io::write_checked_with_warning(path, bytes, previous, |staged| {
        let native = native_labels::read(staged)?;
        sdk::native_preview(native)
            .map_err(|error| format!("Studio could not preview the saved DYMO label: {error}"))?;
        Ok(())
    })
}

fn convert_label_file(
    source: &std::path::Path,
    target: &std::path::Path,
    direction: label_conversion::Direction,
) -> Result<(), String> {
    let mut document = LabelApp::default();
    match direction {
        label_conversion::Direction::ToProject => {
            let native = native_labels::read(source)?;
            document.apply_native_label(source, native);
            let expected = document.project_bytes()?;
            project_io::write_checked(target, &expected, None, |staged| {
                let mut reopened = LabelApp::default();
                reopened.load_project(staged)?;
                if reopened.project_bytes()? != expected {
                    return Err("The converted project did not retain its contents; original kept.".into());
                }
                let embedded =
                    reopened.native_template.ok_or("The converted project lost its embedded label.")?;
                sdk::native_preview(embedded)
                    .map_err(|error| format!("Studio could not preview the converted project: {error}"))?;
                Ok(())
            })
        }
        label_conversion::Direction::ToDymo => {
            document.load_project(source)?;
            let bytes = document.capture_dymo_export()?.render()?;
            write_native_label(target, &bytes, None)
        }
    }
}

fn same_destination(a: &std::path::Path, b: &std::path::Path) -> bool {
    if a == b {
        return true;
    }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(left), Ok(right)) => left == right || left.as_os_str().eq_ignore_ascii_case(right.as_os_str()),
        _ => false,
    }
}

fn has_extension(path: &std::path::Path, extension: &str) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(extension))
}

fn save_label_dialog(current: Option<&std::path::Path>) -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new().set_title("Save label as");
    let dialog = if current.is_some_and(|p| has_extension(p, "dymo")) {
        dialog.add_filter("DYMO label (*.dymo)", &["dymo"]).add_filter("420P project (*.420p)", &["420p"])
    } else {
        dialog.add_filter("420P project (*.420p)", &["420p"]).add_filter("DYMO label (*.dymo)", &["dymo"])
    };
    let name = current.and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("label");
    let dialog = dialog.set_file_name(name);
    if let Some(parent) = current.and_then(|p| p.parent()).filter(|p| !p.as_os_str().is_empty()) {
        dialog.set_directory(parent)
    } else {
        dialog
    }
}

fn native_display_name(path: &std::path::Path) -> String {
    path.file_name()
        .filter(|name| !name.is_empty())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Embedded label.dymo".into())
}

fn built_in_template(width: u8) -> Option<String> {
    let path =
        std::env::current_exe().ok()?.parent()?.join("sdk").join("templates").join(format!("{width}mm.dymo"));
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

fn create_tray(ctx: &egui::Context) -> Result<tray_menu::Tray, String> {
    tray_menu::Tray::new(ctx)
}

fn main() -> eframe::Result {
    let (acknowledge, update_message, instance) = match updater::startup() {
        Ok(updater::Startup::Run { acknowledge, message, instance }) => (acknowledge, message, instance),
        Ok(updater::Startup::Exit) => return Ok(()),
        Err(error) => {
            updater::show_error(&error);
            return Ok(());
        }
    };
    let icon =
        eframe::icon_data::from_png_bytes(studio_icon::PNG).expect("bundled Studio icon must be a valid PNG");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(std::sync::Arc::new(icon))
            .with_inner_size([1060.0, 760.0])
            .with_min_inner_size([720.0, 560.0]),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native(
        branding::APP_NAME,
        options,
        Box::new(|cc| {
            let mut app = LabelApp::default();
            match appearance::load() {
                Ok(theme) => app.appearance = theme,
                Err(error) => app.settings_message = error,
            }
            app.appearance.apply(&cc.egui_ctx);
            app.app_window = Some(std::sync::Arc::new(instance));
            app.app_update_acknowledge = acknowledge;
            if let Some(message) = update_message {
                app.app_update_startup_message = Some(message.clone());
                app.app_update_status = message;
            }
            let update_preferences_loaded = match app_updates::load_repository() {
                Ok(repository) => {
                    app.app_update_repository = repository;
                    true
                }
                Err(error) => {
                    app.app_update_status = error;
                    false
                }
            };
            if app_updates::normalise_repository(&app.app_update_repository)
                .ok()
                .is_some_and(|repo| repo.eq_ignore_ascii_case(app_updates::DEFAULT_REPOSITORY))
            {
                match update_package::install_directory().and_then(|path| update_package::resume(&path)) {
                    Ok(Some(prepared)) => {
                        app.app_update_status = format!(
                            "Version {} is already downloaded and verified. Restart when ready.",
                            prepared.version
                        );
                        app.app_update_prepared = Some(prepared);
                    }
                    Ok(None) => {}
                    Err(_) => app.app_update_status =
                        "A previous download could not be verified. Check for updates and download it again."
                            .into(),
                }
            }
            match create_tray(&cc.egui_ctx) {
                Ok(tray) => app.tray = Some(tray),
                Err(e) => app.tray_error = Some(e),
            };
            let (send, receive) = std::sync::mpsc::channel();
            app.fonts_receiver = Some(receive);
            std::thread::spawn(move || {
                let _ = send.send(sdk::installed_fonts());
            });
            if update_preferences_loaded {
                app.start_startup_update_check();
            }
            if let Some(path) = startup_label_path(std::env::args_os().skip(1)) {
                app.request_document_action(PendingDocumentAction::Open(path), &cc.egui_ctx);
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod project_tests;
