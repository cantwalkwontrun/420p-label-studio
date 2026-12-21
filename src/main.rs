#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui::{self, Color32, RichText, Vec2};
mod appearance;
mod file_association;
mod dymo_service;
mod sdk;
mod native_labels;
mod recents;
mod label_conversion;
mod recycle;
mod app_updates;
mod update_dialog;
mod update_package;
mod updater;
mod branding;
mod studio_icon;
mod toolbar;
mod tray_menu;
mod features;
mod project_io;
mod sequence;
mod data_tools;
mod batch;
mod layout_tools;
mod canvas_layout;
mod guides;
mod monochrome;

enum PendingDocumentAction { New, Open(std::path::PathBuf), Exit, InstallUpdate }
#[derive(Debug, PartialEq, Eq)]
enum SaveState { Complete, Pending }
struct LabelWrite { path: std::path::PathBuf, bytes: Vec<u8>, saved_key: Option<String>, continue_pending: bool, warning: Option<String> }
struct DymoExportInputs {
    frozen: Option<(std::sync::Arc<sdk::PrintSnapshot>, Vec<serde_json::Value>)>,
    source: sdk::LabelSource,
    text: String,
    objects: Vec<serde_json::Value>, layout: layout_tools::LayoutState, removed: Vec<String>,
}
impl DymoExportInputs {
    fn render(self) -> Result<Vec<u8>, String> {
        let Self { frozen, source, text, objects, layout, removed } = self;
        let (snapshot, objects) = if let Some(frozen) = frozen { frozen } else {
            let preview = if layout.is_manual() {
                sdk::preview_reconciled(source, text.clone(), objects, layout, removed)?.1?
            } else { sdk::preview(source, text.clone(), objects)? };
            (preview.snapshot, preview.objects)
        };
        sdk::export_snapshot(&snapshot, text, objects)
    }
}
enum PrintEvent { Single(Result<(), String>), Progress(batch::Progress), BatchDone(batch::Outcome) }
struct PreviewAttempt { layout: Option<layout_tools::LayoutState>, preview: Result<sdk::Preview, String> }

#[derive(Clone, Debug, PartialEq)]
enum PreviewContextTarget { PrimaryText(String), Image(String), Feature(String), TemplateObject(String) }
impl PreviewContextTarget {
    fn name(&self) -> &str { match self { Self::PrimaryText(name) | Self::Image(name) | Self::Feature(name) | Self::TemplateObject(name) => name } }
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
    native_import_receiver: Option<std::sync::mpsc::Receiver<(std::path::PathBuf, Result<native_labels::NativeLabel, String>)>>,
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
    all_layouts: Option<serde_json::Value>,
    empty_primary_text: Option<String>,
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
        let mut app = Self { object_cache: Default::default(), document_generation: 0, app_window: None, app_update_repository: app_updates::DEFAULT_REPOSITORY.to_owned(), app_update_status: "Check GitHub for the latest app release.".into(), app_update_release: None, app_update_receiver: None, app_update_download: None, app_update_cancel: None, app_update_prepared: None, app_update_progress: None, app_update_install_receiver: None, app_update_restarting: false, app_update_acknowledge: None, app_update_exit_after_download: false, app_update_startup_checked: false, update_flow: Default::default(), app_update_dismissed_version: None, app_update_startup_message: None, app_update_scroll_requested: false, model_picture: None, export_receiver: None, text: String::new(), width_mm: 9, copies: 1, service_status: "Not checked".into(), status_receiver: None, device_status: None, device_status_time: None, template_path, native_template: None, native_import_receiver: None, conversion_receiver: None, label_converter: label_conversion::Converter::default(), preview_receiver: None, preview_image: None, highres_design: None, preview_dimensions: None, printable_dimensions: None, printable_origin: None, preview_snapshot: None, preview_objects: None, all_layouts: None, empty_primary_text: None, pending_move: None, preview_paper: Color32::WHITE, preview_has_ink: false, preview_print_issue: None, preview_generation: 0, design_mode: true, design_image: None, design_image_key: String::new(), design_image_receiver: None, right_click_selection: None, preview_context_target: None, show_rulers: true, metric_units: true, show_about: false, show_preferences: false, appearance: appearance::Appearance::default(), settings_message: String::new(), association_worker: None, show_tips: false, show_layout: false, show_guides: false, fit_requested: false, features: features::Features::default(), layout: layout_tools::LayoutState::default(), guides: guides::Guides::default(), canvas: canvas_layout::CanvasInteraction::default(), known_features: Vec::new(), known_image: false, removed_objects: Vec::new(), object_layouts: Vec::new(), project_path: None, saved_disk_snapshot: None, saved_key: String::new(), pending_document_action: None, data_tools: data_tools::DataTools::default(), prepared_batch: Vec::new(), show_batch: false, batch_selected: 0, batch_preview_receiver: None, batch_preview_key: None, batch_preview_texture: None, batch_status: String::new(), allow_close: false, preview_status: "Generate a preview to see the label.".into(), preview_base_key: None, threshold_image_blank: false, image_path: String::new(), black_and_white: true, threshold: 128, preview_key: None, pending_key: None, print_receiver: None, print_cancel: None, print_status: String::new(), connected: None, bold: false, italic: false, underline: false, font: "Segoe UI".into(), fonts: vec!["Segoe UI".into(), "Arial".into(), "Calibri".into()], fonts_receiver: None, align: "Center".into(), next_status_check: std::time::Instant::now(), file_status: String::new(), observed_key: String::new(), preview_due: None, zoom: 2.0, tray: None, tray_error: None };
        app.saved_key = app.document_key();
        app
    }
}

impl LabelApp {
    fn poll_printer(&mut self, ctx: &egui::Context) {
        if self.app_update_restarting || self.allow_close { return; }
        if let Some(tray) = &mut self.tray { tray.expire_status(); }
        if let Some(receiver) = &self.status_receiver {
            match receiver.try_recv() {
                Ok(result) => { self.apply_device_status(result); self.status_receiver = None; self.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(15); }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.apply_device_status(Err("Printer check failed.".into())); self.status_receiver = None; self.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(15); }
                Err(std::sync::mpsc::TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(300)),
            }
        }
        if self.status_receiver.is_none() && self.print_receiver.is_none() && std::time::Instant::now() >= self.next_status_check {
            self.start_status_check();
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        } else if self.status_receiver.is_none() && self.print_receiver.is_none() {
            ctx.request_repaint_after(self.next_status_check.saturating_duration_since(std::time::Instant::now()));
        }
    }

    fn start_status_check(&mut self) {
        if self.status_receiver.is_some() || self.print_receiver.is_some() { return; }
        let (send, receive) = std::sync::mpsc::channel();
        self.status_receiver = Some(receive);
        std::thread::spawn(move || { let _ = send.send(dymo_service::status()); });
    }

    fn apply_device_status(&mut self, result: Result<sdk::DeviceStatus, String>) {
        match result {
            Ok(status) => {
                self.connected = Some(status.connected);
                self.service_status = if status.connected { "Connected" } else { "Disconnected" }.into();
                self.device_status_time = status.available.then(std::time::Instant::now);
                self.device_status = Some(status);
            }
            Err(error) => {
                self.connected = None;
                self.service_status = error;
                self.device_status = None;
                self.device_status_time = None;
            }
        }
        if let Some(tray) = &mut self.tray { tray.set_status(self.device_status.as_ref()); }
    }

    fn device_status_ui(&self, ui: &mut egui::Ui, expanded: bool) {
        if self.connected != Some(true) {
            if expanded { ui.label("Connect the 420P to read battery and cassette details."); }
            return;
        }
        let Some(status) = &self.device_status else { return; };
        if !status.available {
            ui.label(status.message.as_deref().unwrap_or("Printer details are unavailable. Try refreshing the connection."));
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Battery");
            if let Some(percent) = status.battery_percent {
                ui.add(egui::ProgressBar::new(f32::from(percent) / 100.0).desired_width(90.0).text(format!("{percent}%")));
            } else { ui.label("Unavailable"); }
            match status.charging {
                Some(true) => { ui.label("Charging"); }
                Some(false) => { ui.label("Not charging"); }
                None => { ui.label("Charging status unavailable"); }
            }
            if let Some(width) = status.tape_width_mm { ui.label(format!("Detected tape: {}", tape_width_label(width))); }
        });
        for issue in &status.issues { ui.colored_label(ui.visuals().warn_fg_color, issue); }
        if let Some(width) = status.tape_width_mm.filter(|width| *width != self.width_mm) {
            ui.colored_label(ui.visuals().warn_fg_color, format!("Detected {width} mm tape; {} mm is selected for this label.", self.width_mm));
        }
        if let Some(time) = self.device_status_time
            && (expanded || time.elapsed() > std::time::Duration::from_secs(60)) {
                ui.small(format!("Last status read {} seconds ago.", time.elapsed().as_secs()));
            }
    }

    fn start_app_update_check(&mut self) {
        self.start_app_update_check_with(true, app_updates::check);
    }

    fn start_startup_update_check(&mut self) {
        self.start_startup_update_check_with(app_updates::check);
    }

    fn start_startup_update_check_with(&mut self, check: impl FnOnce(&str) -> Result<app_updates::Release, String> + Send + 'static) {
        if self.app_update_startup_checked { return; }
        self.app_update_startup_checked = true;
        if self.app_update_repository.trim().is_empty() { return; }
        self.start_app_update_check_with(false, check);
    }

    fn start_app_update_check_with(&mut self, save_repository: bool, check: impl FnOnce(&str) -> Result<app_updates::Release, String> + Send + 'static) {
        if self.app_update_receiver.is_some() || self.app_update_download.is_some() || self.app_update_restarting { return; }
        let repository = match app_updates::normalise_repository(&self.app_update_repository) {
            Ok(repository) => repository,
            Err(error) => { self.app_update_status = error; return; }
        };
        if save_repository
            && let Err(error) = app_updates::save_repository(&repository) { self.app_update_status = error; return; }
        if save_repository { self.app_update_dismissed_version = None; }
        self.update_flow = Default::default();
        self.app_update_repository = repository.clone();
        self.app_update_release = None;
        self.app_update_progress = None;
        self.app_update_status = "Checking the latest stable app release…".into();
        let (send, receive) = std::sync::mpsc::channel();
        self.app_update_receiver = Some(receive);
        std::thread::spawn(move || { let result = check(&repository); let _ = send.send((repository, result)); });
    }

    fn view_app_update(&mut self) {
        self.show_preferences = true;
        self.app_update_scroll_requested = true;
        self.app_update_dismissed_version = self.app_update_release.as_ref().map(|release| release.version.clone());
    }

    fn app_updates_ui(&mut self, ui: &mut egui::Ui) {
        ui.strong("App updates");
        ui.label(format!("Installed app version: {}", env!("CARGO_PKG_VERSION")));
        ui.label("GitHub repository");
        let busy = self.app_update_receiver.is_some() || self.app_update_download.is_some() || self.app_update_restarting;
        if ui.add_enabled(!busy, egui::TextEdit::singleline(&mut self.app_update_repository).hint_text("owner/repository").char_limit(180).desired_width(400.0)).changed() {
            self.app_update_release = None;
            self.app_update_prepared = None;
            self.app_update_dismissed_version = None;
            self.app_update_status = "Repository changed. Save it or check for an app update.".into();
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, egui::Button::new("Check app updates")).clicked() { self.start_app_update_check(); }
            if ui.add_enabled(!busy, egui::Button::new("Save repository")).clicked() {
                self.app_update_status = match app_updates::save_repository(&self.app_update_repository) {
                    Ok(()) if self.app_update_repository.trim().is_empty() => "App update repository cleared.".into(),
                    Ok(()) => "App update repository saved locally.".into(),
                    Err(error) => error,
                };
            }
        });
        ui.label(&self.app_update_status);
        if let Some(message) = &self.app_update_startup_message
            && message != &self.app_update_status { ui.label(message); }
        if self.app_update_download.is_some() {
            if let Some((received, total)) = self.app_update_progress.filter(|(_, total)| *total > 0) {
                ui.add(egui::ProgressBar::new((received as f64 / total as f64).clamp(0.0, 1.0) as f32).text(format!("{:.1} / {:.1} MB", received as f64 / 1_048_576.0, total as f64 / 1_048_576.0)));
            } else { ui.spinner(); }
            if ui.button("Cancel download").clicked() { self.cancel_update_download(); }
        }
        let mut download = false;
        if let Some(release) = &self.app_update_release {
            if release.newer && ui.add_enabled(!busy, egui::Button::new("What’s new")).clicked() {
                self.app_update_dismissed_version = None;
                self.update_flow = Default::default();
            }
            if release.newer && self.app_update_prepared.as_ref().is_none_or(|prepared| prepared.version != release.version) {
                let label = if self.app_update_prepared.is_some() { "Download latest update" } else { "Download update" };
                download = ui.add_enabled(!busy && release.package.is_some(), egui::Button::new(label)).clicked();
                if release.package.is_none() { ui.small("Automatic installation requires an official Windows release with verified package and checksum assets."); }
            }
            ui.hyperlink_to("Open release and downloads", &release.url);
            if !release.notes.is_empty() {
                ui.collapsing("Release notes", |ui| { egui::ScrollArea::vertical().id_salt("app-release-notes").max_height(140.0).show(ui, |ui| { ui.label(&release.notes); }); });
            }
        }
        if download { self.start_app_update_download(); }
        if let Some(prepared) = &self.app_update_prepared {
            ui.label(format!("Version {} is downloaded and verified.", prepared.version));
            let ready = !busy && !self.update_printer_work_busy();
            if ui.add_enabled(ready, egui::Button::new("Restart and install")).on_disabled_hover_text("Wait for printer operations and exports to finish.").clicked() {
                self.request_document_action(PendingDocumentAction::InstallUpdate, ui.ctx());
            }
        }
        ui.small("Downloads are verified before installation. Save your work before restarting. The previous version is kept locally for recovery.");
    }

    fn update_printer_work_busy(&self) -> bool {
        self.native_import_receiver.is_some() || self.conversion_receiver.is_some() || self.print_receiver.is_some() || self.export_receiver.is_some() || self.preview_receiver.is_some()
            || self.batch_preview_receiver.is_some() || self.status_receiver.is_some() || self.fonts_receiver.is_some()
    }

    fn start_app_update_download(&mut self) {
        if self.app_update_download.is_some() || self.app_update_restarting { return; }
        let Some(package) = self.app_update_release.as_ref().filter(|release| release.newer).and_then(|release| release.package.clone()) else { return; };
        let install = match update_package::install_directory() { Ok(path) => path, Err(error) => { self.app_update_status = error; return; } };
        let (send, receive) = std::sync::mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.app_update_cancel = Some(cancel.clone()); self.app_update_download = Some(receive);
        self.app_update_progress = None;
        self.app_update_status = "Preparing the verified update download…".into();
        std::thread::spawn(move || {
            let result = update_package::prepare(&package, &install, &cancel, |message, done, total| { let _ = send.send(update_package::DownloadEvent::Progress(message, done, total)); });
            let _ = send.send(update_package::DownloadEvent::Finished(result));
        });
    }

    fn poll_app_update_download(&mut self, ctx: &egui::Context) {
        for _ in 0..64 {
            let Some(receiver) = &self.app_update_download else { break; };
            match receiver.try_recv() {
                Ok(update_package::DownloadEvent::Progress(message, done, total)) => {
                    if !self.app_update_cancel.as_ref().is_some_and(|cancel| cancel.load(std::sync::atomic::Ordering::Acquire)) { self.app_update_status = message; }
                    self.app_update_progress = Some((done, total));
                }
                Ok(update_package::DownloadEvent::Finished(result)) => {
                    let verified = result.is_ok() && !self.app_update_cancel.as_ref().is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Acquire));
                    match result {
                        // Publication is the worker's commit point. A later
                        // cancel click cannot undo an already verified stage.
                        Ok(prepared) => { self.app_update_status = "Update verified. Save your work, then restart to install it.".into(); self.app_update_prepared = Some(prepared); }
                        Err(error) => self.app_update_status = error,
                    }
                    self.app_update_download = None; self.app_update_cancel = None; self.app_update_progress = None;
                    self.finish_dialog_download(verified, ctx);
                    if self.app_update_exit_after_download { self.app_update_exit_after_download = false; self.request_document_action(PendingDocumentAction::Exit, ctx); }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.app_update_download = None; self.app_update_cancel = None; self.app_update_progress = None;
                    self.app_update_status = "The update download stopped unexpectedly. Nothing was installed.".into();
                    self.finish_dialog_download(false, ctx);
                    if self.app_update_exit_after_download { self.app_update_exit_after_download = false; self.request_document_action(PendingDocumentAction::Exit, ctx); }
                }
            }
        }
        if self.app_update_download.is_some() { ctx.request_repaint_after(std::time::Duration::from_millis(200)); }
    }

    fn can_export(&self) -> bool {
        self.preview_key.as_ref() == Some(&self.key()) && self.preview_receiver.is_none()
            && !self.canvas.is_dragging() && self.preview_snapshot.is_some()
            && self.preview_objects.is_some() && self.export_receiver.is_none()
    }

    fn export_dymo(&mut self) {
        if !self.can_export() { return; }
        let Some(path) = rfd::FileDialog::new().add_filter("DYMO labels", &["dymo"]).set_file_name("label.dymo").save_file() else { return; };
        if let Err(error) = destination_contents(&path).and_then(|original| self.start_dymo_write(path, original, false, false)) { self.file_status = error; }
    }

    fn start_dymo_write(&mut self, path: std::path::PathBuf, original: Option<Vec<u8>>, save: bool, continue_pending: bool) -> Result<(), String> {
        if self.export_receiver.is_some() || self.native_import_receiver.is_some() { return Err("Wait for the current label operation to finish before saving.".into()); }
        if !has_extension(&path, "dymo") { return Err("Choose the .dymo extension for a DYMO label.".into()); }
        if !save && self.project_path.as_deref().is_some_and(|active| same_destination(active, &path)) {
            return Err("Use Save to update the current DYMO label, or export to another file.".into());
        }
        if self.canvas.is_dragging() { return Err("Finish moving the object before saving.".into()); }
        let input = self.capture_dymo_export()?;
        let saved_key = save.then(|| self.document_key());
        let (send, receive) = std::sync::mpsc::channel();
        self.export_receiver = Some(receive);
        self.file_status = if save { "Saving DYMO label…" } else { "Exporting DYMO label…" }.into();
        std::thread::spawn(move || {
            let result = (|| {
                let bytes = input.render()?;
                let warning = write_native_label_with_warning(&path, &bytes, original.as_deref())?;
                Ok(LabelWrite { path, bytes, saved_key, continue_pending, warning })
            })();
            let _ = send.send(result);
        });
        Ok(())
    }

    fn capture_dymo_export(&self) -> Result<DymoExportInputs, String> {
        if self.features.has_counter() {
            return Err("Save this counter label as a .420p project to keep its sequence. Studio cannot reopen an exported DYMO counter for printing.".into());
        }
        let objects = self.features.capture_request(self.width_mm)?.as_array().cloned().unwrap_or_default();
        Ok(DymoExportInputs {
            frozen: if self.can_export() { self.preview_snapshot.clone().zip(self.preview_objects.clone()) } else { None },
            source: self.label_source(None), text: self.text.clone(),
            objects, layout: self.layout.clone(), removed: self.removed_objects.clone(),
        })
    }

    fn label_source(&self, fallback: Option<std::sync::mpsc::Sender<image::RgbaImage>>) -> sdk::LabelSource {
        sdk::LabelSource {
            template: self.template_path.clone(), image_path: self.image_path.clone(),
            native: self.native_template.clone(), monochrome: self.black_and_white,
            cutoff: self.threshold, width: self.width_mm, bold: self.bold, italic: self.italic,
            underline: self.underline, font: self.font.clone(), align: self.align.clone(), fallback,
        }
    }

    fn finish_label_write(&mut self, result: Result<LabelWrite, String>, ctx: &egui::Context) {
        self.export_receiver = None;
        match result {
            Err(error) => self.file_status = error,
            Ok(write) => {
                if let Some(key) = write.saved_key {
                    let format = if has_extension(&write.path, "420p") { "420P project" } else { "DYMO label" };
                    recents::record(&write.path); self.project_path = Some(write.path); self.saved_disk_snapshot = Some(write.bytes); self.saved_key = key;
                    let unchanged = self.saved_key == self.document_key();
                    self.file_status = if unchanged { format!("{format} saved.") }
                        else { format!("{format} saved. Newer edits are still unsaved.") };
                    if unchanged && write.continue_pending && write.warning.is_none()
                        && !self.data_tools.has_unsaved_contacts()
                        && let Some(action) = self.pending_document_action.take() { self.perform_document_action(action, ctx); }
                } else { self.file_status = "DYMO label exported.".into(); }
                if let Some(warning) = write.warning { self.file_status = warning; }
            }
        }
    }

    fn loses_editing_settings(&self) -> bool {
        self.guides != guides::Guides::default() || self.layout.is_locked()
            || self.features.has_preview_captured_datetime()
    }

    fn save_from_ui(&mut self, save_as: bool, continue_pending: bool) -> Option<Result<SaveState, String>> {
        if self.export_receiver.is_some() || self.native_import_receiver.is_some() {
            return Some(Err("Wait for the current label operation to finish before saving.".into()));
        }
        let current = !save_as && self.project_path.is_some();
        let path = if current { self.project_path.clone()? }
            else { save_label_dialog(self.project_path.as_deref()).save_file()? };
        if has_extension(&path, "dymo") && self.loses_editing_settings() {
            use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
            // Snapshot the file at picker confirmation, before the user can
            // leave the settings dialog open while another app saves there.
            let confirmed = if current { None } else {
                match destination_contents(&path) {
                    Ok(snapshot) => snapshot,
                    Err(error) => return Some(Err(error)),
                }
            };
            let choice = MessageDialog::new()
                .set_title("Keep Studio settings?")
                .set_description("DYMO labels keep the printed design but lose guides, layout locks and automatic date capture. Save a .420p project to keep those settings? Choose No to save DYMO only.")
                .set_buttons(MessageButtons::YesNoCancel)
                .show();
            match choice {
                MessageDialogResult::Yes => {
                    let target = rfd::FileDialog::new().add_filter("420P project", &["420p"])
                        .set_file_name(path.with_extension("420p").file_name()?.to_string_lossy()).save_file()?;
                    if !has_extension(&target, "420p") { return Some(Err("Choose a .420p filename to keep Studio settings.".into())); }
                    return Some(self.save_label_as_from_dialog(&target, continue_pending));
                }
                MessageDialogResult::No if !current => return Some(
                    self.start_dymo_write(path, confirmed, true, continue_pending).map(|()| SaveState::Pending)
                ),
                MessageDialogResult::No => {}
                _ => return None,
            }
        }
        Some(if current { self.save_label_current(continue_pending) }
            else { self.save_label_as_from_dialog(&path, continue_pending) })
    }

    fn save_label_as_from_dialog(&mut self, path: &std::path::Path, continue_pending: bool) -> Result<SaveState, String> {
        if self.export_receiver.is_some() || self.native_import_receiver.is_some() { return Err("Wait for the current label operation to finish before saving.".into()); }
        if has_extension(path, "420p") && self.native_template.is_some() {
            self.start_embedded_project_write(path.to_owned(), destination_contents(path)?, continue_pending)
        } else if has_extension(path, "420p") { self.save_as_from_dialog(path)?; Ok(SaveState::Complete) }
        else if has_extension(path, "dymo") { self.start_dymo_write(path.to_owned(), destination_contents(path)?, true, continue_pending)?; Ok(SaveState::Pending) }
        else { Err("Choose .420p for a 420P project or .dymo for a DYMO label.".into()) }
    }

    fn save_label_current(&mut self, continue_pending: bool) -> Result<SaveState, String> {
        if self.export_receiver.is_some() || self.native_import_receiver.is_some() { return Err("Wait for the current label operation to finish before saving.".into()); }
        let path = self.project_path.clone().ok_or("Use Save as to choose a file first.")?;
        if has_extension(&path, "420p") && self.native_template.is_some() {
            let snapshot = self.saved_disk_snapshot.clone().ok_or("Use Save as to choose a project file.")?;
            return self.start_embedded_project_write(path, Some(snapshot), continue_pending);
        }
        if !has_extension(&path, "dymo") { self.save_current()?; return Ok(SaveState::Complete); }
        let original = destination_contents(&path)?;
        if original.is_none() || original != self.saved_disk_snapshot { return Err("The label file changed outside this app. Use Save as to avoid overwriting those changes.".into()); }
        self.start_dymo_write(path, original, true, continue_pending)?;
        Ok(SaveState::Pending)
    }

    fn save_label_command(&mut self, save_as: bool) {
        self.file_status.clear();
        let result = self.save_from_ui(save_as, false);
        match result { Some(Ok(SaveState::Complete)) => { if let Some(path) = &self.project_path { recents::record(path); }
                if self.file_status.is_empty() { self.file_status = "420P project saved.".into(); } }, Some(Err(error)) => self.file_status = error, _ => {} }
    }

    fn has_print_content(&self) -> bool {
        if self.preview_image.is_some() && self.preview_key.as_ref() == Some(&self.key()) { return self.preview_has_ink; }
        !self.text.trim().is_empty() || !self.image_path.trim().is_empty() || !self.features.is_empty()
    }

    fn device_print_block(&self) -> Option<&sdk::PrintBlock> {
        self.device_status.as_ref()?.print_block.as_ref()
    }

    fn can_print(&self) -> bool {
        self.has_print_content() && self.preview_print_issue.is_none() && self.device_print_block().is_none()
            && self.connected == Some(true) && self.preview_key.as_ref() == Some(&self.key())
            && self.preview_receiver.is_none() && self.print_receiver.is_none() && !self.canvas.is_dragging() && self.preview_snapshot.is_some() && self.preview_objects.is_some()
            && ((self.features.is_empty() && !self.layout.is_manual()) || !self.design_mode)
    }

    fn queue_print(&mut self) {
        if !self.can_print() { return; }
        let objects = match self.preview_objects.clone() {
            Some(objects) => objects,
            None => { self.print_status = "Check the additional objects before printing.".into(); return; }
        };
        let snapshot = self.preview_snapshot.clone().expect("print requires a current preview snapshot");
        if self.features.has_counter() && self.copies > 1 {
            match sequence::plan(&objects, self.copies) {
                Ok(plan) => {
                    let jobs = plan.labels.into_iter().map(|objects| batch::Job { text: self.text.clone(), objects }).collect();
                    self.start_batch_jobs(jobs, snapshot);
                }
                Err(error) => self.print_status = error,
            }
            return;
        }
        let (send, receive) = std::sync::mpsc::channel();
        self.print_receiver = Some(receive);
        self.print_status = "Sending to DYMO…".into();
        let (text, copies) = (self.text.clone(), self.copies);
        std::thread::spawn(move || { let _ = send.send(PrintEvent::Single(sdk::print_snapshot(&snapshot, text, copies, objects))); });
    }

    fn start_batch_jobs(&mut self, jobs: Vec<batch::Job>, snapshot: std::sync::Arc<sdk::PrintSnapshot>) {
        if jobs.is_empty() || jobs.len() > batch::MAX_JOBS { self.print_status = "Choose between 1 and 100 labels.".into(); return; }
        if self.print_receiver.is_some() { self.print_status = "A print job is already running.".into(); return; }
        let (send, receive) = std::sync::mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.print_cancel = Some(cancel.clone()); self.print_receiver = Some(receive);
        self.print_status = format!("Checking {} labels before printing…", jobs.len());
        std::thread::spawn(move || {
            let mut counter_history = batch::CounterHistory::default();
            let result = batch::run(&jobs, &cancel,
                |job| {
                    let preview = sdk::preview_snapshot(snapshot.clone(), job.text.clone(), job.objects.clone())?;
                    preview.check_printable()?;
                    counter_history.check(job, &preview.counter_marks)
                },
                |job, _| sdk::print_snapshot(&snapshot, job.text.clone(), 1, job.objects.clone()),
                |progress| { let _ = send.send(PrintEvent::Progress(progress)); });
            let _ = send.send(PrintEvent::BatchDone(result));
        });
    }

    fn prepared_batch_jobs(&self) -> Result<Vec<batch::Job>, String> {
        if self.prepared_batch.is_empty() || self.prepared_batch.len() > batch::MAX_JOBS { return Err("Choose between 1 and 100 rows.".into()); }
        let objects = self.preview_objects.clone().ok_or("Generate the current label preview first.")?;
        let each = if self.features.has_counter() {
            sequence::plan(&objects, self.prepared_batch.len() as u16)?.labels
        } else { vec![objects; self.prepared_batch.len()] };
        self.prepared_batch.iter().zip(each).enumerate().map(|(index, (row, objects))| {
            let text = if self.text.is_empty() { row.clone() } else { format!("{}\n{row}", self.text) };
            if text.chars().count() > 500 { return Err(format!("Row {} would exceed the 500-character limit.", index + 1)); }
            Ok(batch::Job { text, objects })
        }).collect()
    }

    fn invalidate_batch_preview(&mut self) {
        self.preview_generation = self.preview_generation.wrapping_add(1);
        self.batch_preview_receiver = None;
        self.batch_preview_key = None;
        self.batch_preview_texture = None;
        if !self.prepared_batch.is_empty() {
            self.batch_status = "Preview the selected row again to check the updated label.".into();
        }
    }

    fn batch_key(&self) -> String {
        format!("{:?}", (self.preview_generation, self.key(), self.batch_selected, self.prepared_batch.get(self.batch_selected)))
    }

    fn preview_batch_row(&mut self) {
        if self.preview_receiver.is_some() || self.preview_key.as_ref() != Some(&self.key()) {
            self.batch_status = "Wait for the current label preview before previewing a batch row.".into(); return;
        }
        let Some(snapshot) = self.preview_snapshot.clone() else { self.batch_status = "Generate the current label preview first.".into(); return; };
        let job = match self.prepared_batch_jobs().and_then(|jobs| jobs.get(self.batch_selected).cloned().ok_or("Select a batch row.".into())) {
            Ok(job) => job,
            Err(error) => { self.batch_status = error; return; }
        };
        let key = self.batch_key();
        let (send, receive) = std::sync::mpsc::channel();
        self.batch_preview_key = None; self.batch_preview_texture = None; self.batch_preview_receiver = Some(receive); self.batch_status = "Generating row preview…".into();
        std::thread::spawn(move || { let _ = send.send((key, sdk::preview_snapshot(snapshot, job.text, job.objects))); });
    }

    fn queue_prepared_batch(&mut self) {
        if self.connected != Some(true) || self.device_print_block().is_some() || self.print_receiver.is_some() || self.canvas.is_dragging() || self.preview_key.as_ref() != Some(&self.key()) || self.batch_preview_key.as_ref() != Some(&self.batch_key()) {
            self.batch_status = "Connect the 420P and preview the selected row before printing.".into(); return;
        }
        let Some(snapshot) = self.preview_snapshot.clone() else { self.batch_status = "Generate the label preview first.".into(); return; };
        match self.prepared_batch_jobs() {
            Ok(jobs) => { self.batch_status = "Checking every row before printing.".into(); self.start_batch_jobs(jobs, snapshot); }
            Err(error) => self.batch_status = error,
        }
    }

    fn toolbar_state(&self, ctx: &egui::Context) -> toolbar::ToolbarState {
        let state = egui::text_edit::TextEditState::load(ctx, egui::Id::new("label-text-editor")).unwrap_or_default();
        let cursor = state.cursor.char_range().unwrap_or_else(|| egui::text::CCursorRange::one(egui::text::CCursor::new(self.text.chars().count())));
        let current = (cursor, self.text.clone());
        let undoer = state.undoer();
        toolbar::ToolbarState { can_print: self.can_print(), has_text: !self.text.is_empty(), can_undo: undoer.has_undo(&current), can_redo: undoer.has_redo(&current), has_selection: !cursor.is_empty(), bold: self.bold, italic: self.italic, underline: self.underline, rulers: self.show_rulers, can_toggle_rulers: true, can_change_units: true, metric: self.metric_units, can_fit: true, can_show_about: true, can_save: self.export_receiver.is_none() && self.native_import_receiver.is_none(), can_export: self.can_export(), layout_locked: self.layout.is_locked(), can_order: self.layout.can_order(), can_align_objects: self.layout.can_align_objects(), can_align_label: self.layout.can_align_to_label() && self.preview_key.as_ref() == Some(&self.key()) && self.printable_dimensions.is_some(), guides_visible: self.guides.is_visible(), guide_snap: self.guides.snapping_enabled() }
    }

    fn open_recent(&mut self, path: std::path::PathBuf, ctx: &egui::Context) {
        if path.is_file() {
            self.request_document_action(PendingDocumentAction::Open(path), ctx);
        } else {
            self.file_status = "That recent label is no longer available. Locate it using Open, or clear the recent list.".into();
        }
    }

    fn tray_action(&mut self, command: tray_menu::Command, ctx: &egui::Context) {
        use tray_menu::Command;
        use toolbar::Action;
        if self.pending_document_action.is_some() || self.native_import_receiver.is_some() || self.app_update_restarting || self.app_update_notice_version().is_some() { return; }
        match command {
            Command::Recent(path) => self.open_recent(path, ctx),
            Command::Refresh => {
                if self.status_receiver.is_none() && self.print_receiver.is_none() {
                    self.service_status = "Checking…".into();
                    self.start_status_check();
                    ctx.request_repaint();
                }
            }
            Command::New => self.toolbar_action(Action::New, ctx),
            Command::Open => self.toolbar_action(Action::Open, ctx),
            Command::Convert => self.toolbar_action(Action::ConvertDymo, ctx),
            Command::Settings => self.toolbar_action(Action::Preferences, ctx),
            Command::Updates => {
                self.app_update_scroll_requested = true;
                self.toolbar_action(Action::CheckAppUpdates, ctx);
            }
            Command::About => self.toolbar_action(Action::About, ctx),
            Command::Show | Command::Exit => {} // Handled directly even while the window is hidden.
        }
    }

    fn toolbar_action(&mut self, action: toolbar::Action, ctx: &egui::Context) {
        use toolbar::Action;
        match action {
            Action::LayoutPanel => self.show_layout = true,
            Action::GuidesPanel => self.show_guides = true,
            Action::ToggleGuides => self.guides.set_visible(!self.guides.is_visible()),
            Action::ToggleGuideSnap => self.guides.set_snapping(!self.guides.snapping_enabled()),
            Action::ToggleLayoutLock => self.layout.toggle_locked(),
            Action::LayoutOrder(order) => { self.layout.move_selected(order); },
            Action::LayoutAlignObjects(alignment) => if let Err(error) = self.layout.align_selected(alignment) { self.file_status = error; },
            Action::LayoutAlignLabel(alignment) => if self.preview_key.as_ref() == Some(&self.key()) && let Some((width, height)) = self.printable_dimensions && let Err(error) = self.layout.align_to_canvas(alignment, width, height) { self.file_status = error; },
            Action::New => self.request_document_action(PendingDocumentAction::New, ctx),
            Action::Open => if let Some(path) = open_label_dialog().pick_file() { self.request_document_action(PendingDocumentAction::Open(path), ctx); },
            Action::OpenRecent(index) => if let Some(path) = recents::load().get(index).cloned() { self.open_recent(path, ctx); },
            Action::ClearRecents => { recents::clear(); self.file_status = "Recent labels cleared.".into(); },
            Action::Save => self.save_label_command(false),
            Action::SaveAs => self.save_label_command(true),
            Action::ExportDymo => self.export_dymo(),
            Action::ImportData => self.data_tools.show_import = true,
            Action::ManageContacts => self.data_tools.show_contacts = true,
            Action::ImportTemplate => if let Some(path) = rfd::FileDialog::new().add_filter("DYMO labels", &["dymo", "label"]).pick_file() { self.request_document_action(PendingDocumentAction::Open(path), ctx); },
            Action::ConvertDymo => self.label_converter.open = true,
            Action::Image => if let Some(path) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file() { self.image_path = path.to_string_lossy().into_owned(); },
            Action::Print => self.queue_print(),
            Action::Text => if self.text.is_empty() { ctx.memory_mut(|memory| memory.request_focus(egui::Id::new("label-text-editor"))); } else { self.add_feature(features::FeatureKind::Text); },
            Action::Address => self.add_feature(features::FeatureKind::Address),
            Action::Shape => self.add_feature(features::FeatureKind::Shape),
            Action::Line => self.add_feature(features::FeatureKind::Line),
            Action::Barcode => self.add_feature(features::FeatureKind::Barcode),
            Action::Qr => self.add_feature(features::FeatureKind::Qr),
            Action::Date => self.add_feature(features::FeatureKind::Date),
            Action::Counter => self.add_feature(features::FeatureKind::Counter),
            Action::ToggleBold => self.bold = !self.bold,
            Action::ToggleItalic => self.italic = !self.italic,
            Action::ToggleUnderline => self.underline = !self.underline,
            Action::AlignLeft => self.align = "Left".into(),
            Action::AlignCentre => self.align = "Center".into(),
            Action::AlignRight => self.align = "Right".into(),
            Action::ZoomIn => self.zoom = (self.zoom.floor() + 1.0).min(4.0),
            Action::ZoomOut if self.zoom > 1.0 => self.zoom = self.zoom.ceil() - 1.0,
            Action::ZoomOut => {}
            Action::Zoom100 => self.zoom = 1.0,
            Action::Fit => self.fit_requested = true,
            Action::ToggleRulers => self.show_rulers = !self.show_rulers,
            Action::UnitsMetric => self.metric_units = true,
            Action::UnitsInches => self.metric_units = false,
            Action::HelpContents | Action::UserGuides => ctx.open_url(egui::OpenUrl::new_tab("https://www.dymo.co.uk/support?cfid=user-guide")),
            Action::About => self.show_about = true,
            Action::QuickTips => self.show_tips = true,
            Action::BuyLabels => ctx.open_url(egui::OpenUrl::new_tab("https://www.dymo.co.uk/labels-tapes/labelmanager-d1-tapes/")),
            Action::Register => ctx.open_url(egui::OpenUrl::new_tab("https://www.dymo.co.uk/support?cfid=product-registration")),
            Action::Preferences => self.show_preferences = true,
            Action::Exit => self.request_document_action(PendingDocumentAction::Exit, ctx),
            Action::CheckAppUpdates => {
                self.show_preferences = true;
                if !self.app_update_repository.trim().is_empty() { self.start_app_update_check(); }
            }
            Action::Undo | Action::Redo | Action::Cut | Action::Copy | Action::Paste | Action::SelectAll => self.toolbar_text_action(action, ctx),
        }
    }

    fn add_feature(&mut self, kind: features::FeatureKind) {
        match self.features.add(kind, self.width_mm) {
            Ok(()) => { self.design_mode = false; self.file_status = format!("Added {}. Edit it in Objects.", kind.label()); }
            Err(error) => self.file_status = error,
        }
    }

    fn toolbar_text_action(&mut self, action: toolbar::Action, ctx: &egui::Context) {
        use toolbar::Action;
        let id = egui::Id::new("label-text-editor");
        let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
        let cursor = state.cursor.char_range().unwrap_or_else(|| egui::text::CCursorRange::one(egui::text::CCursor::new(self.text.chars().count())));
        let count = self.text.chars().count();
        let [start, end] = cursor.sorted_cursors();
        let range = start.index.0.min(count)..end.index.0.min(count);
        let current = (cursor, self.text.clone());
        let mut undoer = state.undoer();
        match action {
            Action::Undo | Action::Redo => {
                let value = if action == Action::Undo { undoer.undo(&current) } else { undoer.redo(&current) }.cloned();
                if let Some((selection, text)) = value { self.text = text; state.cursor.set_char_range(Some(selection)); }
            }
            Action::Copy | Action::Cut if !range.is_empty() => {
                ctx.copy_text(text_range(&self.text, range.clone()).to_owned());
                if action == Action::Cut { undoer.add_undo(&current); replace_text_range(&mut self.text, range.clone(), ""); state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(range.start)))); }
            }
            Action::Paste => match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
                Ok(value) => { undoer.add_undo(&current); let caret = replace_text_range(&mut self.text, range, &value); state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(caret)))); }
                Err(e) => self.file_status = format!("Could not read clipboard: {e}"),
            },
            Action::SelectAll => state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(count)))),
            _ => {}
        }
        state.set_undoer(undoer); state.store(ctx, id); ctx.memory_mut(|memory| memory.request_focus(id));
    }
    // Exclude selection and transient UI state. Compare persisted object
    // fields directly on redraw so we serialise only when content changes.
    fn object_key(&self) -> std::cell::Ref<'_, str> {
        let mut cache = self.object_cache.borrow_mut();
        if !cache.features.same_contents(&self.features) || !cache.layout.same_contents(&self.layout)
            || cache.encoded.is_empty() {
            cache.features = self.features.clone();
            cache.layout = self.layout.clone();
            cache.encoded = format!("{:?}", (self.features.save_value(), self.layout.save_value()));
        }
        drop(cache);
        std::cell::Ref::map(self.object_cache.borrow(), |cached| cached.encoded.as_str())
    }

    fn key(&self) -> String {
        self.render_key(Some(self.threshold))
    }
    fn threshold_base_key(&self) -> String {
        self.render_key(None)
    }
    fn render_key(&self, threshold: Option<u8>) -> String {
        format!("{:?}{}", ((&self.template_path, &self.text, &self.image_path, self.black_and_white,
            threshold, self.width_mm, self.bold, self.italic, self.underline, &self.font, &self.align),
            &self.removed_objects, self.native_template.as_ref().map(|n| &n.key)), self.object_key())
    }
    fn keep_preview_during_threshold_change(&self) -> bool {
        !self.image_path.is_empty() && self.preview_image.is_some() && self.preview_base_key.as_ref() == Some(&self.threshold_base_key())
    }
    fn document_key(&self) -> String { format!("{:?}", (self.key(), self.guides.save_value())) }
    fn start_preview(&mut self, ctx: &egui::Context) {
        self.invalidate_batch_preview();
        let key = self.key();
        let objects = match self.features.capture_request(self.width_mm) {
            Ok(value) => value.as_array().cloned().unwrap_or_default(),
            Err(error) => { self.preview_key = None; self.preview_image = None; self.highres_design = None; self.preview_dimensions = None; self.printable_dimensions = None; self.printable_origin = None; self.preview_snapshot = None; self.preview_objects = None; self.all_layouts = None; self.empty_primary_text = None; self.pending_move = None; self.object_layouts.clear(); self.preview_status = error; self.preview_due = None; return; }
        };
        self.design_image_key = format!("{:?}", (&self.image_path, self.black_and_white, self.threshold));
        self.design_image = None;
        self.design_image_receiver = None;
        let fallback = (!self.image_path.trim().is_empty() && self.native_template.is_none()
            && self.features.is_empty() && !self.layout.is_manual()).then(|| {
                let (send, receive) = std::sync::mpsc::channel();
                self.design_image_receiver = Some(receive);
                send
            });
        let source = self.label_source(fallback);
        let (send, receive) = std::sync::mpsc::channel();
        self.preview_receiver = Some(receive); self.preview_key = None;
        if self.pending_move.is_none() && !self.keep_preview_during_threshold_change() { self.preview_image = None; self.highres_design = None; self.preview_dimensions = None; self.printable_dimensions = None; self.printable_origin = None; self.all_layouts = None; self.empty_primary_text = None; }
        self.preview_snapshot = None; self.preview_objects = None;
        self.preview_status = if self.keep_preview_during_threshold_change() { "Updating image threshold… Previous preview shown.".into() } else { "Generating preview…".into() }; self.pending_key = Some(key); self.preview_due = None;
        let text = self.text.clone();
        let layout = self.layout.clone();
        let removed = self.removed_objects.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = if layout.is_manual() {
                sdk::preview_reconciled(source, text, objects, layout, removed)
                    .map(|(layout, preview)| PreviewAttempt { layout: Some(layout), preview })
            } else {
                sdk::preview(source, text, objects)
                    .map(|preview| PreviewAttempt { layout: None, preview: Ok(preview) })
            };
            let _ = send.send(result);
            ctx.request_repaint();
        });
    }
    // Embedded DYMO projects can contain several MiB of artwork. Reopening
    // the staged file decodes and validates all of it. Share the export worker
    // lifecycle so typing can continue and restart still waits for verification.
    fn start_embedded_project_write(&mut self, path: std::path::PathBuf, original: Option<Vec<u8>>,
        continue_pending: bool) -> Result<SaveState, String> {
        let bytes = self.project_bytes()?;
        let saved_key = Some(self.document_key());
        let (send, receive) = std::sync::mpsc::channel();
        self.export_receiver = Some(receive);
        self.file_status = "Saving 420P project…".into();
        std::thread::spawn(move || {
            let result = project_io::write_checked_with_warning(&path, &bytes, original.as_deref(), Self::verify_project)
                .map(|warning| LabelWrite { path, bytes, saved_key, continue_pending, warning });
            let _ = send.send(result);
        });
        Ok(SaveState::Pending)
    }

    fn verify_project(staged: &std::path::Path) -> Result<(), String> {
        Self::default().load_project(staged)
            .map_err(|error| format!("The project could not be reopened. The existing file was kept. {error}"))
    }

    fn project_bytes(&self) -> Result<Vec<u8>, String> {
        let objects = self.features.project_value()?;
        let pending: Vec<_> = self.removed_objects.iter()
            .filter(|name| self.layout.contains(name)).collect();
        let template = if built_in_template(self.width_mm).as_ref() == Some(&self.template_path) { format!("builtin:{}", self.width_mm) } else { self.template_path.clone() };
        let value = serde_json::json!({"version":if self.native_template.is_some() {2} else {1},"text":self.text,"width":self.width_mm,"template":template,"image":self.image_path,"monochrome":self.black_and_white,"threshold":self.threshold,"bold":self.bold,"italic":self.italic,"underline":self.underline,"font":self.font,"align":self.align,"objects":objects,"layout":self.layout.save_value(),"guides":self.guides.save_value(),"pendingLayoutRemovals":pending,"nativeTemplate":self.native_template.as_ref().map(|n| n.value())});
        let bytes = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        if bytes.len() > project_io::PROJECT_LIMIT { return Err("The project exceeds the 24 MiB limit.".into()); }
        Ok(bytes)
    }
    fn save_as(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.save_as_expected(path, None)
    }
    /// Only call after the native Save As dialogue has accepted the path,
    /// including its overwrite confirmation when the destination exists.
    fn save_as_from_dialog(&mut self, path: &std::path::Path) -> Result<(), String> {
        match destination_contents(path)? {
            None => self.save_as(path),
            previous => self.save_as_expected(path, previous),
        }
    }
    fn save_as_expected(&mut self, path: &std::path::Path, previous: Option<Vec<u8>>) -> Result<(), String> {
        if path.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dymo") || e.eq_ignore_ascii_case("label")) {
            return Err("Save projects with the .420p extension. Use Export DYMO label for .dymo output; the original label was not changed.".into());
        }
        let bytes = self.project_bytes()?;
        if destination_contents(path)? != previous {
            return Err("The label file changed while preparing the save. Choose another file to avoid overwriting those changes.".into());
        }
        if let Some(warning) = project_io::write_checked_with_warning(path, &bytes, previous.as_deref(), Self::verify_project)? { self.file_status = warning; }
        self.project_path = Some(path.to_owned());
        self.saved_disk_snapshot = Some(bytes);
        self.saved_key = self.document_key();
        Ok(())
    }
    fn save_current(&mut self) -> Result<(), String> {
        let path = self.project_path.as_ref().ok_or("Use Save as to choose a file first.")?;
        if has_extension(path, "dymo") || has_extension(path, "label") { return Err("Use the DYMO save operation for native labels.".into()); }
        let current = project_io::read_label(path).map_err(|e| format!("Could not read the existing label: {e}"))?;
        if self.saved_disk_snapshot.as_ref() != Some(&current) { return Err("The label file changed outside this app. Use Save as to avoid overwriting those changes.".into()); }
        let bytes = self.project_bytes()?;
        if let Some(warning) = project_io::write_checked_with_warning(path, &bytes, Some(&current), Self::verify_project)? { self.file_status = warning; }
        self.saved_disk_snapshot = Some(bytes);
        self.saved_key = self.document_key();
        Ok(())
    }
    fn request_document_action(&mut self, action: PendingDocumentAction, ctx: &egui::Context) {
        if self.export_receiver.is_some() { self.file_status = "Wait for label saving or export to finish before changing documents, closing or restarting.".into(); return; }
        if matches!(action, PendingDocumentAction::Exit | PendingDocumentAction::InstallUpdate) && self.conversion_receiver.is_some() { self.file_status = "Wait for label conversion to finish before closing or restarting.".into(); return; }
        if self.app_update_restarting { return; }
        if matches!(action, PendingDocumentAction::Exit) && self.app_update_download.is_some() {
            self.app_update_exit_after_download = true;
            if let Some(cancel) = &self.app_update_cancel { cancel.store(true, std::sync::atomic::Ordering::Release); }
            self.app_update_status = "Cancelling the download before closing…".into(); return;
        }
        let closing = matches!(action, PendingDocumentAction::Exit | PendingDocumentAction::InstallUpdate);
        if closing && self.print_receiver.is_some() {
            self.print_status = "Wait for the current print job to finish, or cancel remaining labels, before exiting.".into();
            return;
        }
        if matches!(action, PendingDocumentAction::InstallUpdate) && self.update_printer_work_busy() { self.app_update_status = "Wait for printer operations to finish before restarting.".into(); return; }
        if self.document_key() != self.saved_key || (closing && self.data_tools.has_unsaved_contacts()) { self.pending_document_action = Some(action); }
        else { self.perform_document_action(action, ctx); }
    }
    fn reset_document_views(&mut self) {
        self.document_generation = self.document_generation.wrapping_add(1);
        self.invalidate_batch_preview();
        self.prepared_batch.clear();
        self.batch_selected = 0;
        self.batch_status.clear();
        self.show_batch = false;
        self.preview_image = None;
        self.highres_design = None;
        self.preview_dimensions = None;
        self.printable_dimensions = None;
        self.printable_origin = None;
        self.preview_snapshot = None;
        self.preview_objects = None;
        self.all_layouts = None;
        self.preview_key = None;
        self.pending_key = None;
        self.object_layouts.clear();
        self.empty_primary_text = None;
        self.pending_move = None;
        self.preview_context_target = None;
        self.right_click_selection = None;
        self.canvas.cancel();
        self.design_image = None;
        self.design_image_key.clear(); self.design_image_receiver = None;
        self.preview_base_key = None;
        self.preview_has_ink = false;
        self.preview_print_issue = None;
        self.threshold_image_blank = false;
        self.preview_status = "Generate a preview to see the label.".into();
        self.observed_key.clear();
        self.preview_due = Some(std::time::Instant::now());
    }

    fn perform_document_action(&mut self, action: PendingDocumentAction, ctx: &egui::Context) {
        if self.export_receiver.is_some() { self.file_status = "Wait for label saving or export to finish before changing documents, closing or restarting.".into(); return; }
        if matches!(action, PendingDocumentAction::Exit | PendingDocumentAction::InstallUpdate) && self.conversion_receiver.is_some() { self.file_status = "Wait for label conversion to finish before closing or restarting.".into(); return; }
        match action {
            PendingDocumentAction::New => {
                self.reset_document_views();
                self.native_template = None;
                self.template_path = built_in_template(self.width_mm).unwrap_or_default();
                self.text.clear(); self.image_path.clear(); self.features = features::Features::default(); self.layout = layout_tools::LayoutState::default(); self.guides = guides::Guides::default(); self.known_features.clear(); self.known_image = false; self.removed_objects.clear();
                self.bold = false; self.italic = false; self.underline = false; self.font = "Segoe UI".into(); self.align = "Center".into();
                self.project_path = None; self.saved_disk_snapshot = None;
                self.design_mode = true; self.file_status = "New label.".into(); self.saved_key = self.document_key();
                ctx.data_mut(|data| data.remove::<egui::text_edit::TextEditState>(egui::Id::new("label-text-editor")));
            }
            PendingDocumentAction::Open(path) => {
                if path.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("dymo") || e.eq_ignore_ascii_case("label")) {
                    let (send, receive) = std::sync::mpsc::channel(); self.native_import_receiver = Some(receive);
                    std::thread::spawn(move || { let result = native_labels::read(&path); let _ = send.send((path, result)); });
                    return;
                }
                self.file_status = match self.load_project(&path) { Ok(()) => { recents::record(&path); ctx.data_mut(|data| data.remove::<egui::text_edit::TextEditState>(egui::Id::new("label-text-editor"))); "Label opened.".into() }, Err(e) => e };
            }
            PendingDocumentAction::Exit => {
                if self.app_update_download.is_some() { self.request_document_action(PendingDocumentAction::Exit, ctx); return; }
                // The unsaved-changes dialogue is non-modal: printing may have
                // started since the exit request. Recheck at the final gate.
                if self.print_receiver.is_some() {
                    self.print_status = "Wait for the current print job to finish, or cancel remaining labels, before exiting.".into();
                    return;
                }
                self.allow_close = true; ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            PendingDocumentAction::InstallUpdate => {
                if self.update_printer_work_busy() || self.app_update_download.is_some() || self.app_update_restarting {
                    self.app_update_status = "Wait for printer operations and downloads to finish before restarting.".into(); return;
                }
                let Some(prepared) = self.app_update_prepared.clone() else { self.app_update_status = "Download and verify an update first.".into(); return; };
                let (send, receive) = std::sync::mpsc::channel();
                let Some(window) = self.app_window.clone() else { self.app_update_status = "Cannot verify the current app window for restart.".into(); return; };
                self.app_update_install_receiver = Some(receive); self.app_update_restarting = true;
                self.app_update_status = "Preparing the verified restart. Your current app will stay open if this fails.".into();
                std::thread::spawn(move || { let _ = send.send(updater::start(&prepared, &window)); });
            }
        }
    }
    fn load_project(&mut self, path: &std::path::Path) -> Result<(), String> {
        let bytes = project_io::read_bounded(path, project_io::PROJECT_LIMIT).map_err(|e| format!("Could not open label: {e}"))?;
        let v: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| format!("Invalid label file: {e}"))?;
        if !matches!(v["version"].as_u64(), Some(1 | 2)) { return Err("Unsupported label version.".into()); }
        let text = v["text"].as_str().ok_or("Label text missing")?;
        let width = v["width"].as_u64().ok_or("Tape width missing")?;
        if ![6, 9, 12, 19].contains(&width) || text.chars().count() > 500 { return Err("Invalid label text or tape width.".into()); }
        let template = v["template"].as_str().ok_or("Template missing")?;
        let image = v["image"].as_str().ok_or("Image path missing")?;
        let threshold = v["threshold"].as_u64().filter(|n| (1..=254).contains(n)).ok_or("Invalid image threshold")?;
        let monochrome = v["monochrome"].as_bool().ok_or("Image setting missing")?;
        let bold = v["bold"].as_bool().ok_or("Bold setting missing")?;
        let italic = v["italic"].as_bool().ok_or("Italic setting missing")?;
        let underline = v["underline"].as_bool().unwrap_or(false);
        let font = v["font"].as_str().unwrap_or("Segoe UI");
        let align = v["align"].as_str().unwrap_or("Center");
        if font.trim().is_empty() || font.len() > 128 || font.chars().any(char::is_control) || !["Left", "Center", "Right"].contains(&align) { return Err("Invalid text formatting.".into()); }
        let mut features = if let Some(objects) = v.get("objects") { features::Features::load_value(objects, width as u8)? } else { features::Features::default() };
        let native = v.get("nativeTemplate").filter(|value| !value.is_null()).map(native_labels::NativeLabel::from_value).transpose()?;
        if v["version"].as_u64() == Some(2) && native.is_none() { return Err("The embedded DYMO document is missing.".into()); }
        if native.as_ref().is_some_and(|n| n.width as u64 != width) { return Err("The embedded DYMO label width does not match the project.".into()); }
        let layout = layout_tools::LayoutState::load_value(v.get("layout").unwrap_or(&serde_json::Value::Null))?;
        let guides = guides::Guides::load_value(v.get("guides").unwrap_or(&serde_json::Value::Null))?;
        let mut pending_removals = Vec::new();
        if let Some(value) = v.get("pendingLayoutRemovals") {
            let rows = value.as_array().ok_or("Invalid pending layout removals.")?;
            // Older builds accumulated redundant entries while an object
            // was invalid. Only retained layout identities can need removal.
            let mut seen = std::collections::HashSet::new();
            for row in rows {
                let name = row.as_str().ok_or("Invalid pending layout removal.")?;
                let extra = name.strip_prefix("Extra").and_then(|s| s.parse::<u32>().ok()).is_some_and(|n| n > 0 && format!("Extra{n}") == name);
                if (!extra && name != "ImageObject0") || !seen.insert(name) { return Err("Invalid pending layout removal.".into()); }
                if layout.contains(name) { pending_removals.push(name.to_owned()); }
            }
        }
        let layout_value = layout.save_value();
        let layout_names = layout_value["objects"].as_array().into_iter().flatten().filter_map(|item| item["name"].as_str().map(str::to_owned));
        features.reserve_layout_names(layout_names.chain(pending_removals.iter().cloned()));
        let template = if let Some(document) = &native {
            features.reserve_native_names(&document.object_names);
            native_display_name(std::path::Path::new(template))
        } else if template == format!("builtin:{width}") {
            built_in_template(width as u8).ok_or("Built-in tape template is missing")?
        } else if template.starts_with("builtin:") {
            return Err("Invalid built-in template".into());
        } else { template.to_owned() };
        self.reset_document_views();
        self.text = text.to_owned(); self.width_mm = width as u8; self.template_path = template; self.image_path = image.to_owned();
        self.native_template = native;
        self.threshold = threshold as u8; self.black_and_white = monochrome; self.bold = bold; self.italic = italic;
        self.underline = underline; self.font = font.into(); self.align = align.into();
        self.features = features; self.layout = layout; self.guides = guides; self.known_features = self.features.names(); self.known_image = !self.image_path.is_empty(); self.removed_objects = pending_removals;
        if !self.features.is_empty() || self.layout.is_manual() { self.design_mode = false; }
        self.project_path = Some(path.to_owned()); self.saved_disk_snapshot = Some(bytes); self.saved_key = self.document_key();
        Ok(())
    }

    fn apply_native_label(&mut self, source: &std::path::Path, native: native_labels::NativeLabel) {
        self.reset_document_views();
        self.text = native.text.clone(); self.width_mm = native.width; self.font = native.font.clone(); self.bold = native.bold; self.italic = native.italic;
        self.underline = native.underline; self.align = native.align.clone(); self.template_path = native_display_name(source);
        self.image_path.clear(); self.features = features::Features::default();
        self.features.reserve_native_names(&native.object_names);
        self.native_template = Some(native); self.layout = layout_tools::LayoutState::default(); self.guides = guides::Guides::default();
        self.known_features.clear(); self.known_image = false; self.removed_objects.clear();
        self.design_mode = false; self.project_path = None; self.saved_disk_snapshot = None; self.saved_key = self.document_key();
        self.file_status = "DYMO label opened. Save as a .420p project or .dymo label; the original is unchanged until you choose to replace it.".into();
    }

    fn start_label_conversion(&mut self, request: label_conversion::Request) {
        if self.conversion_receiver.is_some() { self.file_status = "A label conversion is already running.".into(); return; }
        let (send, receive) = std::sync::mpsc::channel(); self.conversion_receiver = Some(receive);
        self.file_status = if request.recycle_originals { "Converting labels locally… Only verified originals are eligible for recycling." } else { "Converting labels locally… Originals will be kept." }.into();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)); self.label_converter.cancel = Some(cancel.clone());
        self.label_converter.status = "Finding matching labels…".into(); self.label_converter.details.clear();
        std::thread::spawn(move || {
            label_conversion::run(request, &cancel, |event| { let _ = send.send(event); }, convert_label_file);
        });
    }

    fn uses_sdk_geometry(&self) -> bool {
        !self.design_mode || self.highres_design.is_some()
            || (self.preview_image.is_some() && (self.native_template.is_some() || !self.features.is_empty() || self.layout.is_manual()))
    }

    fn preview_target_at(&self, point: egui::Pos2, label_rect: egui::Rect) -> Option<PreviewContextTarget> {
        if self.preview_key.as_ref() != Some(&self.key()) || !self.uses_sdk_geometry() { return None; }
        let ((label_width, label_height), (origin_x, origin_y), (width, height), snapshot) =
            (self.preview_dimensions?, self.printable_origin?, self.printable_dimensions?, self.all_layouts.as_ref()?);
        if label_width <= 0.0 || label_height <= 0.0 { return None; }
        let surface = canvas_layout::Surface { rect: egui::Rect::from_min_max(
            egui::pos2(label_rect.left() + label_rect.width() * (origin_x / label_width) as f32, label_rect.top() + label_rect.height() * (origin_y / label_height) as f32),
            egui::pos2(label_rect.left() + label_rect.width() * ((origin_x + width) / label_width) as f32, label_rect.top() + label_rect.height() * ((origin_y + height) / label_height) as f32)), width_mm: width, height_mm: height };
        if !surface.valid() { return None; }
        let mut objects = canvas_layout::objects_from_snapshot(snapshot).ok()?;
        if let Some(empty) = &self.empty_primary_text { objects.retain(|item| !item.name.eq_ignore_ascii_case(empty)); }
        let name = canvas_layout::topmost_at(&objects, surface, point)?.name.clone();
        let feature_names = self.features.names();
        if feature_names.iter().any(|item| item.eq_ignore_ascii_case(&name)) { return Some(PreviewContextTarget::Feature(name)); }
        let rows = snapshot.as_array()?;
        let template_objects = |kind: &str| rows.iter().filter(|row| row["Kind"].as_str() == Some(kind) && !feature_names.iter().any(|item| row["Name"].as_str().is_some_and(|name| item.eq_ignore_ascii_case(name)))).filter_map(|row| row["Name"].as_str()).collect::<Vec<_>>();
        if template_objects("TextObject") == [name.as_str()] { return Some(PreviewContextTarget::PrimaryText(name)); }
        if !self.image_path.is_empty() && template_objects("ImageObject") == [name.as_str()] { return Some(PreviewContextTarget::Image(name)); }
        Some(PreviewContextTarget::TemplateObject(name))
    }

    fn delete_preview_target(&mut self, target: &PreviewContextTarget) {
        if self.layout.is_locked() { self.file_status = "Unlock the layout before removing an object.".into(); return; }
        match target {
            PreviewContextTarget::PrimaryText(_) => self.text.clear(),
            PreviewContextTarget::Image(_) => self.image_path.clear(),
            PreviewContextTarget::Feature(name) => { self.features.remove_by_name(name); }
            PreviewContextTarget::TemplateObject(_) => { self.file_status = "Edit this object in the original DYMO template.".into(); }
        }
    }

    fn preview_context_menu(&mut self, response: &egui::Response, label_rect: egui::Rect) {
        if response.secondary_clicked() {
            self.preview_context_target = response.interact_pointer_pos().and_then(|point| self.preview_target_at(point, label_rect));
            if let Some(target) = &self.preview_context_target {
                self.features.select_by_name(target.name());
                self.layout.select_only(target.name());
            }
        }
        response.context_menu(|ui| {
            if let Some(target) = self.preview_context_target.clone() {
                ui.strong(target.name());
                if matches!(&target, PreviewContextTarget::PrimaryText(_)) {
                    if ui.button("Edit text").clicked() { ui.ctx().memory_mut(|memory| memory.request_focus(egui::Id::new("label-text-editor"))); ui.close(); }
                    if ui.button("Copy text").clicked() { ui.ctx().copy_text(self.text.clone()); ui.close(); }
                    ui.checkbox(&mut self.bold, "Bold"); ui.checkbox(&mut self.italic, "Italic"); ui.checkbox(&mut self.underline, "Underline");
                } else if let PreviewContextTarget::Feature(name) = &target {
                    if ui.button("Edit object in sidebar").clicked() { self.features.select_by_name(name); ui.close(); }
                } else if matches!(&target, PreviewContextTarget::Image(_)) {
                    ui.checkbox(&mut self.black_and_white, "Black and white");
                }
                let removable = !matches!(&target, PreviewContextTarget::TemplateObject(_)) && !self.layout.is_locked();
                if ui.add_enabled(removable, egui::Button::new("Delete object")).clicked() { self.delete_preview_target(&target); ui.close(); }
                ui.separator();
                if !self.layout.is_manual()
                    && ui.add_enabled(!self.layout.is_locked() && self.preview_key.as_ref() == Some(&self.key()), egui::Button::new("Enable manual layout")).clicked() {
                        if let Some(snapshot) = &self.all_layouts { match self.layout.enable_manual(snapshot) { Ok(()) => { self.layout.select_only(target.name()); self.design_mode = false; }, Err(error) => self.file_status = error } }
                        ui.close();
                    }
                for (label, order) in [("Bring to front", layout_tools::Order::Front), ("Bring forward", layout_tools::Order::Forward), ("Send backward", layout_tools::Order::Backward), ("Send to back", layout_tools::Order::Back)] {
                    if ui.add_enabled(self.layout.can_order(), egui::Button::new(label)).clicked() { self.layout.move_selected(order); ui.close(); }
                }
                ui.menu_button("Align to label", |ui| {
                    let enabled = self.layout.can_align_to_label() && self.preview_key.as_ref() == Some(&self.key()) && self.printable_dimensions.is_some();
                    for (label, direction) in [("Left", layout_tools::Alignment::Left), ("Centre", layout_tools::Alignment::Centre), ("Right", layout_tools::Alignment::Right), ("Top", layout_tools::Alignment::Top), ("Middle", layout_tools::Alignment::Middle), ("Bottom", layout_tools::Alignment::Bottom)] {
                        if ui.add_enabled(enabled, egui::Button::new(label)).clicked() { self.toolbar_action(toolbar::Action::LayoutAlignLabel(direction), ui.ctx()); ui.close(); }
                    }
                });
                if ui.button("Object layout…").clicked() { self.show_layout = true; ui.close(); }
            } else {
                ui.label("Label preview");
                if ui.button("Add text").clicked() { self.toolbar_action(toolbar::Action::Text, ui.ctx()); ui.close(); }
                if ui.button("Add image…").clicked() { self.toolbar_action(toolbar::Action::Image, ui.ctx()); ui.close(); }
                if ui.button("Object layout…").clicked() { self.show_layout = true; ui.close(); }
            }
        });
    }

    fn text_context_menu(&mut self, response: &egui::Response) {
        let text_id = egui::Id::new("label-text-editor");
        response.context_menu(|ui| {
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), text_id).unwrap_or_default();
            let cursor = state.cursor.char_range().unwrap_or_else(|| egui::text::CCursorRange::one(egui::text::CCursor::new(self.text.chars().count())));
            let [start, end] = cursor.sorted_cursors();
            let count = self.text.chars().count();
            let range = start.index.0.min(count)..end.index.0.min(count);
            let selected = range.start < range.end;
            let current = (cursor, self.text.clone());
            let mut undoer = state.undoer();
            if ui.add_enabled(undoer.has_undo(&current), egui::Button::new("Undo")).clicked() {
                if let Some((selection, text)) = undoer.undo(&current).cloned() { self.text = text; state.cursor.set_char_range(Some(selection)); }
                state.set_undoer(undoer); state.store(ui.ctx(), text_id); ui.ctx().memory_mut(|memory| memory.request_focus(text_id)); ui.close(); return;
            }
            if ui.add_enabled(undoer.has_redo(&current), egui::Button::new("Redo")).clicked() {
                if let Some((selection, text)) = undoer.redo(&current).cloned() { self.text = text; state.cursor.set_char_range(Some(selection)); }
                state.set_undoer(undoer); state.store(ui.ctx(), text_id); ui.ctx().memory_mut(|memory| memory.request_focus(text_id)); ui.close(); return;
            }
            ui.separator();
            if ui.add_enabled(selected, egui::Button::new("Cut")).clicked() {
                ui.ctx().copy_text(text_range(&self.text, range.clone()).to_owned());
                undoer.add_undo(&current);
                replace_text_range(&mut self.text, range.clone(), "");
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(range.start))));
                state.set_undoer(undoer); state.store(ui.ctx(), text_id); ui.ctx().memory_mut(|memory| memory.request_focus(text_id)); ui.close(); return;
            }
            if ui.add_enabled(selected, egui::Button::new("Copy")).clicked() {
                ui.ctx().copy_text(text_range(&self.text, range.clone()).to_owned()); ui.close(); return;
            }
            if ui.button("Paste").clicked() {
                match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
                    Ok(value) => {
                        undoer.add_undo(&current);
                        let caret = replace_text_range(&mut self.text, range.clone(), &value);
                        state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(caret))));
                        state.set_undoer(undoer); state.store(ui.ctx(), text_id); ui.ctx().memory_mut(|memory| memory.request_focus(text_id));
                    }
                    Err(e) => self.file_status = format!("Could not read clipboard: {e}"),
                }
                ui.close(); return;
            }
            if ui.add_enabled(selected, egui::Button::new("Delete selection")).clicked() {
                undoer.add_undo(&current); replace_text_range(&mut self.text, range.clone(), "");
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(range.start))));
                state.set_undoer(undoer); state.store(ui.ctx(), text_id); ui.ctx().memory_mut(|memory| memory.request_focus(text_id)); ui.close(); return;
            }
            if ui.add_enabled(count > 0, egui::Button::new("Select all text")).clicked() {
                state.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(count))));
                state.store(ui.ctx(), text_id); ui.ctx().memory_mut(|memory| memory.request_focus(text_id)); ui.close(); return;
            }
            ui.separator();
            ui.checkbox(&mut self.bold, "Bold");
            ui.checkbox(&mut self.italic, "Italic");
            ui.checkbox(&mut self.underline, "Underline");
            ui.menu_button("Alignment", |ui| {
                for (value, display) in [("Left", "Left"), ("Center", "Centre"), ("Right", "Right")] {
                    if ui.selectable_value(&mut self.align, value.to_owned(), display).clicked() { ui.close(); }
                }
            });
            if !self.image_path.is_empty() && ui.add_enabled(!self.layout.is_locked(), egui::Button::new("Remove image")).clicked() { self.image_path.clear(); ui.close(); }
            if ui.button("Object layout…").clicked() { self.show_layout = true; ui.close(); }
        });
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
            if self.tray.is_none() { self.poll_printer(ui.ctx()); }
            if let Some(receiver) = &self.native_import_receiver {
                match receiver.try_recv() {
                    Ok((path, Ok(native))) => { self.native_import_receiver = None; self.apply_native_label(&path, native); recents::record(&path); ui.ctx().data_mut(|data| data.remove::<egui::text_edit::TextEditState>(egui::Id::new("label-text-editor"))); }
                    Ok((_, Err(error))) => { self.native_import_receiver = None; self.file_status = format!("Could not open DYMO label: {error}"); }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.native_import_receiver = None; self.file_status = "The DYMO import worker stopped; the current label was kept.".into(); }
                    Err(std::sync::mpsc::TryRecvError::Empty) => { ui.spinner(); ui.label("Opening DYMO label…"); ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)); return; }
                }
            }
            while let Some(result) = self.conversion_receiver.as_ref().map(|receiver| receiver.try_recv()) {
                match result {
                    Ok(label_conversion::Event::Progress { processed, total }) => self.label_converter.status = format!("Processed {processed} of {total} labels…"),
                    Ok(label_conversion::Event::Finished(summary)) => {
                        self.label_converter.finish(summary); self.file_status = self.label_converter.status.clone();
                        self.conversion_receiver = None; break;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.file_status = "Conversion stopped unexpectedly. Source labels were not changed.".into(); self.label_converter.status = self.file_status.clone(); self.label_converter.cancel = None; self.conversion_receiver = None; break; }
                    Err(std::sync::mpsc::TryRecvError::Empty) => { ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)); break; }
                }
            }
            ui.painter().rect_filled(ui.max_rect(), 0.0, ui.visuals().panel_fill);
            // A verified, user-requested update can enter restart here. Do not
            // start another preview or printer check after the final busy check.
            self.poll_app_update_download(ui.ctx());
            if self.app_update_restarting {
                let received = self.app_update_install_receiver.as_ref().map(|receiver| receiver.try_recv());
                match received {
                    Some(Ok(Ok(()))) => { self.app_update_install_receiver = None; self.allow_close = true; ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close); }
                    Some(Ok(Err(error))) => { self.app_update_install_receiver = None; self.app_update_restarting = false; self.app_update_status = error; }
                    Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => { self.app_update_install_receiver = None; self.app_update_restarting = false; self.app_update_status = "The restart worker stopped. The current app has been kept open.".into(); }
                    _ => {}
                }
                if self.app_update_restarting {
                    ui.heading("Installing app update"); ui.label(&self.app_update_status); ui.spinner();
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)); return;
                }
                self.show_preferences = true;
                self.app_update_scroll_requested = true;
            }
            let dropped = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect::<Vec<_>>());
            if self.app_update_notice_version().is_none() && let Some(path) = dropped.first().filter(|_| dropped.len() == 1) && startup_label_path([path.clone().into_os_string()]).is_some() { self.request_document_action(PendingDocumentAction::Open(path.clone()), ui.ctx()); }
            if self.pending_document_action.is_none() && self.app_update_notice_version().is_none() {
                let action = ui.input_mut(|input| {
                    if input.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::S) { Some(toolbar::Action::SaveAs) }
                    else if input.consume_key(egui::Modifiers::CTRL, egui::Key::N) { Some(toolbar::Action::New) }
                    else if input.consume_key(egui::Modifiers::CTRL, egui::Key::O) { Some(toolbar::Action::Open) }
                    else if input.consume_key(egui::Modifiers::CTRL, egui::Key::S) { Some(if self.project_path.is_some() { toolbar::Action::Save } else { toolbar::Action::SaveAs }) }
                    else if input.consume_key(egui::Modifiers::CTRL, egui::Key::P) { Some(toolbar::Action::Print) }
                    else if input.consume_key(egui::Modifiers::NONE, egui::Key::F1) { Some(toolbar::Action::HelpContents) }
                    else { None }
                });
                if let Some(action) = action { self.toolbar_action(action, ui.ctx()); }
            }
            if let Some(receiver) = &self.fonts_receiver {
                match receiver.try_recv() {
                    Ok(Ok(fonts)) => { self.fonts = fonts; self.fonts_receiver = None; }
                    Ok(Err(_)) | Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.fonts_receiver = None; }
                    Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(500)),
                }
            }
            if let Some(receiver) = &self.export_receiver {
                match receiver.try_recv() {
                    Ok(result) => self.finish_label_write(result, ui.ctx()),
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.file_status = "Saving or exporting stopped unexpectedly. Check the destination before retrying.".into(); self.export_receiver = None; }
                    Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)),
                }
            }
            if let Some(receiver) = &self.app_update_receiver {
                match receiver.try_recv() {
                    Ok((repository, result)) => {
                        if app_updates::normalise_repository(&self.app_update_repository).ok().as_deref() == Some(repository.as_str()) {
                            match result {
                                Ok(release) => {
                                    self.app_update_status = if release.newer { format!("App update available: {}", release.version) } else { format!("No newer app release. Latest published version: {}", release.version) };
                                    self.app_update_release = Some(release);
                                }
                                Err(error) => { self.app_update_status = error; self.app_update_release = None; }
                            }
                        }
                        self.app_update_receiver = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.app_update_status = "App update check stopped unexpectedly. Try again.".into(); self.app_update_receiver = None; }
                    Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)),
                }
            }
            if let Some(receiver) = &self.print_receiver {
                match receiver.try_recv() {
                    Ok(PrintEvent::Single(Ok(()))) => { self.print_status = "Print job accepted by DYMO.".into(); self.print_receiver = None; }
                    Ok(PrintEvent::Single(Err(error))) => { self.print_status = error; self.print_receiver = None; }
                    Ok(PrintEvent::Progress(progress)) => {
                        self.print_status = match progress.phase {
                            batch::Phase::Preflight => format!("Checking label {} of {} before printing…", progress.completed, progress.total),
                            batch::Phase::Submit => format!("{} of {} label jobs accepted by DYMO…", progress.accepted, progress.total),
                        };
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                    }
                    Ok(PrintEvent::BatchDone(outcome)) => {
                        self.print_status = match outcome {
                            batch::Outcome::Completed { accepted } => format!("{accepted} label jobs accepted by DYMO."),
                            batch::Outcome::Cancelled { accepted, .. } => format!("Cancelled; {accepted} label jobs were accepted by DYMO."),
                            batch::Outcome::InvalidInput(error) => error,
                            batch::Outcome::PreflightFailed { label, reason } => format!("Label {label} could not be checked: {reason}. No labels were sent."),
                            batch::Outcome::SubmitFailed { label, accepted, reason, .. } => format!("Stopped at label {label}; {accepted} earlier jobs were accepted. The last job may have been submitted; check the queue before retrying. {reason}"),
                        };
                        self.print_receiver = None; self.print_cancel = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.print_status = "Print worker stopped unexpectedly. Check the print queue before retrying.".into(); self.print_receiver = None; self.print_cancel = None; }
                    Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)),
                }
            }
            if let Some(receiver) = &self.preview_receiver {
                match receiver.try_recv() {
                    Ok(Ok(attempt)) => {
                        let completed_key = self.pending_key.take();
                        if completed_key.as_ref() == Some(&self.key()) {
                            if let Some(mut layout) = attempt.layout { layout.restore_selection(&self.layout.selected_names()); self.layout = layout; self.removed_objects.clear(); self.observed_key = self.key(); }
                            match attempt.preview {
                            Ok(preview) => {
                            self.preview_dimensions = preview.dimensions_mm;
                            self.printable_dimensions = preview.printable_dimensions_mm;
                            self.printable_origin = preview.printable_origin_mm;
                            self.preview_objects = Some(preview.objects);
                            self.all_layouts = preview.all_layouts.map(serde_json::Value::Array);
                            self.empty_primary_text = preview.empty_primary_text;
                            self.threshold_image_blank = preview.threshold_image_blank;
                            self.pending_move = None;
                            self.preview_base_key = Some(self.threshold_base_key());
                            self.preview_snapshot = Some(preview.snapshot);
                            self.highres_design = preview.design_image.map(|image| {
                                let pixels = egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw());
                                ui.ctx().load_texture("dymo-highres-design", pixels, egui::TextureOptions::LINEAR)
                            });
                            self.object_layouts = preview.object_layouts;
                            let adjustments = preview.adjusted_objects;
                            let image = preview.image;
                            if image.width() > 0 && image.height() > 0 {
                                let [r, g, b, a] = preview.paper.0;
                                self.preview_paper = if a == 0 { Color32::WHITE } else { Color32::from_rgb(r, g, b) };
                            }
                            self.preview_has_ink = preview.has_ink;
                            self.preview_print_issue = preview.print_issue;
                            let size = [image.width() as usize, image.height() as usize];
                            let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                            self.preview_image = Some(ui.ctx().load_texture("dymo-preview", pixels, egui::TextureOptions::NEAREST));
                            self.preview_status = if adjustments.is_empty() { "Preview generated by DYMO SDK.".into() } else { "DYMO adjusted object sizes or positions; check the print preview and object measurements.".into() };
                            self.preview_key = Some(self.key());
                            }
                            Err(error) => { self.pending_move = None; self.preview_status = error; }
                            }
                        }
                        self.preview_receiver = None;
                    }
                    Ok(Err(error)) => { if self.pending_key.take().as_ref() == Some(&self.key()) { self.pending_move = None; self.preview_status = error; } self.preview_receiver = None; }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.preview_status = "Preview worker stopped unexpectedly.".into(); self.preview_receiver = None; }
                    Err(std::sync::mpsc::TryRecvError::Empty) => { ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)); }
                }
            }
            if let Some(receiver) = &self.batch_preview_receiver {
                match receiver.try_recv() {
                    Ok((key, Ok(preview))) => {
                        if key == self.batch_key() {
                            let printable = preview.check_printable();
                            let image = preview.image;
                            let pixels = egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw());
                            self.batch_preview_texture = Some(ui.ctx().load_texture("batch-preview", pixels, egui::TextureOptions::NEAREST));
                            match printable {
                                Ok(()) => { self.batch_preview_key = Some(key); self.batch_status = "Row rendered by DYMO. Every batch row will be checked before any are sent.".into(); }
                                Err(issue) => { self.batch_preview_key = None; self.batch_status = issue; }
                            }
                        } else if !self.prepared_batch.is_empty() { self.batch_status = "The label or selected row changed; preview it again.".into(); }
                        self.batch_preview_receiver = None;
                    }
                    Ok((key, Err(error))) => { if key == self.batch_key() { self.batch_status = error; } self.batch_preview_receiver = None; }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.batch_status = "Row preview stopped unexpectedly.".into(); self.batch_preview_receiver = None; }
                    Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)),
                }
            }
            if let Some(receiver) = &self.design_image_receiver {
                match receiver.try_recv() {
                    Ok(image) => {
                        if self.highres_design.is_none() {
                            let pixels = egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw());
                            self.design_image = Some(ui.ctx().load_texture("design-image", pixels, egui::TextureOptions::LINEAR));
                        }
                        self.design_image_receiver = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.design_image_receiver = None; }
                    Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(250)),
                }
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Frame::new().inner_margin(16).show(ui, |ui| {
            let toolbar_state = self.toolbar_state(ui.ctx());
            if let Some(action) = toolbar::menu_bar(ui, &toolbar_state) { self.toolbar_action(action, ui.ctx()); }
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                let compact = ui.available_width() < 800.0;
                if compact { ui.spacing_mut().item_spacing.x = 5.0; }
                studio_icon::show(ui, if compact { 26.0 } else { 34.0 });
                ui.heading(RichText::new(branding::APP_NAME).size(if compact { 20.0 } else { 23.0 }).strong());
                ui.add_space(6.0);
                egui::Frame::new().fill(ui.visuals().faint_bg_color).corner_radius(15)
                    .inner_margin(egui::Margin::symmetric(10, 5)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let colour = match self.connected {
                                Some(true) => Color32::from_rgb(39, 184, 120),
                                Some(false) => Color32::from_rgb(227, 100, 94),
                                None => Color32::GRAY,
                            };
                            let (circle, _) = ui.allocate_exact_size(Vec2::splat(9.0), egui::Sense::hover());
                            ui.painter().circle_filled(circle.center(), 4.0, colour);
                            ui.label(&self.service_status);
                        });
                    }).response.on_hover_ui(|ui| self.device_status_ui(ui, true));
                if ui.add_enabled(self.status_receiver.is_none() && self.print_receiver.is_none(), egui::Button::new("Refresh").frame_when_inactive(false)).on_hover_text("Read the printer connection, battery and cassette status").clicked() {
                    self.service_status = "Checking…".into();
                    self.start_status_check();
                    ui.ctx().request_repaint();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if self.tray.is_some() && ui.button("Minimise to tray").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Visible(false));
                    }
                    if ui.button("Save as…").clicked() { self.save_label_command(true); }
                    if ui.button("Open…").clicked() && let Some(path) = open_label_dialog().pick_file() {
                        self.request_document_action(PendingDocumentAction::Open(path), ui.ctx());
                    }
                });
            });
            if !self.file_status.is_empty() { ui.label(&self.file_status); }
            if let Some(error) = &self.tray_error { ui.label(format!("Notification area unavailable: {error}")); }
            self.device_status_ui(ui, false);
            ui.add_space(6.0);
            let sidebar_width = (ui.available_width() * 0.27).clamp(244.0, 296.0);
            ui.horizontal_top(|ui| {
            ui.allocate_ui_with_layout(Vec2::new(48.0, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
                if let Some(action) = toolbar::object_rail(ui) { self.toolbar_action(action, ui.ctx()); }
            });
            ui.allocate_ui_with_layout(Vec2::new(sidebar_width, 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            appearance::panel(ui, 12).show(ui, |ui| {
            ui.set_width(sidebar_width - 26.0);
            ui.strong("Tape width");
            let cell_width = (ui.available_width() - ui.spacing().item_spacing.x) / 2.0;
            for row in [[6, 9], [12, 19]] {
                ui.horizontal(|ui| {
                    ui.spacing_mut().button_padding.x = 4.0;
                    for width in row {
                        let selected = self.width_mm == width;
                        let button = egui::Button::new(tape_width_label(width)).selected(selected)
                            .min_size(Vec2::new(cell_width, 32.0));
                        if !ui.add(button).clicked() || selected { continue; }
                        self.width_mm = width;
                        if let Some(native) = &self.native_template { self.width_mm = native.width; self.file_status = "This DYMO label retains its original tape width. Choose a different template to start a resized label.".into(); continue; }
                        self.template_path = built_in_template(width).unwrap_or_default();
                        self.native_template = None;
                        self.preview_image = None;
                        self.preview_key = None;
                    }
                });
            }
            ui.separator();
            ui.strong("Template");
            let template_name = std::path::Path::new(&self.template_path).file_name().and_then(|name| name.to_str()).unwrap_or("No template selected");
            ui.add(egui::Label::new(template_name).truncate()).on_hover_text(&self.template_path);
            ui.collapsing("Change template", |ui| {
                if ui.add(egui::TextEdit::singleline(&mut self.template_path).id_salt(("template-path", self.document_generation)).desired_width(ui.available_width())).changed() { self.native_template = None; }
                if ui.button("Browse…").clicked()
                    && let Some(path) = rfd::FileDialog::new().add_filter("DYMO labels", &["dymo", "label"]).pick_file() { self.template_path = path.to_string_lossy().into_owned(); self.native_template = None; }
            });
            ui.separator();
            ui.strong("Image");
            ui.horizontal(|ui| {
                if ui.button("Choose…").clicked()
                    && let Some(path) = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file() { self.image_path = path.to_string_lossy().into_owned(); }
                if !self.image_path.is_empty() && ui.add_enabled(!self.layout.is_locked(), egui::Button::new("Remove")).clicked() { self.image_path.clear(); }
            });
            if !self.image_path.is_empty() {
                let image_name = std::path::Path::new(&self.image_path).file_name().and_then(|name| name.to_str()).unwrap_or("Selected image");
                ui.add(egui::Label::new(image_name).truncate()).on_hover_text(&self.image_path);
                ui.checkbox(&mut self.black_and_white, "Black and white");
                if self.black_and_white {
                    ui.spacing_mut().slider_width = (ui.available_width() - 134.0).max(60.0);
                    ui.add(egui::Slider::new(&mut self.threshold, 1..=254).text("Threshold"));
                }
                if self.black_and_white && self.preview_key.as_ref() == Some(&self.key()) && self.threshold_image_blank {
                    ui.label(RichText::new("No black pixels at this threshold. Increase it to reveal darker parts of the image.").small().color(ui.visuals().warn_fg_color));
                }
            }
            if !self.features.is_empty() {
                ui.add_space(8.0);
                ui.separator();
                ui.strong("Objects");
                self.features.ui(ui, self.width_mm, self.document_generation, self.layout.is_locked());
            }
            ui.separator();
            if ui.add_enabled(self.preview_receiver.is_none() && !self.template_path.trim().is_empty(), egui::Button::new("Refresh preview").min_size(Vec2::new(ui.available_width(), 32.0))).clicked() {
                self.start_preview(ui.ctx());
            }
            });
            });
            ui.allocate_ui_with_layout(Vec2::new(ui.available_width().max(0.0), 0.0), egui::Layout::top_down(egui::Align::Min), |ui| {
            appearance::panel(ui, 12).show(ui, |ui| {
            formatting_controls(ui, &mut self.bold, &mut self.italic, &mut self.underline, &mut self.font, &self.fonts, &mut self.align);
            ui.add_space(2.0);
            egui::Frame::new().fill(Color32::WHITE).corner_radius(5)
                .stroke(egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color))
                .inner_margin(8).show(ui, |ui| {
                ui.visuals_mut().override_text_color = Some(Color32::BLACK);
                ui.visuals_mut().text_cursor.stroke = egui::Stroke::new(2.0, Color32::BLACK);
                let text_id = egui::Id::new("label-text-editor");
                let previous_selection = egui::text_edit::TextEditState::load(ui.ctx(), text_id)
                    .and_then(|state| state.cursor.char_range()).filter(|range| !range.is_empty());
                if ui.input(|input| input.pointer.button_pressed(egui::PointerButton::Secondary)) {
                    self.right_click_selection = previous_selection;
                }
                let response = ui.add_sized([ui.available_width(), 64.0], egui::TextEdit::multiline(&mut self.text)
                    .id(text_id)
                    .desired_rows(2)
                    .hint_text(RichText::new("Type your label here").color(Color32::from_gray(99)))
                    .font(egui::FontId::proportional(20.0))
                    .horizontal_align(match self.align.as_str() { "Left" => egui::Align::Min, "Right" => egui::Align::Max, _ => egui::Align::Center })
                    .vertical_align(egui::Align::Center)
                    .frame(egui::Frame::NONE)
                    .char_limit(500));
                if response.secondary_clicked()
                    && let (Some(selection), Some(mut state)) = (self.right_click_selection.take(), egui::text_edit::TextEditState::load(ui.ctx(), text_id)) {
                        state.cursor.set_char_range(Some(selection));
                        state.store(ui.ctx(), text_id);
                    }
                self.text_context_menu(&response);
                });
            });
            ui.add_space(1.0);
            appearance::panel(ui, 12).show(ui, |ui| {
            let source_size = self.preview_image.as_ref().map(|image| image.size_vec2()).unwrap_or(Vec2::new(169.0, 38.0));
            let margin = if self.show_rulers && self.preview_dimensions.is_some() { Vec2::new(36.0, 22.0) } else { Vec2::ZERO };
            let available_width = ui.available_width();
            let mut recentre = self.fit_requested;
            if self.fit_requested {
                self.zoom = ((available_width - margin.x).max(1.0) / source_size.x).min(4.0);
                self.fit_requested = false;
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.spacing_mut().button_padding.x = 7.0;
                let compact = available_width < 440.0;
                ui.selectable_value(&mut self.design_mode, true, if compact { "Design" } else { "Smooth design" })
                    .on_hover_text("Smooth design at high resolution");
                ui.selectable_value(&mut self.design_mode, false, if compact { "Print preview" } else { "DYMO print preview" })
                    .on_hover_text("Preview at DYMO printer resolution");
                let space = ui.available_size_before_wrap().x - 4.0 * 38.0 - 16.0;
                if space > 0.0 { ui.add_space(space); }
                for zoom in [1.0_f32, 2.0, 3.0, 4.0] {
                    let button = egui::Button::selectable(self.zoom == zoom, format!("{}×", zoom as u8))
                        .min_size(Vec2::new(38.0, 28.0));
                    if ui.add(button).clicked() {
                        self.zoom = zoom;
                        recentre = true;
                    }
                }
            });
            let size = source_size * self.zoom;
            // Preserve wheel panning between frames. Re-centre on changes
            // from the View menu, the zoom buttons or a resized window.
            let view = (self.zoom, available_width, margin.x);
            let view_id = ui.id().with("preview-viewport");
            recentre |= ui.ctx().data_mut(|data| {
                if data.get_temp(view_id) == Some(view) { return false; }
                data.insert_temp(view_id, view);
                true
            });
            let canvas_size = Vec2::new(available_width, (size.y + margin.y + 24.0).max(140.0));
            let canvas = egui::Rect::from_min_size(ui.next_widget_position(), canvas_size);
            #[cfg(test)]
            ui.ctx().data_mut(|data| data.insert_temp(egui::Id::new("test-workspace-rect"), canvas));
            ui.painter().rect_filled(canvas, 6.0, ui.visuals().extreme_bg_color);
            ui.scope(|ui| {
                ui.set_min_size(canvas_size);
                ui.add_space((canvas_size.y - size.y - margin.y) / 2.0);
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                ui.style_mut().always_scroll_the_only_direction = true;
                let mut scroll = egui::ScrollArea::horizontal().id_salt("label-preview-scroll").max_width(available_width)
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
                if recentre { scroll = scroll.horizontal_scroll_offset(((size.x + margin.x - available_width) / 2.0).max(0.0)); }
                scroll.show(ui, |ui| {
            let (space, _) = ui.allocate_exact_size(Vec2::new(available_width.max(size.x + margin.x), size.y + margin.y), egui::Sense::hover());
            let outer_rect = egui::Rect::from_center_size(space.center(), size + margin);
            let preview_response = ui.interact(outer_rect, ui.id().with("label-surface"), egui::Sense::click_and_drag());
            let rect = egui::Rect::from_min_size(outer_rect.min + margin, size);
            #[cfg(test)]
            ui.ctx().data_mut(|data| data.insert_temp(egui::Id::new("test-label-preview-rect"), rect));
            if self.show_rulers && let Some((length, width)) = self.preview_dimensions { draw_rulers(ui, rect, length, width, self.metric_units); }
            self.preview_context_menu(&preview_response, rect);
            if self.design_mode && let Some(image) = &self.highres_design {
                ui.painter().image(image.id(), rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
            } else if self.design_mode && self.native_template.is_none() && !self.uses_sdk_geometry() {
                let painter = ui.painter().with_clip_rect(rect);
                painter.rect_filled(rect, 0.0, self.preview_paper);
                let padding = (rect.height() * 0.12).max(3.0);
                let mut text_rect = rect.shrink(padding);
                let current_image_key = format!("{:?}", (&self.image_path, self.black_and_white, self.threshold));
                if let Some(image) = self.design_image.as_ref().filter(|_| current_image_key == self.design_image_key) {
                    let extent = (rect.height() - 2.0 * padding).max(1.0).min(text_rect.width() * 0.45);
                    let source = image.size_vec2();
                    let factor = (extent / source.x).min(extent / source.y);
                    let image_size = source * factor;
                    let image_rect = egui::Rect::from_min_size(egui::pos2(text_rect.left(), rect.center().y - image_size.y / 2.0), image_size);
                    painter.image(image.id(), image_rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
                    text_rect.min.x = (image_rect.right() + padding).min(text_rect.right());
                }
                if !self.text.is_empty() && text_rect.is_positive() {
                    let mut font_size = (rect.height() * 0.48).max(6.0);
                    let galley = loop {
                        let mut job = egui::text::LayoutJob::default();
                        job.wrap.max_width = text_rect.width().max(1.0);
                        job.append(&self.text, 0.0, egui::TextFormat {
                            font_id: egui::FontId::proportional(font_size),
                            color: Color32::BLACK,
                            italics: self.italic,
                            underline: if self.underline { egui::Stroke::new(1.0, Color32::BLACK) } else { egui::Stroke::NONE },
                            ..Default::default()
                        });
                        let galley = painter.layout_job(job);
                        if galley.size().y <= text_rect.height() || font_size <= 6.0 { break galley; }
                        font_size = (font_size * 0.8).max(6.0);
                    };
                    let x = match self.align.as_str() {
                        "Left" => text_rect.left(),
                        "Right" => text_rect.right() - galley.size().x,
                        _ => text_rect.center().x - galley.size().x / 2.0,
                    };
                    let pos = egui::pos2(x, text_rect.center().y - galley.size().y / 2.0);
                    painter.galley(pos, galley.clone(), Color32::BLACK);
                    if self.bold { painter.galley(pos + Vec2::new(0.7, 0.0), galley, Color32::BLACK); }
                }
            } else if let Some(image) = &self.preview_image {
                ui.painter().image(image.id(), rect, egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
            } else {
            ui.painter().rect_filled(rect, 3.0, Color32::WHITE);
            ui.painter().rect_stroke(
                rect, 3.0, egui::Stroke::new(1.0, Color32::GRAY), egui::StrokeKind::Inside
            );
            let preview = if self.text.trim().is_empty() { "Your label" } else { &self.text };
            ui.painter().with_clip_rect(rect.shrink(4.0)).text(
                rect.center(), egui::Align2::CENTER_CENTER, preview,
                egui::FontId::proportional((rect.height() * 0.32).clamp(12.0, 24.0)), Color32::BLACK,
            );
            }
            if self.preview_key.as_ref() == Some(&self.key()) {
                if let (Some((label_width, label_height)), Some((origin_x, origin_y)), Some((print_width, print_height)), Some(snapshot)) = (self.preview_dimensions, self.printable_origin, self.printable_dimensions, self.all_layouts.as_ref())
                    && label_width > 0.0 && label_height > 0.0 && origin_x + print_width <= label_width + 0.15 && origin_y + print_height <= label_height + 0.15 {
                        let bounds = egui::Rect::from_min_max(
                            egui::pos2(rect.left() + rect.width() * (origin_x / label_width) as f32, rect.top() + rect.height() * (origin_y / label_height) as f32),
                            egui::pos2(rect.left() + rect.width() * ((origin_x + print_width) / label_width) as f32, rect.top() + rect.height() * ((origin_y + print_height) / label_height) as f32));
                        self.guides.draw(&ui.painter().with_clip_rect(ui.clip_rect()), bounds, print_width, print_height);
                        if self.uses_sdk_geometry() && let Ok(mut objects) = canvas_layout::objects_from_snapshot(snapshot) {
                            if let Some(empty) = &self.empty_primary_text { objects.retain(|object| !object.name.eq_ignore_ascii_case(empty)); }
                            let surface = canvas_layout::Surface { rect: bounds, width_mm: print_width, height_mm: print_height };
                            let image = if self.design_mode { self.highres_design.as_ref().or(self.preview_image.as_ref()) } else { self.preview_image.as_ref() }.map(|texture| (rect, texture.id(), self.preview_paper));
                            let action = self.canvas.show(ui, &preview_response, canvas_layout::Scene {
                                surface, objects: &objects, selected: &self.layout.selected_names(),
                                locked: self.layout.is_locked(), guides: &self.guides, image,
                            });
                            if let Some((name, x, y)) = action.move_to {
                                match self.layout.try_drop(snapshot, &objects, &name, x, y) {
                                    Ok(Some(visual)) => {
                                        self.pending_move = Some(visual);
                                        self.features.select_by_name(&name);
                                        self.design_mode = false;
                                        self.file_status.clear();
                                    }
                                    Ok(None) => {}
                                    Err(error) => self.file_status = error,
                                }
                            } else if let Some(name) = action.select {
                                self.features.select_by_name(&name);
                                self.layout.select_only(&name);
                            }
                        } else { self.canvas.cancel(); }
                    }
            } else { self.canvas.cancel(); }
            if self.preview_key.as_ref() != Some(&self.key())
                && let (Some(visual), Some((label_width, label_height)), Some((origin_x, origin_y)), Some((print_width, print_height)), Some(snapshot), Some(texture)) = (&self.pending_move, self.preview_dimensions, self.printable_origin, self.printable_dimensions, self.all_layouts.as_ref(), self.preview_image.as_ref())
                    && label_width > 0.0 && label_height > 0.0 {
                        let bounds = egui::Rect::from_min_max(
                            egui::pos2(rect.left() + rect.width() * (origin_x / label_width) as f32, rect.top() + rect.height() * (origin_y / label_height) as f32),
                            egui::pos2(rect.left() + rect.width() * ((origin_x + print_width) / label_width) as f32, rect.top() + rect.height() * ((origin_y + print_height) / label_height) as f32));
                        if let Ok(mut objects) = canvas_layout::objects_from_snapshot(snapshot) {
                            if let Some(empty) = &self.empty_primary_text { objects.retain(|object| !object.name.eq_ignore_ascii_case(empty)); }
                            canvas_layout::paint_move(ui, canvas_layout::Surface { rect: bounds, width_mm: print_width, height_mm: print_height }, rect, texture.id(), self.preview_paper, visual, &objects);
                        }
                    }
            });
            });
            ui.horizontal_wrapped(|ui| {
                if let Some((length, width)) = self.preview_dimensions {
                    let dimensions = if self.metric_units { format!("{length:.1} × {width:.1} mm") }
                        else { format!("{:.2} × {:.2} in", length / 25.4, width / 25.4) };
                    ui.strong(dimensions).on_hover_text("SDK canvas size. The final cut length may differ.");
                }
                if self.preview_status != "Preview generated by DYMO SDK." {
                    ui.label(&self.preview_status);
                } else {
                    ui.small(if self.design_mode && self.highres_design.is_some() { "High-resolution design" }
                        else { "Printer resolution" }).on_hover_text(&self.preview_status);
                }
            });
            if self.design_mode && self.highres_design.is_none() && !self.uses_sdk_geometry() {
                ui.small("Approximate design. Check the DYMO print preview for exact placement.");
            }
            if !self.object_layouts.is_empty() {
                ui.collapsing("Object measurements", |ui| {
            for layout in &self.object_layouts {
                let name = layout["Name"].as_str().unwrap_or("Object");
                let kind = layout["Kind"].as_str().unwrap_or("object");
                if let (Some(x), Some(y), Some(width), Some(height)) = (layout["Xmm"].as_f64(), layout["Ymm"].as_f64(), layout["WidthMm"].as_f64(), layout["HeightMm"].as_f64()) {
                    let scale = if self.metric_units { 1.0 } else { 25.4 };
                    let unit = if self.metric_units { "mm" } else { "in" };
                    ui.label(RichText::new(format!("{kind} {name}: position {:.2}, {:.2}; size {:.2} × {:.2} {unit}", x / scale, y / scale, width / scale, height / scale)).small());
                }
            }
                });
            }
            });
            ui.add_space(3.0);
            let has_content = self.has_print_content();
            let can_print = self.can_print();
            let button_colour = if can_print { Color32::from_rgb(35, 130, 78) } else { ui.visuals().widgets.inactive.bg_fill };
            let icon_colour = if can_print { Color32::WHITE } else { ui.visuals().text_color() };
            let print_button = ui.horizontal_wrapped(|ui| {
                ui.set_row_height(38.0);
                ui.label("Copies");
                ui.add(egui::DragValue::new(&mut self.copies).range(1..=100));
                ui.add_space(4.0);
                let button = ui.add_enabled(can_print, egui::Button::new(RichText::new("        Print label").strong().color(icon_colour))
                    .fill(button_colour).min_size(Vec2::new(138.0, 38.0)));
                let hint_width = ui.available_size_before_wrap().x.max(80.0);
                ui.allocate_ui_with_layout(Vec2::new(hint_width, 38.0), egui::Layout::left_to_right(egui::Align::Center), |ui| {
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                if let Some(issue) = self.preview_print_issue.as_ref().filter(|_| self.preview_key.as_ref() == Some(&self.key())) { ui.label(issue); }
                else if !has_content && self.preview_image.is_some() && self.preview_key.as_ref() == Some(&self.key()) { ui.label("The preview contains no printable ink."); }
                else if !has_content { ui.label("Add text or an image before printing."); }
                else if let Some(block) = self.device_print_block() { ui.label(block.message()); }
                else if self.connected != Some(true) { ui.label("Connect the 420P."); }
                else if (!self.features.is_empty() || self.layout.is_manual()) && self.design_mode { ui.label("Select DYMO print preview to check the objects before printing."); }
                else if !can_print { ui.label("Generate a current preview before printing."); }
                });
                button
            }).inner;
            #[cfg(test)]
            ui.ctx().data_mut(|data| data.insert_temp(egui::Id::new("test-print-rect"), print_button.rect));
            let icon_origin = print_button.rect.left_center() + Vec2::new(12.0, -10.0);
            let stroke = egui::Stroke::new(1.5, icon_colour);
            let printer_body = egui::Rect::from_min_size(icon_origin + Vec2::new(0.0, 6.0), Vec2::new(20.0, 11.0));
            let top_sheet = egui::Rect::from_min_size(icon_origin + Vec2::new(4.0, 0.0), Vec2::new(12.0, 8.0));
            let bottom_sheet = egui::Rect::from_min_size(icon_origin + Vec2::new(4.0, 12.0), Vec2::new(12.0, 8.0));
            ui.painter().rect_stroke(top_sheet, 0.0, stroke, egui::StrokeKind::Inside);
            ui.painter().rect_stroke(printer_body, 2.0, stroke, egui::StrokeKind::Inside);
            ui.painter().rect_filled(bottom_sheet, 0.0, button_colour);
            ui.painter().rect_stroke(bottom_sheet, 0.0, stroke, egui::StrokeKind::Inside);
            ui.painter().line_segment([icon_origin + Vec2::new(7.0, 15.0), icon_origin + Vec2::new(13.0, 15.0)], stroke);
            if print_button.clicked() {
                self.queue_print();
            }
            if !self.print_status.is_empty() { ui.label(RichText::new(&self.print_status).strong()); }
            if let Some(cancel) = &self.print_cancel
                && ui.button("Cancel remaining labels").clicked() { cancel.store(true, std::sync::atomic::Ordering::Release); }
            });
            });
            ui.add_space(12.0);
            ui.separator();
            ui.collapsing("Updates", |ui| {
                self.app_updates_ui(ui);
            });
            });
            });
            if self.show_about {
                egui::Window::new(format!("About {}", branding::APP_NAME)).open(&mut self.show_about).show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        studio_icon::show(ui, 50.0);
                        ui.vertical(|ui| {
                            ui.strong(branding::APP_NAME);
                            ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                        });
                    });
                    ui.small("Copyright (c) 2026 dymo-420p-rust contributors.");
                    ui.label("Uses the bundled DYMO Connect SDK and the Windows printer driver.");
                });
            }
            if self.show_preferences {
                let mut settings_open = self.show_preferences;
                if let Some(worker) = &self.association_worker {
                    match worker.try_recv() {
                        Ok(result) => { self.settings_message = result.unwrap_or_else(|error| error); self.association_worker = None; }
                        Err(std::sync::mpsc::TryRecvError::Disconnected) => { self.settings_message = "File registration stopped unexpectedly.".into(); self.association_worker = None; }
                        Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
                    }
                }
                if self.model_picture.is_none()
                    && let Ok(image) = image::load_from_memory(include_bytes!("../assets/printer-420p-v6.png")) {
                        let image = image.to_rgba8();
                        let pixels = egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw());
                        self.model_picture = Some(ui.ctx().load_texture("settings-420p", pixels, egui::TextureOptions::LINEAR));
                    }
                egui::Window::new("Settings").open(&mut settings_open).default_width(540.0).min_width(500.0).max_height(620.0).vscroll(true).resizable(false).show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        if let Some(picture) = &self.model_picture {
                            let size = picture.size_vec2();
                            let scale = (200.0 / size.x).min(220.0 / size.y);
                            ui.add(egui::Image::new((picture.id(), size * scale))).on_hover_text("DYMO LabelManager 420P");
                        }
                        ui.vertical(|ui| {
                            ui.strong("DYMO LabelManager 420P");
                            ui.label("USB label maker · manual cutter");
                            ui.label("D1 tape: 6, 9, 12 or 19 mm");
                            ui.label(&self.service_status);
                            self.device_status_ui(ui, true);
                        });
                    });
                    ui.separator();
                    ui.strong("Appearance");
                    let previous = self.appearance;
                    ui.horizontal_wrapped(|ui| {
                        for option in appearance::Appearance::OPTIONS {
                            ui.selectable_value(&mut self.appearance, option, option.name());
                        }
                    });
                    if previous != self.appearance {
                        self.appearance.apply(ui.ctx());
                        self.settings_message = match appearance::save(self.appearance) {
                            Ok(()) => String::new(),
                            Err(error) => format!("Theme applied for this session. Could not save: {error}"),
                        };
                    }
                    if ui.add_enabled(self.association_worker.is_none(), egui::Button::new("Register .420p files with Windows")).clicked() {
                        self.settings_message = "Registering .420p files…".into();
                        let (send, receive) = std::sync::mpsc::channel();
                        self.association_worker = Some(receive);
                        std::thread::spawn(move || { let _ = send.send(file_association::register()); });
                        ui.ctx().request_repaint();
                    }
                    if !self.settings_message.is_empty() { ui.label(&self.settings_message); }
                    ui.separator();
                    ui.strong("Print settings");
                    ui.horizontal(|ui| { ui.label("Copies"); ui.add(egui::DragValue::new(&mut self.copies).range(1..=100)); });
                    ui.add_enabled(false, egui::Button::new("Mirror, collate, auto-cut and print quality")).on_disabled_hover_text("These settings have not been verified for the 420P.");
                    ui.separator();
                    ui.checkbox(&mut self.show_rulers, "Show rulers");
                    ui.horizontal(|ui| { ui.label("Units"); ui.selectable_value(&mut self.metric_units, true, "Metric"); ui.selectable_value(&mut self.metric_units, false, "Inches"); });
                    ui.separator();
                    if self.app_update_scroll_requested { ui.scroll_to_cursor(Some(egui::Align::Min)); self.app_update_scroll_requested = false; }
                    self.app_updates_ui(ui);
                });
                self.show_preferences = settings_open;
            }
            if self.show_tips {
                egui::Window::new("Quick tips").open(&mut self.show_tips).show(ui.ctx(), |ui| {
                    ui.label("Select the width of the cassette fitted to the 420P.");
                    ui.label("Use DYMO print preview to check the label and any additional objects.");
                    ui.label("For images, adjust the black-and-white threshold before previewing.");
                    ui.label("Use the 1×–4× buttons and mouse wheel to inspect an enlarged preview.");
                });
            }
            if let Some(request) = self.label_converter.show(ui.ctx(), self.conversion_receiver.is_some()) { self.start_label_conversion(request); }
            if let Some(action) = self.data_tools.show(ui.ctx()) {
                match action {
                    data_tools::DataAction::AppendText(value) => {
                        let separator = if self.text.is_empty() { "" } else { "\n" };
                        if self.text.chars().count() + separator.chars().count() + value.chars().count() > 500 {
                            self.file_status = "The combined label would exceed 500 characters; nothing was added.".into();
                        } else {
                            self.text.push_str(separator); self.text.push_str(&value); self.file_status = "Text added to the label.".into();
                        }
                    }
                    data_tools::DataAction::PrepareBatch(rows) => {
                        if rows.len() > 100 { self.file_status = "Choose at most 100 rows per batch.".into(); }
                        else if rows.iter().any(|row| self.text.chars().count() + usize::from(!self.text.is_empty()) + row.chars().count() > 500) {
                            self.file_status = "A row would make the label longer than 500 characters; the batch was not changed.".into();
                        } else {
                            self.prepared_batch = rows; self.show_batch = true; self.batch_selected = 0;
                            self.batch_preview_key = None; self.batch_preview_texture = None; self.batch_preview_receiver = None;
                            self.batch_status = "Preview a row, then print when ready.".into();
                            self.file_status = "Batch prepared; nothing has been printed.".into();
                        }
                    }
                }
            }
            if self.show_batch {
                let mut open = self.show_batch;
                let mut preview = false;
                let mut print = false;
                egui::Window::new("Prepared batch").open(&mut open).default_width(520.0).show(ui.ctx(), |ui| {
                    ui.label(format!("{} rows · one label per row", self.prepared_batch.len()));
                    ui.label("The current label text is added before each row. Counters advance once per row.");
                    if !self.prepared_batch.is_empty() {
                        let mut row = self.batch_selected + 1;
                        ui.horizontal(|ui| { ui.label("Review row"); ui.add(egui::DragValue::new(&mut row).range(1..=self.prepared_batch.len())); });
                        self.batch_selected = row - 1;
                        let preview_is_current = self.batch_preview_key.as_ref() == Some(&self.batch_key());
                        egui::ScrollArea::vertical().max_height(90.0).show(ui, |ui| { ui.label(&self.prepared_batch[self.batch_selected]); });
                        preview = ui.add_enabled(self.batch_preview_receiver.is_none(), egui::Button::new("Preview selected row")).clicked();
                        if preview_is_current
                            && let Some(image) = &self.batch_preview_texture {
                                egui::ScrollArea::horizontal().show(ui, |ui| { ui.add(egui::Image::new(image).fit_to_exact_size(image.size_vec2() * 2.0)); });
                            }
                        let ready = self.connected == Some(true) && self.device_print_block().is_none() && self.print_receiver.is_none() && !self.canvas.is_dragging() && self.preview_key.as_ref() == Some(&self.key()) && preview_is_current;
                        print = ui.add_enabled(ready, egui::Button::new("Print batch")).on_disabled_hover_text("Connect the 420P and preview the selected row first.").clicked();
                    }
                    ui.label(&self.batch_status);
                    if self.print_receiver.is_some() { ui.label(&self.print_status); }
                    if let Some(cancel) = &self.print_cancel
                        && ui.button("Cancel remaining labels").clicked() { cancel.store(true, std::sync::atomic::Ordering::Release); }
                });
                self.show_batch = open;
                if preview { self.preview_batch_row(); }
                if print { self.queue_prepared_batch(); }
            }
            if self.show_layout {
                let mut open = self.show_layout;
                let snapshot = if self.preview_key.as_ref() == Some(&self.key()) { self.all_layouts.as_ref() } else { None };
                egui::Window::new("Object layout").open(&mut open).default_width(400.0).show(ui.ctx(), |ui| {
                    self.layout.ui(ui, snapshot);
                    if self.layout.is_manual() && let Some(items) = snapshot.and_then(|value| value.as_array()) {
                        ui.separator();
                        ui.label("DYMO resolved positions after preview (mm):");
                        for item in items {
                            if let (Some(name), Some(x), Some(y), Some(width), Some(height)) = (item["Name"].as_str(), item["Xmm"].as_f64(), item["Ymm"].as_f64(), item["WidthMm"].as_f64(), item["HeightMm"].as_f64()) {
                                ui.label(format!("{name}: x {x:.1}, y {y:.1}, {width:.1} × {height:.1}"));
                            }
                        }
                    }
                });
                self.show_layout = open;
                if self.layout.is_manual() { self.design_mode = false; }
            }
            if self.show_guides {
                let mut open = self.show_guides;
                let dimensions = if self.preview_key.as_ref() == Some(&self.key()) { self.printable_dimensions } else { None };
                egui::Window::new("Guides").open(&mut open).default_width(400.0).show(ui.ctx(), |ui| { self.guides.ui(ui, dimensions); });
                self.show_guides = open;
            }
            if self.export_receiver.is_some() {
                // A menu or dialog can start a write after this frame's worker poll.
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
            if self.pending_document_action.is_some() && self.export_receiver.is_none() {
                let mut discard = false;
                let mut cancel = false;
                let mut save = false;
                egui::Window::new("Unsaved changes").collapsible(false).resizable(false).show(ui.ctx(), |ui| {
                    if matches!(self.pending_document_action, Some(PendingDocumentAction::Exit | PendingDocumentAction::InstallUpdate)) && self.data_tools.has_unsaved_contacts() {
                        ui.label("There are unsaved contact changes, and the label may also have unsaved changes. Discard them and continue?");
                    } else { ui.label("This label has unsaved changes. Discard them and continue?"); }
                    ui.horizontal(|ui| {
                        if matches!(self.pending_document_action, Some(PendingDocumentAction::InstallUpdate)) && !self.data_tools.has_unsaved_contacts() {
                            save = ui.button("Save label and continue").clicked();
                        }
                        discard = ui.button("Discard and continue").clicked();
                        cancel = ui.button("Cancel").clicked();
                    });
                });
                if save {
                    self.file_status.clear();
                    let result = self.save_from_ui(false, true);
                    match result {
                        Some(Ok(SaveState::Complete)) => { if !self.file_status.starts_with("Saved, but ") && let Some(action) = self.pending_document_action.take() { self.perform_document_action(action, ui.ctx()); } }
                        Some(Err(error)) => self.file_status = error,
                        Some(Ok(SaveState::Pending)) | None => {}
                    }
                }
                else if discard { if let Some(action) = self.pending_document_action.take() { self.perform_document_action(action, ui.ctx()); } }
                else if cancel { self.pending_document_action = None; }
            }
            if self.app_update_restarting { ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)); return; }
            let names = self.features.names();
            if self.known_features.iter().any(|name| !names.contains(name)) && self.file_status.starts_with("Added ") {
                self.file_status.clear();
            }
            if self.layout.is_manual() {
                let removed: Vec<_> = self.known_features.iter()
                    .filter(|name| !names.contains(name) && self.layout.contains(name)).cloned().collect();
                if !removed.is_empty() && let Err(error) = self.layout.remove_intentionally(&removed) {
                    self.file_status = error;
                }
                self.removed_objects.retain(|name| self.layout.contains(name));
                for name in removed {
                    if self.layout.contains(&name) && !self.removed_objects.contains(&name) {
                        self.removed_objects.push(name);
                    }
                }
                if self.known_image && self.image_path.is_empty() && self.layout.contains("ImageObject0")
                    && !self.removed_objects.iter().any(|name| name == "ImageObject0") {
                    self.removed_objects.push("ImageObject0".into());
                }
            } else { self.removed_objects.clear(); }
            self.known_features = names; self.known_image = !self.image_path.is_empty();
            let current = self.key();
            if current != self.observed_key {
                self.observed_key = current.clone();
                self.preview_key = None;
                let threshold_only = self.keep_preview_during_threshold_change();
                if self.pending_move.is_none() && !threshold_only {
                    self.preview_image = None; self.highres_design = None; self.preview_dimensions = None;
                    self.printable_dimensions = None; self.printable_origin = None; self.all_layouts = None; self.empty_primary_text = None;
                }
                self.preview_snapshot = None;
                self.preview_objects = None;
                self.canvas.cancel();
                self.object_layouts.clear();
                self.preview_status = if self.template_path.trim().is_empty() { "Choose a matching DYMO template.".into() } else if threshold_only { "Updating image threshold… Previous preview shown.".into() } else { "Preview updating…".into() };
                self.preview_due = Some(std::time::Instant::now() + std::time::Duration::from_millis(if threshold_only { 150 } else { 700 }));
            }
            if let Some(due) = self.preview_due {
                if std::time::Instant::now() >= due && self.preview_receiver.is_none() {
                    if !self.template_path.trim().is_empty() { self.start_preview(ui.ctx()); }
                    else { self.preview_due = None; }
                } else {
                    ui.ctx().request_repaint_after(due.saturating_duration_since(std::time::Instant::now()).max(std::time::Duration::from_millis(100)));
                }
            }
            self.app_update_notice_ui(ui.ctx());
    }
}

impl eframe::App for LabelApp {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // logic also runs when the editor is hidden or minimised.
        if self.tray.is_some() { self.poll_printer(ctx); }
        if let Some(command) = self.tray.as_ref().and_then(tray_menu::Tray::next) {
            self.tray_action(command, ctx);
        }
        // eframe runs this hook even when a minimised window does not draw.
        if self.allow_close || !ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        if !self.app_update_restarting && self.native_import_receiver.is_none() {
            if self.app_update_download.is_some() || self.export_receiver.is_some()
                || self.conversion_receiver.is_some() || self.print_receiver.is_some() {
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
                Ok(()) => self.app_update_status = format!("Updated to version {}. The previous version is kept locally for recovery.", env!("CARGO_PKG_VERSION")),
                Err(error) => { self.app_update_status = error; self.allow_close = true; self.app_update_restarting = true; ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close); }
            }
        }
    }
}

fn formatting_controls(ui: &mut egui::Ui, bold: &mut bool, italic: &mut bool, underline: &mut bool, font: &mut String, fonts: &[String], align: &mut String) -> (egui::Rect, egui::Rect) {
    ui.scope(|ui| {
        let control_height = ui.text_style_height(&egui::TextStyle::Button).max(ui.spacing().icon_width) + 2.0 * ui.spacing().button_padding.y;
        ui.spacing_mut().interact_size.y = ui.spacing().interact_size.y.max(control_height);
        ui.horizontal_wrapped(|ui| {
            let compact = ui.available_width() < 430.0;
            if compact { ui.spacing_mut().item_spacing.x = 4.0; }
            ui.toggle_value(bold, RichText::new(if compact { "B" } else { "Bold" }).strong()).on_hover_text("Bold");
            ui.toggle_value(italic, RichText::new(if compact { "I" } else { "Italic" }).italics()).on_hover_text("Italic");
            ui.toggle_value(underline, RichText::new(if compact { "U" } else { "Underline" }).underline()).on_hover_text("Underline");
            ui.visuals_mut().widgets.hovered.expansion = 0.0;
            ui.visuals_mut().widgets.active.expansion = 0.0;
            let font_box = egui::ComboBox::from_id_salt("font").truncate().selected_text(font.as_str()).height(240.0).show_ui(ui, |ui| { for item in fonts { ui.selectable_value(font, item.clone(), item); } });
            let alignment_text = if align == "Center" { "Centre" } else { align.as_str() };
            let alignment_box = egui::ComboBox::from_id_salt("alignment").truncate().selected_text(alignment_text).show_ui(ui, |ui| { for (value, label) in [("Left", "Left"), ("Center", "Centre"), ("Right", "Right")] { ui.selectable_value(align, value.to_owned(), label); } });
            (font_box.response.rect, alignment_box.response.rect)
        }).inner
    }).inner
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
    let steps: &[f64] = if metric { &[1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0] } else { &[0.0625, 0.125, 0.25, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 50.0] };
    let step = steps.iter().copied().find(|step| pixels_per_unit * *step as f32 >= 35.0).unwrap_or(*steps.last().unwrap());
    painter.line_segment([egui::pos2(label.left(), label.top() - 3.0), egui::pos2(label.right(), label.top() - 3.0)], stroke);
    for index in 0..=(length / step).floor() as usize {
        let value = index as f64 * step;
        let x = label.left() + (value as f32 / length as f32) * label.width();
        painter.line_segment([egui::pos2(x, label.top() - 3.0), egui::pos2(x, label.top() - 9.0)], stroke);
        let text = if metric { format!("{value:.0}") } else { format_ruler_inches(value) };
        painter.text(egui::pos2(x, label.top() - 10.0), egui::Align2::CENTER_BOTTOM, text, font.clone(), colour);
    }
    painter.line_segment([egui::pos2(label.left() - 3.0, label.top()), egui::pos2(label.left() - 3.0, label.bottom())], stroke);
    let vertical_step = if metric { 5.0 } else { 0.125 };
    for index in 0..=(width / vertical_step).floor() as usize {
        let value = index as f64 * vertical_step;
        let y = label.top() + (value as f32 / width as f32) * label.height();
        painter.line_segment([egui::pos2(label.left() - 3.0, y), egui::pos2(label.left() - 9.0, y)], stroke);
        let text = if metric { format!("{value:.0}") } else { format_ruler_inches(value) };
        painter.text(egui::pos2(label.left() - 11.0, y), egui::Align2::RIGHT_CENTER, text, font.clone(), colour);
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

fn startup_label_path(args: impl IntoIterator<Item=std::ffi::OsString>) -> Option<std::path::PathBuf> {
    let path = std::path::PathBuf::from(args.into_iter().next()?);
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| ["420p", "dymo", "label"].iter().any(|known| e.eq_ignore_ascii_case(known))).then_some(path)
}

fn open_label_dialog() -> rfd::FileDialog { rfd::FileDialog::new().add_filter("Label files", &["420p", "dymo", "label"]).add_filter("420P projects", &["420p"]).add_filter("DYMO labels", &["dymo", "label"]) }

fn write_native_label(path: &std::path::Path, bytes: &[u8], previous: Option<&[u8]>) -> Result<(), String> {
    write_native_label_with_warning(path, bytes, previous).map(|_| ())
}

fn write_native_label_with_warning(path: &std::path::Path, bytes: &[u8], previous: Option<&[u8]>) -> Result<Option<String>, String> {
    project_io::write_checked_with_warning(path, bytes, previous, |staged| {
        let native = native_labels::read(staged)?;
        sdk::native_preview(native).map_err(|error| format!("Studio could not preview the saved DYMO label: {error}"))?;
        Ok(())
    })
}

fn convert_label_file(source: &std::path::Path, target: &std::path::Path, direction: label_conversion::Direction) -> Result<(), String> {
    let mut document = LabelApp::default();
    match direction {
        label_conversion::Direction::ToProject => {
            let native = native_labels::read(source)?;
            document.apply_native_label(source, native);
            let expected = document.project_bytes()?;
            project_io::write_checked(target, &expected, None, |staged| {
                let mut reopened = LabelApp::default();
                reopened.load_project(staged)?;
                if reopened.project_bytes()? != expected { return Err("The converted project did not retain its contents; original kept.".into()); }
                let embedded = reopened.native_template.ok_or("The converted project lost its embedded label.")?;
                sdk::native_preview(embedded).map_err(|error| format!("Studio could not preview the converted project: {error}"))?;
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
    if a == b { return true; }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(left), Ok(right)) => left == right || left.as_os_str().eq_ignore_ascii_case(right.as_os_str()),
        _ => false,
    }
}

fn has_extension(path: &std::path::Path, extension: &str) -> bool { path.extension().and_then(|s| s.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(extension)) }

fn save_label_dialog(current: Option<&std::path::Path>) -> rfd::FileDialog {
    let dialog = rfd::FileDialog::new().set_title("Save label as");
    let dialog = if current.is_some_and(|p| has_extension(p, "dymo")) {
        dialog.add_filter("DYMO label (*.dymo)", &["dymo"]).add_filter("420P project (*.420p)", &["420p"])
    } else { dialog.add_filter("420P project (*.420p)", &["420p"]).add_filter("DYMO label (*.dymo)", &["dymo"]) };
    let name = current.and_then(|p| p.file_name()).and_then(|n| n.to_str()).unwrap_or("label");
    let dialog = dialog.set_file_name(name);
    if let Some(parent) = current.and_then(|p| p.parent()).filter(|p| !p.as_os_str().is_empty()) { dialog.set_directory(parent) } else { dialog }
}

fn native_display_name(path: &std::path::Path) -> String {
    path.file_name().filter(|name| !name.is_empty()).map(|name| name.to_string_lossy().into_owned()).unwrap_or_else(|| "Embedded label.dymo".into())
}

fn built_in_template(width: u8) -> Option<String> {
    let path = std::env::current_exe().ok()?.parent()?.join("sdk").join("templates").join(format!("{width}mm.dymo"));
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

fn create_tray(ctx: &egui::Context) -> Result<tray_menu::Tray, String> {
    tray_menu::Tray::new(ctx)
}

fn main() -> eframe::Result {
    let (acknowledge, update_message, instance) = match updater::startup() {
        Ok(updater::Startup::Run { acknowledge, message, instance }) => (acknowledge, message, instance),
        Ok(updater::Startup::Exit) => return Ok(()),
        Err(error) => { updater::show_error(&error); return Ok(()); }
    };
    let icon = eframe::icon_data::from_png_bytes(studio_icon::PNG)
        .expect("bundled Studio icon must be a valid PNG");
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
            if let Some(message) = update_message { app.app_update_startup_message = Some(message.clone()); app.app_update_status = message; }
            let update_preferences_loaded = match app_updates::load_repository() {
                Ok(repository) => { app.app_update_repository = repository; true }
                Err(error) => { app.app_update_status = error; false }
            };
            if app_updates::normalise_repository(&app.app_update_repository).ok().is_some_and(|repo| repo.eq_ignore_ascii_case(app_updates::DEFAULT_REPOSITORY)) {
                match update_package::install_directory().and_then(|path| update_package::resume(&path)) {
                    Ok(Some(prepared)) => { app.app_update_status = format!("Version {} is already downloaded and verified. Restart when ready.", prepared.version); app.app_update_prepared = Some(prepared); }
                    Ok(None) => {}
                    Err(_) => app.app_update_status = "A previous download could not be verified. Check for updates and download it again.".into(),
                }
            }
            match create_tray(&cc.egui_ctx) { Ok(tray) => app.tray = Some(tray), Err(e) => app.tray_error = Some(e) };
            let (send, receive) = std::sync::mpsc::channel();
            app.fonts_receiver = Some(receive);
            std::thread::spawn(move || { let _ = send.send(sdk::installed_fonts()); });
            if update_preferences_loaded { app.start_startup_update_check(); }
            if let Some(path) = startup_label_path(std::env::args_os().skip(1)) { app.request_document_action(PendingDocumentAction::Open(path), &cc.egui_ctx); }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod project_tests {
    use super::*;
    #[test]
    fn tray_commands_respect_unsaved_work_and_pending_actions() {
        use tray_menu::Command;
        let mut app = LabelApp { text: "Work in progress".into(), ..Default::default() };
        let ctx = egui::Context::default();
        app.tray_action(Command::New, &ctx);
        assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::New)));
        app.tray_action(Command::Convert, &ctx);
        assert!(!app.label_converter.open);
        app.pending_document_action = None;
        app.tray_action(Command::Recent("nonexistent-test-label.420p".into()), &ctx);
        assert!(app.file_status.contains("no longer available"));
        app.tray_action(Command::Convert, &ctx);
        assert!(app.label_converter.open);
        app.tray_action(Command::Settings, &ctx);
        assert!(app.show_preferences);
        app.tray_action(Command::About, &ctx);
        assert!(app.show_about);
        assert_eq!(app.text, "Work in progress");
    }

    #[test]
    fn printer_status_updates_do_not_change_the_label_or_retain_stale_details() {
        let mut app = LabelApp { text: "Keep this label".into(), ..Default::default() };
        let document = app.document_key();
        let connected = sdk::DeviceStatus { connected: true, available: true, battery_percent: Some(75), charging: Some(true), tape_width_mm: Some(9), issues: vec![], print_block: None, message: None };
        app.apply_device_status(Ok(connected.clone()));
        assert_eq!(app.service_status, "Connected");
        assert!(app.device_status_time.is_some());
        for status in [sdk::DeviceStatus::unavailable(), sdk::DeviceStatus::disconnected()] {
            app.apply_device_status(Ok(status.clone()));
            assert_eq!(app.connected, Some(status.connected));
            assert_eq!(app.device_status.as_ref().unwrap().battery_percent, None);
            assert!(app.device_status_time.is_none());
            assert_eq!(app.document_key(), document);
        }
        app.apply_device_status(Ok(connected));
        app.apply_device_status(Err("Synthetic status failure".into()));
        assert_eq!(app.connected, None);
        assert!(app.device_status.is_none() && app.device_status_time.is_none());
        assert_eq!(app.document_key(), document);
    }

    #[test]
    fn printer_details_render_in_compact_and_settings_views() {
        let mut app = LabelApp::default();
        for status in [
            sdk::DeviceStatus { connected: true, available: true, battery_percent: Some(75), charging: Some(true), tape_width_mm: Some(12), issues: vec!["Synthetic printer error".into()], print_block: None, message: None },
            sdk::DeviceStatus::unavailable(), sdk::DeviceStatus::disconnected(),
        ] {
            app.apply_device_status(Ok(status));
            egui::__run_test_ui(|ui| {
                ui.set_width(360.0);
                app.device_status_ui(ui, false);
                app.device_status_ui(ui, true);
            });
        }
    }

    #[test]
    fn app_update_results_follow_the_current_repository_without_changing_the_label() {
        for current_repository in ["example/label-app", "example/other-app"] {
            let mut app = LabelApp { app_update_repository: current_repository.into(), text: "Keep this label".into(), ..Default::default() };
            app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(60);
            let (send, receive) = std::sync::mpsc::channel();
            app.app_update_receiver = Some(receive);
            send.send(("example/label-app".into(), Ok(app_updates::Release { version: "1.0.0".into(), notes: "Synthetic notes".into(), url: "https://github.com/example/label-app/releases/tag/v1.0.0".into(), newer: true, package: None }))).unwrap();
            egui::__run_test_ui(|ui| { ui.set_width(1000.0); app.draw(ui); });
            assert_eq!(app.text, "Keep this label");
            assert_eq!(app.app_update_release.is_some(), current_repository == "example/label-app");
            assert!(app.app_update_receiver.is_none());
        }
    }
    fn finish_update_check(app: &mut LabelApp) {
        app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(600);
        for _ in 0..100 {
            egui::__run_test_ui(|ui| { ui.set_width(1000.0); app.draw(ui); });
            if app.app_update_receiver.is_none() { return; }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        panic!("synthetic update worker did not finish");
    }
    fn synthetic_update(version: &str, newer: bool) -> app_updates::Release {
        app_updates::Release { version: version.into(), notes: "Synthetic release notes".into(), url: format!("https://github.com/example/label-app/releases/tag/v{version}"), newer, package: None }
    }
    #[test]
    fn startup_checks_once_and_notifies_without_changing_work_or_a_verified_download() {
        let mut app = LabelApp { app_update_repository: "example/label-app".into(), text: "Keep this label".into(), ..Default::default() };
        app.app_update_prepared = Some(update_package::Prepared { version: "9.0.0".into(), install: std::path::PathBuf::from("synthetic"), files: Vec::new() });
        let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)); let count = calls.clone();
        app.start_startup_update_check_with(move |repository| {
            assert_eq!(repository, "example/label-app"); count.fetch_add(1, std::sync::atomic::Ordering::Relaxed); Ok(synthetic_update("9.0.0", true))
        });
        assert!(app.app_update_receiver.is_some()); finish_update_check(&mut app);
        assert_eq!(app.app_update_notice_version(), Some("9.0.0")); assert_eq!(app.text, "Keep this label");
        assert_eq!(app.app_update_prepared.as_ref().unwrap().version, "9.0.0"); assert!(app.app_update_download.is_none()); assert!(!app.app_update_restarting);
        let count = calls.clone(); app.start_startup_update_check_with(move |_| { count.fetch_add(1, std::sync::atomic::Ordering::Relaxed); Ok(synthetic_update("9.0.0", true)) });
        assert!(app.app_update_receiver.is_none()); assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 1);
    }
    #[test]
    fn disabled_or_invalid_startup_update_settings_never_start_a_worker() {
        for repository in ["", "  ", "invalid repository"] {
            let mut app = LabelApp { app_update_repository: repository.into(), ..Default::default() };
            let calls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0)); let count = calls.clone();
            app.start_startup_update_check_with(move |_| { count.fetch_add(1, std::sync::atomic::Ordering::Relaxed); Err("should not run".into()) });
            assert!(app.app_update_receiver.is_none()); assert!(app.app_update_startup_checked); assert!(app.app_update_notice_version().is_none()); assert_eq!(calls.load(std::sync::atomic::Ordering::Relaxed), 0);
        }
    }
    #[test]
    fn up_to_date_and_offline_startup_checks_do_not_raise_update_notices() {
        for offline in [false, true] {
            let mut app = LabelApp { app_update_repository: "example/label-app".into(), text: "Keep this label".into(), ..Default::default() };
            app.start_startup_update_check_with(move |_| if offline { Err("Synthetic offline result".into()) } else { Ok(synthetic_update("0.1.0", false)) });
            finish_update_check(&mut app); assert!(app.app_update_notice_version().is_none()); assert_eq!(app.text, "Keep this label"); assert!(!app.show_preferences);
            if offline { assert!(app.app_update_status.contains("offline")); }
        }
    }
    #[test]
    fn dismissing_an_update_is_per_version_and_does_not_disable_future_launch_notices() {
        let mut app = LabelApp { app_update_release: Some(synthetic_update("9.0.0", true)), ..Default::default() };
        assert_eq!(app.app_update_notice_version(), Some("9.0.0")); app.app_update_dismissed_version = Some("9.0.0".into()); assert!(app.app_update_notice_version().is_none());
        app.app_update_release = Some(synthetic_update("9.0.1", true)); assert_eq!(app.app_update_notice_version(), Some("9.0.1"));
        let reopened = LabelApp { app_update_release: Some(synthetic_update("9.0.0", true)), ..Default::default() }; assert_eq!(reopened.app_update_notice_version(), Some("9.0.0"));
    }
    #[test]
    fn background_update_results_preserve_the_startup_recovery_message() {
        let mut app = LabelApp { app_update_repository: "example/label-app".into(), app_update_startup_message: Some("Synthetic interrupted update was recovered.".into()), ..Default::default() };
        app.start_startup_update_check_with(|_| Ok(synthetic_update("9.0.0", true))); finish_update_check(&mut app);
        assert_eq!(app.app_update_startup_message.as_deref(), Some("Synthetic interrupted update was recovered.")); assert!(app.app_update_status.contains("9.0.0"));
    }
    #[test]
    fn viewing_a_notice_opens_update_details_without_downloading_or_closing() {
        let mut app = LabelApp { app_update_release: Some(synthetic_update("9.0.0", true)), ..Default::default() };
        app.view_app_update(); assert!(app.show_preferences); assert!(app.app_update_scroll_requested); assert!(app.app_update_notice_version().is_none());
        assert!(app.app_update_download.is_none()); assert!(!app.app_update_restarting); assert!(!app.allow_close);
    }
    #[test]
    fn native_label_open_failure_preserves_current_work() {
        let mut app = LabelApp { text: "Keep current work".into(), ..Default::default() }; app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(600);
        let (send, receive) = std::sync::mpsc::channel(); app.native_import_receiver = Some(receive); send.send(("synthetic.dymo".into(), Err("Synthetic unsupported document".into()))).unwrap();
        egui::__run_test_ui(|ui| { ui.set_width(1000.0); app.draw(ui); });
        assert_eq!(app.text, "Keep current work"); assert!(app.file_status.contains("unsupported")); assert!(app.native_template.is_none());
    }
    #[test]
    fn conversion_blocks_exit_until_the_worker_finishes() {
        let mut app = LabelApp::default(); let (_send, receive) = std::sync::mpsc::channel(); app.conversion_receiver = Some(receive);
        app.perform_document_action(PendingDocumentAction::Exit, &egui::Context::default()); assert!(!app.allow_close); assert!(app.file_status.contains("conversion"));
    }
    #[test]
    fn open_with_arguments_accept_native_and_project_paths_but_not_update_flags() {
        for value in ["label.dymo", "label.DYMO", "folder with spaces/label.420p", "label.label"] {
            assert!(startup_label_path([std::ffi::OsString::from(value)]).is_some());
        }
        for value in ["--apply-update", "--update-ready", "other.txt"] { assert!(startup_label_path([std::ffi::OsString::from(value)]).is_none()); }
    }
    #[test]
    fn saving_a_project_cannot_overwrite_a_native_dymo_original() {
        let path = std::env::temp_dir().join(format!("420p-preserve-native-{}.dymo", std::process::id())); std::fs::write(&path, b"synthetic original").unwrap();
        let mut app = LabelApp::default(); assert!(app.save_as_from_dialog(&path).is_err()); assert_eq!(std::fs::read(&path).unwrap(), b"synthetic original"); std::fs::remove_file(path).unwrap();
    }
    fn finish_test_label_save(app: &mut LabelApp) {
        let result = app.export_receiver.as_ref().expect("DYMO save must run in the background").recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        if let Err(error) = &result { panic!("DYMO save failed: {error}"); }
        app.finish_label_write(result, &egui::Context::default());
    }
    #[test]
    fn save_formats_reject_unsupported_extensions_and_native_json_overwrite() {
        let path = std::env::temp_dir().join(format!("420p-save-format-{}.label", std::process::id()));
        std::fs::write(&path, b"synthetic native file").unwrap();
        let mut app = LabelApp::default();
        assert!(app.save_label_as_from_dialog(&path, false).unwrap_err().contains(".420p"));
        app.project_path = Some(path.with_extension("DYMO"));
        assert!(app.save_current().unwrap_err().contains("DYMO save"));
        assert_eq!(std::fs::read(&path).unwrap(), b"synthetic native file");
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn dymo_save_completion_preserves_newer_edits_and_failed_save_state() {
        let mut app = LabelApp { text: "Saved text".into(), ..Default::default() };
        let key = app.document_key(); app.text = "Newer edit".into();
        let path = std::path::PathBuf::from("synthetic.DYMO");
        app.pending_document_action = Some(PendingDocumentAction::Exit);
        app.finish_label_write(Ok(LabelWrite { path: path.clone(), bytes: b"synthetic XML".to_vec(), saved_key: Some(key.clone()), continue_pending: true, warning: None }), &egui::Context::default());
        assert_eq!(app.project_path.as_ref(), Some(&path)); assert_eq!(app.saved_key, key);
        assert_ne!(app.document_key(), app.saved_key); assert!(app.file_status.contains("Newer edits")); assert!(!app.allow_close);
        assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::Exit)));
        app.finish_label_write(Err("Synthetic write failure".into()), &egui::Context::default());
        assert_eq!(app.project_path.as_ref(), Some(&path)); assert_eq!(app.saved_key, key); assert_eq!(app.text, "Newer edit"); assert!(!app.allow_close);
    }
    #[test]
    fn dymo_save_completion_continues_only_after_success_and_export_keeps_destination() {
        let mut app = LabelApp { text: "Save then close".into(), project_path: Some("project.420p".into()), ..Default::default() };
        let saved_key = app.saved_key.clone(); let ctx = egui::Context::default();
        app.finish_label_write(Ok(LabelWrite { path: "copy.dymo".into(), bytes: vec![], saved_key: None, continue_pending: false, warning: None }), &ctx);
        assert_eq!(app.project_path.as_deref(), Some(std::path::Path::new("project.420p"))); assert_eq!(app.saved_key, saved_key);
        app.pending_document_action = Some(PendingDocumentAction::Exit);
        app.finish_label_write(Ok(LabelWrite { path: "saved.dymo".into(), bytes: b"synthetic XML".to_vec(), saved_key: Some(app.document_key()), continue_pending: true, warning: None }), &ctx);
        assert_eq!(app.saved_key, app.document_key()); assert!(app.allow_close); assert!(app.pending_document_action.is_none());
    }
    #[test]
    fn active_dymo_save_blocks_document_switching_and_overlapping_saves() {
        let mut app = LabelApp { text: "Keep the saving document".into(), ..Default::default() };
        let (_send, receive) = std::sync::mpsc::channel(); app.export_receiver = Some(receive); let ctx = egui::Context::default();
        app.request_document_action(PendingDocumentAction::New, &ctx);
        app.perform_document_action(PendingDocumentAction::Open("another.420p".into()), &ctx);
        app.perform_document_action(PendingDocumentAction::Exit, &ctx);
        assert_eq!(app.text, "Keep the saving document"); assert!(!app.allow_close); assert!(app.pending_document_action.is_none());
        assert!(app.save_label_as_from_dialog(std::path::Path::new("another.420p"), false).is_err());
    }
    #[test]
    fn dymo_save_as_and_ctrl_s_use_sdk_xml_without_a_printer_or_existing_preview_when_fixtures_supplied() {
        let (Ok(bridge), Ok(dir)) = (std::env::var("DYMO_TEST_BRIDGE"), std::env::var("DYMO_TEST_TEMPLATE_DIR")) else { return; };
        let stamp = format!("{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos());
        let path = std::env::temp_dir().join(format!("420p-native-save-{stamp}.DYMO"));
        let template = std::path::PathBuf::from(dir).join("9mm.dymo"); let original = std::fs::read(&template).unwrap();
        let mut app = LabelApp { text: "First & saved".into(), template_path: template.to_string_lossy().into_owned(), bold: true, ..Default::default() };
        assert!(app.preview_snapshot.is_none()); assert!(app.connected.is_none());
        assert_eq!(app.save_label_as_from_dialog(&path, false).unwrap(), SaveState::Pending); finish_test_label_save(&mut app);
        let first = std::fs::read(&path).unwrap(); assert!(String::from_utf8_lossy(&first).contains("<DesktopLabel"));
        assert_eq!(native_labels::read_with_bridge(&path, bridge.clone().into()).unwrap().text, app.text);
        assert_eq!(app.saved_key, app.document_key()); assert_eq!(app.project_path.as_ref(), Some(&path));
        // Simulate another programme creating a file while the lossy-save
        // decision is open. The picker had confirmed an unused filename.
        let conflict = path.with_extension("conflict.dymo");
        let confirmed = destination_contents(&conflict).unwrap();
        std::fs::write(&conflict, b"keep external changes").unwrap();
        app.start_dymo_write(conflict.clone(), confirmed, true, false).unwrap();
        let rejected = app.export_receiver.take().unwrap().recv_timeout(std::time::Duration::from_secs(60)).unwrap();
        assert!(rejected.is_err());
        assert_eq!(std::fs::read(&conflict).unwrap(), b"keep external changes");
        std::fs::remove_file(conflict).unwrap();
        let alias = path.with_extension("dymo");
        assert!(app.start_dymo_write(alias, Some(first.clone()), false, false).unwrap_err().contains("Use Save"));
        assert!(app.export_receiver.is_none());
        app.text = "Changed using Ctrl+S · Café £5".into();
        assert_eq!(app.save_label_current(false).unwrap(), SaveState::Pending); finish_test_label_save(&mut app);
        let second = std::fs::read(&path).unwrap(); assert_ne!(first, second);
        assert_eq!(native_labels::read_with_bridge(&path, bridge.into()).unwrap().text, app.text);
        let project = path.with_extension("420p");
        assert_eq!(app.save_label_as_from_dialog(&project, false).unwrap(), SaveState::Complete);
        let mut reopened = LabelApp::default(); reopened.load_project(&project).unwrap(); assert_eq!(reopened.text, app.text);
        app.project_path = Some(path.clone()); app.saved_disk_snapshot = Some(second);
        std::fs::write(&path, b"external edit").unwrap();
        assert!(app.save_label_current(false).unwrap_err().contains("changed outside")); assert!(app.export_receiver.is_none());
        assert_eq!(std::fs::read(&path).unwrap(), b"external edit"); assert_eq!(std::fs::read(template).unwrap(), original);
        std::fs::remove_file(path).unwrap(); std::fs::remove_file(project).unwrap();
    }
    #[test]
    fn native_export_preserves_embedded_table_and_whitespace_only_rich_text_runs() {
        let (Ok(fixtures), Ok(_)) = (std::env::var("DYMO_TEST_TEMPLATE_DIR"), std::env::var("DYMO_TEST_BRIDGE")) else { return; };
        let dir = project_io::create_staging_dir(&std::env::temp_dir()).unwrap();
        let native = dir.join("source.dymo");
        let project = dir.join("converted.420p");
        let restored = dir.join("restored.dymo");
        let text = include_str!("../sdk-bridge/default-text.xml");
        let span = &text[text.find("<TextSpan>").unwrap()..text.find("</TextSpan>").unwrap() + "</TextSpan>".len()];
        let runs: String = ["A", "   ", "B"].iter().map(|value| span.replace("<Text />", &format!("<Text>{value}</Text>"))).collect();
        let source = std::fs::read_to_string(std::path::Path::new(&fixtures).join("9mm.dymo")).unwrap()
            .replace("<LabelObjects />", &format!("<LabelObjects>{}</LabelObjects>", text.replace(span, &runs)))
            .replace("<Columns></Columns>", "<Columns><Column>Sample</Column></Columns>")
            .replace("<Rows></Rows>", "<Rows><Row><Cell>  </Cell></Row><Row><Cell>A &amp; B</Cell></Row></Rows>");
        std::fs::write(&native, &source).unwrap();
        let original = native_labels::read(&native).unwrap();
        assert_eq!(original.text, "A   B");
        let expected_preview = sdk::native_preview(original).unwrap().image;
        convert_label_file(&native, &project, label_conversion::Direction::ToProject).unwrap();
        convert_label_file(&project, &restored, label_conversion::Direction::ToDymo).unwrap();
        let exported = std::fs::read_to_string(&restored).unwrap();
        assert!(exported.contains("<Column>Sample</Column>"));
        assert!(exported.contains("<Cell>  </Cell>"));
        assert!(exported.contains("<Cell>A &amp; B</Cell>"));
        let reopened = native_labels::read(&restored).unwrap();
        assert_eq!(reopened.text, "A   B");
        assert_eq!(sdk::native_preview(reopened).unwrap().image, expected_preview);
        assert_eq!(std::fs::read_to_string(&native).unwrap(), source);
        for path in [native, project, restored] { std::fs::remove_file(path).unwrap(); }
        std::fs::remove_dir(dir).unwrap();
    }
    #[test]
    fn large_native_image_roundtrips_through_checked_save_and_project_conversion() {
        let (Ok(fixtures), Ok(_)) = (std::env::var("DYMO_TEST_TEMPLATE_DIR"), std::env::var("DYMO_TEST_BRIDGE")) else { return; };
        let dir = std::env::temp_dir().join(format!("420p-large-image-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&dir).unwrap();
        let image = dir.join("synthetic.png");
        let mut state = 47_u32;
        let mut channel = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 24) as u8
        };
        image::RgbImage::from_fn(1050, 1050, |_, _| image::Rgb([channel(), channel(), channel()])).save(&image).unwrap();
        let native = dir.join("original.dymo");
        let project = dir.join("embedded.420p");
        let restored = dir.join("restored.dymo");
        let mut app = LabelApp { template_path: std::path::Path::new(&fixtures).join("9mm.dymo").to_string_lossy().into_owned(),
            black_and_white: false, image_path: image.to_string_lossy().into_owned(), ..Default::default() };
        assert_eq!(app.save_label_as_from_dialog(&native, false).unwrap(), SaveState::Pending);
        finish_test_label_save(&mut app);
        assert!(std::fs::metadata(&native).unwrap().len() > 4 * 1024 * 1024);
        let preview = sdk::native_preview(native_labels::read(&native).unwrap()).unwrap().image;
        convert_label_file(&native, &project, label_conversion::Direction::ToProject).unwrap();
        std::fs::remove_file(&image).unwrap();
        std::fs::remove_file(&native).unwrap();
        let mut embedded = LabelApp::default();
        embedded.load_project(&project).unwrap();
        assert_eq!(embedded.save_label_current(false).unwrap(), SaveState::Pending);
        embedded.text = "Edit while verifying".into();
        finish_test_label_save(&mut embedded);
        assert_ne!(embedded.document_key(), embedded.saved_key);
        assert!(embedded.file_status.contains("Newer edits"));
        convert_label_file(&project, &restored, label_conversion::Direction::ToDymo).unwrap();
        assert_eq!(sdk::native_preview(native_labels::read(&restored).unwrap()).unwrap().image, preview);
        std::fs::remove_file(project).unwrap();
        std::fs::remove_file(restored).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn conversion_refuses_to_recycle_a_counter_project_or_leave_an_unusable_destination() {
        use label_conversion::{Direction, Event, Request};
        let root = std::env::temp_dir().join(format!("420p-convert-counter-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&root).unwrap();
        let output = root.join("output");
        std::fs::create_dir(&output).unwrap();
        let source = root.join("sequence.420p");
        let mut app = LabelApp::default();
        app.features.add(features::FeatureKind::Counter, 9).unwrap();
        app.save_as(&source).unwrap();
        let original = std::fs::read(&source).unwrap();
        let mut request = Request::folder(root.clone(), output.clone(), Direction::ToDymo, false);
        request.recycle_originals = true;
        let mut result = None;
        label_conversion::run(request, &std::sync::atomic::AtomicBool::new(false),
            |event| if let Event::Finished(summary) = event { result = Some(summary); }, convert_label_file);
        let result = result.unwrap();
        assert_eq!((result.converted, result.recycled, result.skipped), (0, 0, 1));
        assert!(result.details.iter().any(|e| e.contains("counter") && e.contains(".420p")));
        assert_eq!(std::fs::read(&source).unwrap(), original);
        assert_eq!(std::fs::read_dir(&output).unwrap().count(), 0);
        std::fs::remove_file(source).unwrap();
        std::fs::remove_dir(output).unwrap();
        std::fs::remove_dir(root).unwrap();
    }

    #[test]
    fn directory_conversion_round_trips_both_formats_with_subfolders_and_sdk_preview_equality_when_fixtures_supplied() {
        use base64::Engine;
        use label_conversion::{Direction, Event, Request};
        let Ok(fixtures) = std::env::var("DYMO_TEST_TEMPLATE_DIR") else { return; };
        if std::env::var("DYMO_TEST_BRIDGE").is_err() { return; }
        let root = std::env::temp_dir().join(format!("420p-sdk-directory-conversion-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        std::fs::create_dir(&root).unwrap(); let root = std::fs::canonicalize(root).unwrap();
        let source = root.join("source"); let projects = root.join("projects"); let native_output = root.join("native-output");
        for folder in [&source, &projects, &native_output] { std::fs::create_dir(folder).unwrap(); }
        std::fs::create_dir(source.join("nested")).unwrap();
        let labels = [("one.with.dots.dymo", "9mm.dymo"), ("nested/two.dymo", "19mm.dymo")];
        let mut originals = Vec::new();
        for (relative, fixture) in labels {
            let bytes = std::fs::read(std::path::Path::new(&fixtures).join(fixture)).unwrap(); std::fs::write(source.join(relative), &bytes).unwrap(); originals.push((relative, bytes));
        }
        std::fs::write(source.join("invalid.dymo"), b"synthetic malformed document").unwrap();
        let cancel = std::sync::atomic::AtomicBool::new(false); let mut forward = None;
        label_conversion::run(Request::folder(source.clone(), projects.clone(), Direction::ToProject, true), &cancel,
            |event| if let Event::Finished(summary) = event { forward = Some(summary); }, convert_label_file);
        let forward = forward.unwrap(); assert_eq!(forward.converted, 2); assert_eq!(forward.skipped, 1); assert!(forward.details.iter().any(|error| error.contains("invalid.dymo")));
        let mut reverse = None;
        let cleanup = std::env::var("DYMO_TEST_RECYCLE").ok().as_deref() == Some("1");
        let mut reverse_request = Request::folder(projects.clone(), native_output.clone(), Direction::ToDymo, true);
        reverse_request.recycle_originals = cleanup; reverse_request.remove_empty_folders = cleanup;
        label_conversion::run(reverse_request, &cancel,
            |event| if let Event::Finished(summary) = event { reverse = Some(summary); }, convert_label_file);
        let reverse = reverse.unwrap(); assert_eq!(reverse.converted, 2); assert_eq!(reverse.skipped, 0);
        if cleanup { assert_eq!(reverse.recycled, 2); assert_eq!(reverse.folders_removed, 2); assert!(!projects.exists()); }
        for (relative, original) in originals {
            assert_eq!(std::fs::read(source.join(relative)).unwrap(), original);
            let before = native_labels::read(&source.join(relative)).unwrap(); let after = native_labels::read(&native_output.join(relative)).unwrap();
            let preview = |native: native_labels::NativeLabel| image::load_from_memory(&base64::engine::general_purpose::STANDARD.decode(native.reference_preview.unwrap()).unwrap()).unwrap().to_rgba8();
            assert_eq!(preview(before), preview(after)); assert_eq!(projects.join(std::path::Path::new(relative).with_extension("420p")).is_file(), !cleanup);
        }
        assert_eq!(std::fs::read(source.join("invalid.dymo")).unwrap(), b"synthetic malformed document");
        assert_eq!(root.parent().unwrap(), std::fs::canonicalize(std::env::temp_dir()).unwrap()); assert!(root.file_name().unwrap().to_string_lossy().starts_with("420p-sdk-directory-conversion-"));
        std::fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn existing_native_files_round_trip_without_source_changes_when_private_fixtures_supplied() {
        use base64::Engine;
        let (Ok(folder), Ok(bridge)) = (std::env::var("DYMO_TEST_NATIVE_DIR"), std::env::var("DYMO_TEST_BRIDGE")) else { return; };
        let mut tested = 0;
        for entry in std::fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path(); if path.extension().and_then(|s| s.to_str()) != Some("dymo") { continue; }
            let before = std::fs::read(&path).unwrap(); let native = native_labels::read_with_bridge(&path, bridge.clone().into()).unwrap();
            let reference = base64::engine::general_purpose::STANDARD.decode(native.reference_preview.as_ref().unwrap()).unwrap();
            let reference = image::load_from_memory(&reference).unwrap().to_rgba8();
            let preview = sdk::native_preview(native.clone()).unwrap(); assert_eq!(reference, preview.image, "The imported native preview changed");
            let mut app = LabelApp::default(); app.apply_native_label(&path, native);
            let target = std::env::temp_dir().join(format!("420p-native-converted-{}-{tested}.420p", std::process::id())); app.save_as(&target).unwrap();
            assert!(app.save_as(&target).is_err(), "conversion must not overwrite an existing project");
            let mut reopened = LabelApp::default(); reopened.load_project(&target).unwrap(); let embedded = reopened.native_template.unwrap();
            let preview = sdk::native_preview(embedded).unwrap(); assert_eq!(reference, preview.image, "The converted project preview changed");
            let dymo_target = target.with_extension("dymo");
            assert_eq!(app.save_label_as_from_dialog(&dymo_target, false).unwrap(), SaveState::Pending); finish_test_label_save(&mut app);
            let resaved = native_labels::read_with_bridge(&dymo_target, bridge.clone().into()).unwrap();
            let preview = sdk::native_preview(resaved).unwrap(); assert_eq!(reference, preview.image, "Saving as DYMO changed the imported preview");
            std::fs::remove_file(dymo_target).unwrap();
            assert_eq!(before, std::fs::read(&path).unwrap(), "The original DYMO file changed"); std::fs::remove_file(target).unwrap(); tested += 1;
        }
        assert!(tested > 0, "supply at least one private native fixture");
        println!("Verified {tested} original DYMO labels and converted projects without changing the originals.");
    }
    #[test]
    fn close_guard_runs_without_drawing_a_minimised_editor() {
        let check_close = |app: &mut LabelApp, minimised| {
            let ctx = egui::Context::default();
            let mut raw = egui::RawInput::default();
            let viewport = raw.viewports.entry(egui::ViewportId::ROOT).or_default();
            viewport.minimized = Some(minimised);
            viewport.events.push(egui::ViewportEvent::Close);
            let mut frame = eframe::Frame::_new_kittest();
            if minimised {
                let mut output = ctx.run_logic(&raw, |ctx| eframe::App::logic(app, ctx, &mut frame));
                return output.viewport_commands.remove(&egui::ViewportId::ROOT).unwrap_or_default();
            }
            let output = ctx.run_ui(raw, |ui| eframe::App::logic(app, ui.ctx(), &mut frame));
            output.viewport_output[&egui::ViewportId::ROOT].commands.clone()
        };
        for minimised in [true, false] {
            let mut app = LabelApp::default();
            assert!(!check_close(&mut app, minimised).contains(&egui::ViewportCommand::CancelClose));
            app.text = "Unsaved label".into();
            let commands = check_close(&mut app, minimised);
            assert!(commands.contains(&egui::ViewportCommand::CancelClose));
            assert!(commands.contains(&egui::ViewportCommand::Minimized(false)));
            assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::Exit)));
            app.allow_close = true;
            assert!(!check_close(&mut app, minimised).contains(&egui::ViewportCommand::CancelClose));
        }
        let mut printing = LabelApp::default();
        let (_sender, receiver) = std::sync::mpsc::channel();
        printing.print_receiver = Some(receiver);
        assert!(check_close(&mut printing, true).contains(&egui::ViewportCommand::CancelClose));
        assert!(printing.print_status.contains("print job"));
    }

    #[test]
    fn refreshing_the_same_label_invalidates_ready_and_in_flight_batch_rows() {
        let mut app = LabelApp::default();
        app.prepared_batch = vec!["Recipient".into()];
        app.preview_key = Some(app.key());
        app.batch_preview_key = Some(app.batch_key());
        let previous = app.batch_key();
        let (old_worker, receiver) = std::sync::mpsc::channel();
        app.batch_preview_receiver = Some(receiver);
        let before_refresh = app.document_key();
        app.start_preview(&egui::Context::default());
        assert_eq!(before_refresh, app.document_key());
        assert_ne!(previous, app.batch_key());
        assert!(app.batch_preview_key.is_none() && app.batch_preview_receiver.is_none());
        assert!(old_worker.send((previous, Err("old result".into()))).is_err());
    }

    #[test]
    fn late_contact_edit_stops_update_after_asynchronous_save() {
        let mut app = LabelApp { pending_document_action: Some(PendingDocumentAction::InstallUpdate), ..Default::default() };
        let saved_key = Some(app.document_key());
        app.data_tools.simulate_draft();
        app.finish_label_write(Ok(LabelWrite { path: "synthetic.dymo".into(), bytes: vec![],
            saved_key, continue_pending: true, warning: None }), &egui::Context::default());
        assert!(app.data_tools.has_unsaved_contacts());
        assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::InstallUpdate)));
        assert!(!app.app_update_restarting);
    }

    #[test]
    fn warn_before_flattening_studio_settings() {
        let mut app = LabelApp::default();
        assert!(!app.loses_editing_settings());
        app.layout.toggle_locked();
        assert!(app.loses_editing_settings());
        app.layout.toggle_locked();
        app.guides.set_snapping(false);
        assert!(app.loses_editing_settings());
        app.guides.set_snapping(true);
        app.add_feature(features::FeatureKind::Date);
        assert!(app.loses_editing_settings());
    }

    #[test]
    fn stale_removals_recover_and_unreadable_saves_preserve_the_previous_file() {
        let dir = project_io::create_staging_dir(&std::env::temp_dir()).unwrap();
        let path = dir.join("removals.420p");
        let mut app = LabelApp::default();
        app.layout.enable_manual(&serde_json::json!([{"Name":"TextObject0","Kind":"TextObject","Xmm":1.0,
            "Ymm":0.0,"WidthMm":8.0,"HeightMm":5.0,"Layer":0,"IsValid":true,"InCanvas":true}])).unwrap();
        app.add_feature(features::FeatureKind::Qr);
        let mut old: serde_json::Value = serde_json::from_slice(&app.project_bytes().unwrap()).unwrap();
        for count in [64, 65] {
            let obsolete: Vec<String> = (2..count+2).map(|id| format!("Extra{id}")).collect();
            old["pendingLayoutRemovals"] = serde_json::json!(obsolete);
            std::fs::write(&path, serde_json::to_vec(&old).unwrap()).unwrap();
            app.load_project(&path).unwrap();
            assert!(app.removed_objects.is_empty());
            app.removed_objects = obsolete;
            app.save_current().unwrap();
            app.load_project(&path).unwrap();
            assert!(app.removed_objects.is_empty());
        }
        let before = std::fs::read(&path).unwrap();
        app.text = "z".repeat(501);
        assert!(app.save_current().is_err());
        assert_eq!(std::fs::read(&path).unwrap(), before);
        std::fs::remove_file(path).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn cached_keys_follow_edits_but_ignore_selection() {
        let mut app = LabelApp::default();
        let empty = app.key();
        app.add_feature(features::FeatureKind::Shape);
        app.add_feature(features::FeatureKind::Line);
        let populated = app.key();
        assert_ne!(empty, populated);
        app.features.select_by_name("Extra1");
        assert_eq!(populated, app.key());
        app.layout.toggle_locked();
        assert_ne!(populated, app.key());
        app.layout.toggle_locked();
        assert_eq!(populated, app.key());
        app.features.remove_by_name("Extra1");
        assert_ne!(populated, app.key());
    }

    #[test]
    fn refreshing_an_unchanged_image_path_restarts_the_design_image_load() {
        let mut app = LabelApp { image_path: "synthetic-missing-image.png".into(), ..Default::default() };
        app.design_image_key = format!("{:?}", (&app.image_path, app.black_and_white, app.threshold));
        assert!(app.design_image_receiver.is_none());
        app.start_preview(&egui::Context::default());
        assert!(app.design_image_receiver.is_some());
    }

    #[test]
    fn final_exit_guard_preserves_a_print_started_after_the_unsaved_prompt() {
        let mut app = LabelApp::default();
        let (_sender, receiver) = std::sync::mpsc::channel();
        app.print_receiver = Some(receiver);
        let ctx = egui::Context::default();
        app.perform_document_action(PendingDocumentAction::Exit, &ctx);
        assert!(!app.allow_close, "a late print job must block confirmed exit");
        assert!(app.print_status.contains("current print job"));
        app.print_receiver = None;
        app.perform_document_action(PendingDocumentAction::Exit, &ctx);
        assert!(app.allow_close);
    }
    #[test]
    fn update_restart_preserves_unsaved_work_until_the_user_decides() {
        let mut app = LabelApp { text: "Unsaved label".into(), ..Default::default() };
        app.request_document_action(PendingDocumentAction::InstallUpdate, &egui::Context::default());
        assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::InstallUpdate)));
        assert_eq!(app.text, "Unsaved label"); assert!(!app.allow_close); assert!(!app.app_update_restarting);
        app.pending_document_action = None;
        assert_eq!(app.text, "Unsaved label"); assert!(!app.allow_close);
    }
    #[test]
    fn update_restart_rechecks_late_printer_work_before_starting_a_helper() {
        let mut app = LabelApp::default(); let ctx = egui::Context::default();
        let (_send, receive) = std::sync::mpsc::channel(); app.print_receiver = Some(receive);
        app.perform_document_action(PendingDocumentAction::InstallUpdate, &ctx);
        assert!(!app.allow_close); assert!(!app.app_update_restarting); assert!(app.app_update_install_receiver.is_none());
        app.print_receiver = None;
        let (_send, receive) = std::sync::mpsc::channel(); app.preview_receiver = Some(receive);
        app.perform_document_action(PendingDocumentAction::InstallUpdate, &ctx);
        assert!(!app.allow_close); assert!(!app.app_update_restarting); assert!(app.app_update_install_receiver.is_none());
    }
    #[test]
    fn closing_cancels_a_download_and_waits_for_it_without_discarding_a_label() {
        let mut app = LabelApp { text: "Keep this work".into(), ..Default::default() };
        let (send, receive) = std::sync::mpsc::channel(); app.app_update_download = Some(receive);
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)); app.app_update_cancel = Some(cancel.clone());
        app.request_document_action(PendingDocumentAction::Exit, &egui::Context::default());
        assert!(cancel.load(std::sync::atomic::Ordering::Acquire)); assert!(!app.allow_close); assert!(app.pending_document_action.is_none());
        send.send(update_package::DownloadEvent::Finished(Err("Cancelled".into()))).unwrap();
        app.poll_app_update_download(&egui::Context::default());
        assert!(matches!(app.pending_document_action, Some(PendingDocumentAction::Exit))); assert_eq!(app.text, "Keep this work"); assert!(!app.allow_close);
    }
    #[test]
    fn download_completion_keeps_the_ui_in_sync_with_the_committed_stage() {
        let mut app = LabelApp::default(); let (send, receive) = std::sync::mpsc::channel(); app.app_update_download = Some(receive);
        app.app_update_cancel = Some(std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true)));
        send.send(update_package::DownloadEvent::Finished(Ok(update_package::Prepared { version: "9.0.0".into(), install: std::path::PathBuf::from("synthetic"), files: Vec::new() }))).unwrap();
        app.poll_app_update_download(&egui::Context::default());
        assert_eq!(app.app_update_prepared.as_ref().unwrap().version, "9.0.0");
        let (send, receive) = std::sync::mpsc::channel(); app.app_update_download = Some(receive);
        send.send(update_package::DownloadEvent::Finished(Err("Update download cancelled.".into()))).unwrap();
        app.poll_app_update_download(&egui::Context::default());
        assert_eq!(app.app_update_prepared.unwrap().version, "9.0.0"); assert!(app.app_update_download.is_none());
    }
    #[test]
    fn a_restart_helper_error_keeps_the_editor_open_and_the_label_intact() {
        let mut app = LabelApp { text: "Keep this label".into(), app_update_restarting: true, ..Default::default() };
        app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(600);
        let (send, receive) = std::sync::mpsc::channel(); app.app_update_install_receiver = Some(receive);
        send.send(Err("Synthetic permission failure".into())).unwrap();
        egui::__run_test_ui(|ui| { ui.set_width(1000.0); app.draw(ui); });
        assert!(!app.allow_close); assert!(!app.app_update_restarting); assert_eq!(app.text, "Keep this label"); assert!(app.app_update_status.contains("Synthetic permission failure"));
    }
    #[test]
    fn new_and_open_clear_batch_and_keep_embedded_sources_local() {
        use base64::Engine;
        let mut app = LabelApp::default();
        let native = native_labels::NativeLabel::from_value(&serde_json::json!({
            "xml":base64::engine::general_purpose::STANDARD.encode(b"<DesktopLabel><LabelObjects><ShapeObject><Name>eXtra1</Name></ShapeObject></LabelObjects></DesktopLabel>"),
            "text":"","width":9,"font":"Arial","bold":false,"italic":false,"underline":false,"align":"Center"
        })).unwrap();
        let source = std::env::temp_dir().join("synthetic-origin").join("artwork.dymo");
        app.apply_native_label(&source, native);
        app.features.add(features::FeatureKind::Shape, 9).unwrap();
        assert_eq!(app.features.names(), ["Extra2"]);
        let mut legacy: serde_json::Value = serde_json::from_slice(&app.project_bytes().unwrap()).unwrap();
        assert_eq!(legacy["template"], "artwork.dymo");
        legacy["template"] = serde_json::json!(source);
        legacy["objects"] = serde_json::json!([]); // Project written before native name reservations.
        let target = std::env::temp_dir().join(format!("studio-editor-reopen-{}.420p", std::process::id()));
        std::fs::write(&target, serde_json::to_vec(&legacy).unwrap()).unwrap();
        app.prepared_batch.push("Previous job".into());
        app.show_batch = true;
        let previous_generation = app.batch_key();
        app.perform_document_action(PendingDocumentAction::New, &egui::Context::default());
        assert!(app.native_template.is_none());
        assert_eq!(app.template_path, built_in_template(9).unwrap_or_default());
        assert!(app.prepared_batch.is_empty() && !app.show_batch && app.batch_preview_key.is_none());
        app.prepared_batch.push("Previous job".into());
        assert_ne!(app.batch_key(), previous_generation);
        app.load_project(&target).unwrap();
        assert!(app.prepared_batch.is_empty());
        assert_eq!(app.template_path, "artwork.dymo");
        app.features.add(features::FeatureKind::Shape, 9).unwrap();
        assert_eq!(app.features.names(), ["Extra2"]);
        std::fs::remove_file(target).unwrap();
    }

    #[test]
    fn native_artwork_only_can_print_from_complete_sdk_fallback_when_fixtures_supplied() {
        let (Ok(dir), Ok(_)) = (std::env::var("DYMO_TEST_TEMPLATE_DIR"), std::env::var("DYMO_TEST_BRIDGE")) else { return; };
        let template = std::path::Path::new(&dir).join("9mm.dymo");
        let barcode = serde_json::json!({"kind":"barcode","name":"Extra1","value":"12345","xmm":0,"ymm":0,"widthMm":5,"heightMm":5});
        let preview = sdk::preview(sdk::LabelSource { template: template.to_string_lossy().into_owned(), ..Default::default() }, String::new(), vec![barcode]).unwrap();
        assert!(preview.design_image.is_none(), "barcodes require the complete standard image");
        let bytes = sdk::export_snapshot(&preview.snapshot, String::new(), preview.objects).unwrap();
        let path = std::env::temp_dir().join(format!("studio-artwork-fallback-{}.dymo", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        let mut app = LabelApp { next_status_check: std::time::Instant::now() + std::time::Duration::from_secs(600), ..Default::default() };
        app.connected = Some(true);
        for (file, has_ink) in [(&path, true), (&template, false)] {
            let native = native_labels::read(file).unwrap();
            app.apply_native_label(file, native.clone());
            app.design_mode = true;
            app.observed_key = app.key();
            let preview = sdk::native_preview(native).unwrap();
            let (send, receive) = std::sync::mpsc::channel();
            app.preview_receiver = Some(receive); app.pending_key = Some(app.key()); app.preview_due = None;
            send.send(Ok(PreviewAttempt { layout: None, preview: Ok(preview) })).unwrap();
            egui::__run_test_ui(|ui| { ui.set_width(1100.0); app.draw(ui); });
            assert!(app.uses_sdk_geometry());
            assert!(app.preview_image.is_some() && app.highres_design.is_none());
            assert_eq!(app.can_print(), has_ink);
        }
        app.native_template = None;
        app.features.add(features::FeatureKind::Barcode, 9).unwrap();
        assert!(app.uses_sdk_geometry(), "Studio objects also use the complete standard preview when the high-resolution SDK renderer is unavailable");
        app.preview_image = None;
        assert!(!app.uses_sdk_geometry(), "provisional edits can use the approximate design before a render completes");
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn full_editor_primary_drag_moves_shape_with_empty_text_and_nested_scroll_area() {
        let mut app = LabelApp { template_path: "synthetic.dymo".into(), design_mode: false, zoom: 1.0, ..Default::default() };
        app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(600);
        app.features.add(features::FeatureKind::Shape, 9).unwrap();
        app.guides.set_snapping(false);
        app.preview_dimensions = Some((40.866664338111875, 9.03111057281494));
        app.printable_origin = Some((10.583333081007003, 0.9877777189016341));
        app.printable_dimensions = Some((19.699999690055847, 7.055555891990661));
        app.all_layouts = Some(serde_json::json!([
            {"Name":"TextObject0","Kind":"TextObject","Xmm":0,"Ymm":0,"WidthMm":12.7,"HeightMm":7.0555559,"Layer":0,"IsValid":true,"InCanvas":true},
            {"Name":"Extra1","Kind":"ShapeObject","Xmm":12.69999924,"Ymm":0,"WidthMm":6.99999969,"HeightMm":7.0555559,"Layer":1,"IsValid":true,"InCanvas":true}
        ]));
        app.empty_primary_text = Some("TextObject0".into());
        app.preview_snapshot = Some(sdk::test_snapshot()); app.preview_objects = Some(vec![]);
        app.preview_key = Some(app.key()); app.observed_key = app.key();
        let ctx = egui::Context::default();
        let mut frame = |events| {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1280.0, 960.0))), events, ..Default::default() };
            let _ = ctx.run_ui(raw, |ui| {
                if app.preview_image.is_none() { app.preview_image = Some(ui.ctx().load_texture("synthetic-preview", egui::ColorImage::filled([290, 64], Color32::YELLOW), egui::TextureOptions::NEAREST)); }
                app.draw(ui);
            });
            (app.layout.is_manual(), app.layout.selected_names(), app.document_key())
        };
        let (_, _, before_click) = frame(vec![]);
        let rect = ctx.data(|data| data.get_temp::<egui::Rect>(egui::Id::new("test-label-preview-rect"))).unwrap();
        let start = egui::pos2(rect.left() + rect.width() * (26.783333 / 40.866664) as f32, rect.center().y);
        let button = |pos, pressed| egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE };
        frame(vec![egui::Event::PointerMoved(start), button(start, true)]);
        let (manual, selection, after_click) = frame(vec![button(start, false)]);
        assert!(!manual);
        assert_eq!(selection, ["Extra1"]);
        assert_eq!(before_click, after_click, "inspection must not dirty the document");
        frame(vec![egui::Event::PointerMoved(start), button(start, true)]);
        let end = start - Vec2::new(25.0, 0.0);
        frame(vec![egui::Event::PointerMoved(end)]);
        frame(vec![button(end, false)]);
        drop(frame);
        assert!(app.layout.is_manual(), "full editor should receive the primary drag, not the scroll area");
        let saved = app.layout.save_value();
        let shape = saved["objects"].as_array().unwrap().iter().find(|item| item["name"] == "Extra1").unwrap();
        assert!(shape["x"].as_f64().unwrap() < 12.0, "shape did not move: {saved}");
        assert!(app.pending_move.is_some());
        assert!(!app.can_print(), "moving invalidates the print snapshot until rerendered");
    }
    #[test]
    fn preview_context_targets_the_clicked_object_and_deletes_only_that_identity() {
        let mut app = LabelApp { text: "Keep this text".into(), image_path: "image.png".into(), design_mode: false, ..Default::default() };
        app.features.add(features::FeatureKind::Shape, 9).unwrap();
        app.preview_dimensions = Some((40.0, 9.0));
        app.printable_dimensions = Some((40.0, 9.0));
        app.printable_origin = Some((0.0, 0.0));
        app.all_layouts = Some(serde_json::json!([
            {"Name":"TextObject0","Kind":"TextObject","Xmm":0,"Ymm":0,"WidthMm":8,"HeightMm":7,"Layer":0},
            {"Name":"Extra1","Kind":"ShapeObject","Xmm":10,"Ymm":0,"WidthMm":8,"HeightMm":7,"Layer":1},
            {"Name":"ImageObject0","Kind":"ImageObject","Xmm":20,"Ymm":0,"WidthMm":8,"HeightMm":7,"Layer":2}
        ]));
        app.preview_key = Some(app.key());
        let rect = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 90.0));
        assert_eq!(app.preview_target_at(egui::pos2(30.0, 30.0), rect), Some(PreviewContextTarget::PrimaryText("TextObject0".into())));
        let shape = app.preview_target_at(egui::pos2(130.0, 30.0), rect).unwrap();
        assert_eq!(shape, PreviewContextTarget::Feature("Extra1".into()));
        let image = app.preview_target_at(egui::pos2(230.0, 30.0), rect).unwrap();
        assert_eq!(image, PreviewContextTarget::Image("ImageObject0".into()));
        app.delete_preview_target(&shape);
        assert!(app.features.is_empty());
        assert_eq!(app.text, "Keep this text");
        assert_eq!(app.image_path, "image.png");
        assert!(app.preview_target_at(egui::pos2(230.0, 30.0), rect).is_none(), "stale geometry must not select an object");
        app.layout.set_locked(true);
        app.delete_preview_target(&image);
        assert_eq!(app.image_path, "image.png");
        app.layout.set_locked(false);
        app.delete_preview_target(&image);
        assert!(app.image_path.is_empty());
        assert_eq!(app.text, "Keep this text");
    }
    #[test]
    fn workspace_fits_minimum_window_and_centres_short_and_extra_long_labels() {
        for (theme, width, height) in [
            (appearance::Appearance::Light, 720.0, 560.0),
            (appearance::Appearance::Dark, 1060.0, 760.0),
            (appearance::Appearance::Firefly, 1200.0, 800.0),
        ] {
            let ctx = egui::Context::default();
            theme.apply(&ctx);
            let mut app = LabelApp {
                next_status_check: std::time::Instant::now() + std::time::Duration::from_secs(600),
                service_status: "Disconnected".into(), connected: Some(false),
                preview_dimensions: Some((40.0, 9.0)), zoom: 1.0, ..Default::default()
            };
            app.observed_key = app.key();
            app.preview_key = Some(app.key());
            for (pixels, rulers, fit) in [(169, true, false), (3200, true, true), (3200, false, true)] {
                app.show_rulers = rulers;
                app.fit_requested = fit;
                app.preview_image = Some(ctx.load_texture("test-tape", egui::ColorImage::filled([pixels, 38], Color32::YELLOW), egui::TextureOptions::NEAREST));
                let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, height));
                for _ in 0..2 {
                    let mut output = ctx.run_ui(egui::RawInput { screen_rect: Some(screen), ..Default::default() }, |ui| app.draw(ui));
                    output.textures_delta.clear();
                }
                let rect = |name| ctx.data(|d| d.get_temp::<egui::Rect>(egui::Id::new(name))).unwrap();
                let canvas = rect("test-workspace-rect");
                let label = rect("test-label-preview-rect");
                let print = rect("test-print-rect");
                assert!(screen.contains_rect(canvas) && screen.contains_rect(print), "{theme:?}: screen {screen:?}, canvas {canvas:?}, print {print:?}");
                let ruler = if rulers { 36.0 } else { 0.0 };
                assert!((label.center().x - ruler / 2.0 - canvas.center().x).abs() < 1.0);
                if fit {
                    assert!((label.width() + ruler - canvas.width()).abs() < 1.0);
                    let fitted = app.zoom;
                    app.toolbar_action(toolbar::Action::ZoomOut, &ctx);
                    assert!(app.zoom <= fitted);
                    app.toolbar_action(toolbar::Action::ZoomIn, &ctx);
                    assert_eq!(app.zoom, 1.0);
                }
            }
        }
    }

    #[test]
    fn editor_renders_with_object_tools_and_an_added_shape() {
        let mut app = LabelApp { next_status_check: std::time::Instant::now() + std::time::Duration::from_secs(60), ..Default::default() };
        app.features.add(features::FeatureKind::Shape, 9).unwrap();
        app.design_mode = false;
        egui::__run_test_ui(|ui| { ui.set_width(1000.0); app.draw(ui); });
        assert!(!app.features.is_empty());
    }
    #[test]
    fn move_keeps_old_preview_visible_but_invalidates_print_snapshot() {
        let mut app = LabelApp { next_status_check: std::time::Instant::now() + std::time::Duration::from_secs(60), ..Default::default() };
        app.preview_snapshot = Some(sdk::test_snapshot());
        app.preview_objects = Some(vec![]);
        app.preview_key = Some("old key".into());
        app.observed_key = "old key".into();
        app.pending_move = Some(canvas_layout::MoveVisual { object: canvas_layout::Object { name: "shape".into(), x: 1.0, y: 0.0, width: 2.0, height: 2.0, layer: 0 }, x: 2.0, y: 0.0 });
        egui::__run_test_ui(|ui| {
            app.preview_image = Some(ui.ctx().load_texture("test-old-preview", egui::ColorImage::filled([8, 8], Color32::YELLOW), egui::TextureOptions::NEAREST));
            app.draw(ui);
        });
        assert!(app.preview_image.is_some(), "the old preview must remain visible while the SDK renders");
        assert!(app.preview_key.is_none() && app.preview_snapshot.is_none(), "a stale preview must never be printed");
    }
    #[test]
    fn threshold_change_keeps_previous_image_visible_but_not_printable() {
        let mut app = LabelApp { template_path: "example.dymo".into(), image_path: "example.png".into(), connected: Some(true), ..Default::default() };
        app.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(60);
        app.preview_snapshot = Some(sdk::test_snapshot());
        app.preview_objects = Some(vec![]);
        app.preview_key = Some(app.key());
        app.observed_key = app.key();
        app.preview_base_key = Some(app.threshold_base_key());
        app.threshold = 200;
        egui::__run_test_ui(|ui| {
            app.preview_image = Some(ui.ctx().load_texture("threshold-old-preview", egui::ColorImage::filled([8, 8], Color32::YELLOW), egui::TextureOptions::NEAREST));
            app.draw(ui);
        });
        assert!(app.preview_image.is_some());
        assert!(app.preview_status.contains("Previous preview"), "{}", app.preview_status);
        assert!(!app.can_print());
        assert!(app.preview_snapshot.is_none());
    }
    #[test]
    fn formatting_dropdowns_share_the_same_vertical_bounds() {
        egui::__run_test_ui(|ui| {
            ui.set_width(700.0);
            let (mut bold, mut italic, mut underline) = (false, false, false);
            let mut font = "Segoe UI".to_string();
            let mut align = "Center".to_string();
            let fonts = vec![font.clone()];
            let (first, second) = formatting_controls(ui, &mut bold, &mut italic, &mut underline, &mut font, &fonts, &mut align);
            assert!((first.top() - second.top()).abs() < 0.01, "formatting controls must have the same top edge");
            assert!((first.bottom() - second.bottom()).abs() < 0.01, "formatting controls must have the same bottom edge");
        });
    }
    #[test]
    fn print_readiness_uses_final_ink_and_confirmed_printer_faults() {
        let mut app = LabelApp { connected: Some(true), image_path: "synthetic.png".into(), ..Default::default() };
        app.preview_key = Some(app.key());
        app.preview_snapshot = Some(sdk::test_snapshot());
        app.preview_objects = Some(vec![]);
        let ctx = egui::Context::default();
        app.preview_image = Some(ctx.load_texture("blank", egui::ColorImage::filled([1, 1], Color32::WHITE), egui::TextureOptions::NEAREST));
        assert!(!app.can_print());
        app.preview_has_ink = true;
        assert!(app.can_print());
        for fault in [sdk::PrintBlock::NoCassette, sdk::PrintBlock::LowPower, sdk::PrintBlock::PrinterError] {
            let mut status = sdk::DeviceStatus::unavailable();
            status.available = true;
            status.print_block = Some(fault);
            app.apply_device_status(Ok(status));
            assert!(!app.can_print());
        }
        app.apply_device_status(Ok(sdk::DeviceStatus::unavailable()));
        assert!(app.can_print());
        app.preview_print_issue = Some("Unreadable QR".into());
        assert!(!app.can_print());
    }

    #[test]
    fn added_objects_require_dymo_preview_and_counters_are_planned() {
        let mut app = LabelApp { connected: Some(true), ..Default::default() };
        app.features.add(features::FeatureKind::Shape, 9).unwrap();
        app.preview_key = Some(app.key());
        app.preview_snapshot = Some(sdk::test_snapshot());
        app.preview_objects = Some(vec![]);
        assert!(!app.can_print(), "the smooth design does not show SDK objects");
        app.design_mode = false;
        assert!(app.can_print());
        app.features.add(features::FeatureKind::Counter, 9).unwrap();
        app.preview_key = Some(app.key());
        app.preview_objects = Some(app.features.request_value(9).unwrap().as_array().unwrap().clone());
        app.copies = 2;
        assert!(app.can_print());
        let objects = app.features.request_value(9).unwrap().as_array().unwrap().clone();
        assert_eq!(sequence::plan(&objects, app.copies).unwrap().labels.len(), 2);
        app.copies = 1;
        assert!(app.can_print());
    }
    #[test]
    fn prepared_rows_reuse_the_captured_preview_objects() {
        let mut app = LabelApp { connected: Some(true), text: "Item".into(), ..Default::default() };
        app.features.add(features::FeatureKind::Date, 9).unwrap();
        assert!(app.features.request_value(9).is_err(), "captured values must not be generated at print time");
        let objects = app.features.capture_request(9).unwrap().as_array().unwrap().clone();
        app.preview_snapshot = Some(sdk::test_snapshot());
        app.preview_objects = Some(objects.clone());
        app.preview_key = Some(app.key());
        app.design_mode = false;
        app.prepared_batch = vec!["one".into(), "two".into()];
        assert!(app.can_print());
        let jobs = app.prepared_batch_jobs().unwrap();
        assert_eq!(jobs.len(), 2);
        assert_eq!(jobs[0].objects, objects);
        assert_eq!(jobs[1].objects, objects);
    }
    #[test]
    fn context_edits_handle_unicode_selection_and_character_limit() {
        let mut text = "A£猫B".to_owned();
        assert_eq!(text_range(&text, 1..3), "£猫");
        assert_eq!(replace_text_range(&mut text, 1..3, "é"), 2);
        assert_eq!(text, "AéB");
        let mut text = "x".repeat(499);
        assert_eq!(replace_text_range(&mut text, 499..499, "猫🐈"), 500);
        assert_eq!(text.chars().count(), 500);
        assert!(text.ends_with('猫'));
    }
    #[test]
    fn saved_label_round_trips_and_refuses_overwrite() {
        let path = std::env::temp_dir().join(format!("dymo420p-test-{}-{}.420p", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let feature_data = serde_json::json!([{"kind":"qr", "value":"test content"}]);
        let features = features::Features::load_value(&feature_data, 19).unwrap();
        let mut original = LabelApp { text: "A & B".into(), width_mm: 19, template_path: "template.dymo".into(), bold: true, features, ..Default::default() };
        original.save_as(&path).unwrap();
        assert!(original.save_as(&path).is_err());
        let mut loaded = LabelApp::default();
        loaded.load_project(&path).unwrap();
        assert_eq!(loaded.text, "A & B"); assert_eq!(loaded.width_mm, 19); assert!(loaded.bold);
        assert_eq!(loaded.features.save_value(), original.features.save_value());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn confirmed_save_as_replaces_only_the_expected_file() {
        let path = std::env::temp_dir().join(format!("dymo420p-save-as-{}-{}.420p", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let mut app = LabelApp { text: "Initial".into(), ..Default::default() };
        app.save_as(&path).unwrap();
        let original = std::fs::read(&path).unwrap();
        app.text = "Replacement".into();
        app.save_as_expected(&path, Some(original)).unwrap();
        let saved = std::fs::read(&path).unwrap();
        assert!(String::from_utf8_lossy(&saved).contains("Replacement"));
        assert_eq!(app.saved_disk_snapshot.as_ref(), Some(&saved));
        assert_eq!(app.project_path.as_deref(), Some(path.as_path()));
        assert_eq!(app.saved_key, app.document_key());

        std::fs::write(&path, "external change").unwrap();
        app.text = "Must not replace external change".into();
        assert!(app.save_as_expected(&path, Some(saved.clone())).unwrap_err().contains("changed while preparing"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "external change");
        assert_eq!(app.saved_disk_snapshot.as_ref(), Some(&saved));
        assert_ne!(app.saved_key, app.document_key());
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn guides_and_manual_object_identities_survive_project_save_and_reopen() {
        let path = std::env::temp_dir().join(format!("dymo-layout-project-{}-{}.420p", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let mut app = LabelApp { features: features::Features::load_value(&serde_json::json!([{"kind":"shape","name":"Extra2","variant":"Rectangle","value":""}]), 9).unwrap(), ..Default::default() };
        let snapshot = serde_json::json!([
            {"Name":"TextObject0","Kind":"TextObject","Xmm":1.0,"Ymm":0.0,"WidthMm":8.0,"HeightMm":5.0,"Layer":0,"IsValid":true,"InCanvas":true},
            {"Name":"Extra2","Kind":"ShapeObject","Xmm":12.0,"Ymm":0.0,"WidthMm":5.0,"HeightMm":5.0,"Layer":1,"IsValid":true,"InCanvas":true},
            {"Name":"ImageObject0","Kind":"ImageObject","Xmm":18.0,"Ymm":0.0,"WidthMm":5.0,"HeightMm":5.0,"Layer":2,"IsValid":true,"InCanvas":true}
        ]);
        app.layout.enable_manual(&snapshot).unwrap();
        app.guides = guides::Guides::load_value(&serde_json::json!({"version":1,"visible":true,"snap":true,"verticalMm":[10.0],"horizontalMm":[2.0]})).unwrap();
        app.removed_objects.push("ImageObject0".into());
        app.save_as(&path).unwrap();
        let mut reopened = LabelApp::default(); reopened.load_project(&path).unwrap();
        assert_eq!(reopened.features.names(), vec!["Extra2"]);
        assert_eq!(reopened.layout.save_value(), app.layout.save_value());
        assert_eq!(reopened.guides.save_value(), app.guides.save_value());
        assert_eq!(reopened.removed_objects, vec!["ImageObject0"]);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn save_detects_external_changes_before_replacing_a_label() {
        let path = std::env::temp_dir().join(format!("dymo420p-conflict-{}-{}.420p", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        let mut app = LabelApp { text: "Initial".into(), ..Default::default() };
        app.save_as(&path).unwrap();
        app.text = "Edited in app".into();
        app.save_current().unwrap();
        assert!(std::fs::read_to_string(&path).unwrap().contains("Edited in app"));
        std::fs::write(&path, "external update").unwrap();
        app.text = "Another change".into();
        assert!(app.save_current().unwrap_err().contains("changed outside"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "external update");
        std::fs::remove_file(path).unwrap();
    }
}
