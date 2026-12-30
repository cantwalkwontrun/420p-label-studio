use super::*;

impl LabelApp {
    pub(super) fn can_export(&self) -> bool {
        self.preview_key.as_ref() == Some(&self.key())
            && self.preview_receiver.is_none()
            && !self.canvas.is_dragging()
            && self.preview_snapshot.is_some()
            && self.preview_objects.is_some()
            && self.export_receiver.is_none()
    }

    pub(super) fn export_dymo(&mut self) {
        if !self.can_export() {
            return;
        }
        let Some(path) = rfd::FileDialog::new()
            .add_filter("DYMO labels", &["dymo"])
            .set_file_name("label.dymo")
            .save_file()
        else {
            return;
        };
        if let Err(error) = destination_contents(&path)
            .and_then(|original| self.start_dymo_write(path, original, false, false))
        {
            self.file_status = error;
        }
    }

    pub(super) fn start_dymo_write(
        &mut self,
        path: std::path::PathBuf,
        original: Option<Vec<u8>>,
        save: bool,
        continue_pending: bool,
    ) -> Result<(), String> {
        if self.export_receiver.is_some() || self.native_import_receiver.is_some() {
            return Err("Wait for the current label operation to finish before saving.".into());
        }
        if !has_extension(&path, "dymo") {
            return Err("Choose the .dymo extension for a DYMO label.".into());
        }
        if !save && self.project_path.as_deref().is_some_and(|active| same_destination(active, &path)) {
            return Err("Use Save to update the current DYMO label, or export to another file.".into());
        }
        if self.canvas.is_dragging() {
            return Err("Finish moving the object before saving.".into());
        }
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

    pub(super) fn capture_dymo_export(&self) -> Result<DymoExportInputs, String> {
        if self.features.has_counter() {
            return Err("Save this counter label as a .420p project to keep its sequence. Studio cannot reopen an exported DYMO counter for printing.".into());
        }
        let objects = self.features.capture_request(self.width_mm)?.as_array().cloned().unwrap_or_default();
        Ok(DymoExportInputs {
            frozen: if self.can_export() {
                self.preview_snapshot.clone().zip(self.preview_objects.clone())
            } else {
                None
            },
            source: self.label_source(None),
            text: self.text.clone(),
            objects,
            layout: self.layout.clone(),
            removed: self.removed_objects.clone(),
        })
    }

    pub(super) fn label_source(
        &self,
        fallback: Option<std::sync::mpsc::Sender<image::RgbaImage>>,
    ) -> sdk::LabelSource {
        sdk::LabelSource {
            template: self.template_path.clone(),
            image_path: self.image_path.clone(),
            native: self.native_template.clone(),
            monochrome: self.black_and_white,
            cutoff: self.threshold,
            width: self.width_mm,
            bold: self.bold,
            italic: self.italic,
            underline: self.underline,
            font: self.font.clone(),
            align: self.align.clone(),
            fallback,
        }
    }

    pub(super) fn finish_label_write(&mut self, result: Result<LabelWrite, String>, ctx: &egui::Context) {
        self.export_receiver = None;
        match result {
            Err(error) => self.file_status = error,
            Ok(write) => {
                if let Some(key) = write.saved_key {
                    let format =
                        if has_extension(&write.path, "420p") { "420P project" } else { "DYMO label" };
                    recents::record(&write.path);
                    self.project_path = Some(write.path);
                    self.saved_disk_snapshot = Some(write.bytes);
                    self.saved_key = key;
                    let unchanged = self.saved_key == self.document_key();
                    self.file_status = if unchanged {
                        format!("{format} saved.")
                    } else {
                        format!("{format} saved. Newer edits are still unsaved.")
                    };
                    if unchanged
                        && write.continue_pending
                        && write.warning.is_none()
                        && !self.data_tools.has_unsaved_contacts()
                        && let Some(action) = self.pending_document_action.take()
                    {
                        self.perform_document_action(action, ctx);
                    }
                } else {
                    self.file_status = "DYMO label exported.".into();
                }
                if let Some(warning) = write.warning {
                    self.file_status = warning;
                }
            }
        }
    }

    pub(super) fn loses_editing_settings(&self) -> bool {
        self.guides != guides::Guides::default()
            || self.layout.is_locked()
            || self.features.has_preview_captured_datetime()
    }

    fn save_from_ui(&mut self, save_as: bool, continue_pending: bool) -> Option<Result<SaveState, String>> {
        if self.export_receiver.is_some() || self.native_import_receiver.is_some() {
            return Some(Err("Wait for the current label operation to finish before saving.".into()));
        }
        let current = !save_as && self.project_path.is_some();
        let path = if current {
            self.project_path.clone()?
        } else {
            save_label_dialog(self.project_path.as_deref()).save_file()?
        };
        if has_extension(&path, "dymo") && self.loses_editing_settings() {
            use rfd::{MessageButtons, MessageDialog, MessageDialogResult};
            // Snapshot the file at picker confirmation, before the user can
            // leave the settings dialog open while another app saves there.
            let confirmed = if current {
                None
            } else {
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
                    let target = rfd::FileDialog::new()
                        .add_filter("420P project", &["420p"])
                        .set_file_name(path.with_extension("420p").file_name()?.to_string_lossy())
                        .save_file()?;
                    if !has_extension(&target, "420p") {
                        return Some(Err("Choose a .420p filename to keep Studio settings.".into()));
                    }
                    return Some(self.save_label_as_from_dialog(&target, continue_pending));
                }
                MessageDialogResult::No if !current => {
                    return Some(
                        self.start_dymo_write(path, confirmed, true, continue_pending)
                            .map(|()| SaveState::Pending),
                    );
                }
                MessageDialogResult::No => {}
                _ => return None,
            }
        }
        Some(if current {
            self.save_label_current(continue_pending)
        } else {
            self.save_label_as_from_dialog(&path, continue_pending)
        })
    }

    pub(super) fn save_label_as_from_dialog(
        &mut self,
        path: &std::path::Path,
        continue_pending: bool,
    ) -> Result<SaveState, String> {
        if self.export_receiver.is_some() || self.native_import_receiver.is_some() {
            return Err("Wait for the current label operation to finish before saving.".into());
        }
        if has_extension(path, "420p") && self.native_template.is_some() {
            self.start_embedded_project_write(path.to_owned(), destination_contents(path)?, continue_pending)
        } else if has_extension(path, "420p") {
            self.save_as_from_dialog(path)?;
            Ok(SaveState::Complete)
        } else if has_extension(path, "dymo") {
            self.start_dymo_write(path.to_owned(), destination_contents(path)?, true, continue_pending)?;
            Ok(SaveState::Pending)
        } else {
            Err("Choose .420p for a 420P project or .dymo for a DYMO label.".into())
        }
    }

    pub(super) fn save_label_current(&mut self, continue_pending: bool) -> Result<SaveState, String> {
        if self.export_receiver.is_some() || self.native_import_receiver.is_some() {
            return Err("Wait for the current label operation to finish before saving.".into());
        }
        let path = self.project_path.clone().ok_or("Use Save as to choose a file first.")?;
        if has_extension(&path, "420p") && self.native_template.is_some() {
            let snapshot = self.saved_disk_snapshot.clone().ok_or("Use Save as to choose a project file.")?;
            return self.start_embedded_project_write(path, Some(snapshot), continue_pending);
        }
        if !has_extension(&path, "dymo") {
            self.save_current()?;
            return Ok(SaveState::Complete);
        }
        let original = destination_contents(&path)?;
        if original.is_none() || original != self.saved_disk_snapshot {
            return Err(
                "The label file changed outside this app. Use Save as to avoid overwriting those changes."
                    .into(),
            );
        }
        self.start_dymo_write(path, original, true, continue_pending)?;
        Ok(SaveState::Pending)
    }

    pub(super) fn save_label_command(&mut self, save_as: bool) {
        self.file_status.clear();
        let result = self.save_from_ui(save_as, false);
        match result {
            Some(Ok(SaveState::Complete)) => {
                if let Some(path) = &self.project_path {
                    recents::record(path);
                }
                if self.file_status.is_empty() {
                    self.file_status = "420P project saved.".into();
                }
            }
            Some(Err(error)) => self.file_status = error,
            _ => {}
        }
    }

    // Embedded DYMO projects can contain several MiB of artwork. Reopening
    // the staged file decodes and validates all of it. Share the export worker
    // lifecycle so typing can continue and restart still waits for verification.
    fn start_embedded_project_write(
        &mut self,
        path: std::path::PathBuf,
        original: Option<Vec<u8>>,
        continue_pending: bool,
    ) -> Result<SaveState, String> {
        let bytes = self.project_bytes()?;
        let saved_key = Some(self.document_key());
        let (send, receive) = std::sync::mpsc::channel();
        self.export_receiver = Some(receive);
        self.file_status = "Saving 420P project…".into();
        std::thread::spawn(move || {
            let result = project_io::write_checked_with_warning(
                &path,
                &bytes,
                original.as_deref(),
                Self::verify_project,
            )
            .map(|warning| LabelWrite { path, bytes, saved_key, continue_pending, warning });
            let _ = send.send(result);
        });
        Ok(SaveState::Pending)
    }

    fn verify_project(staged: &std::path::Path) -> Result<(), String> {
        Self::default().load_project(staged).map_err(|error| {
            format!("The project could not be reopened. The existing file was kept. {error}")
        })
    }

    pub(super) fn project_bytes(&self) -> Result<Vec<u8>, String> {
        let objects = self.features.project_value()?;
        let pending: Vec<_> = self.removed_objects.iter().filter(|name| self.layout.contains(name)).collect();
        let template = if built_in_template(self.width_mm).as_ref() == Some(&self.template_path) {
            format!("builtin:{}", self.width_mm)
        } else {
            self.template_path.clone()
        };
        let value = serde_json::json!({"version":if self.native_template.is_some() {2} else {1},"text":self.text,"width":self.width_mm,"template":template,"image":self.image_path,"monochrome":self.black_and_white,"threshold":self.threshold,"bold":self.bold,"italic":self.italic,"underline":self.underline,"font":self.font,"align":self.align,"objects":objects,"layout":self.layout.save_value(),"guides":self.guides.save_value(),"pendingLayoutRemovals":pending,"nativeTemplate":self.native_template.as_ref().map(|n| n.value())});
        let bytes = serde_json::to_vec_pretty(&value).map_err(|e| e.to_string())?;
        if bytes.len() > project_io::PROJECT_LIMIT {
            return Err("The project exceeds the 24 MiB limit.".into());
        }
        Ok(bytes)
    }
    pub(super) fn save_as(&mut self, path: &std::path::Path) -> Result<(), String> {
        self.save_as_expected(path, None)
    }
    /// Only call after the native Save As dialogue has accepted the path,
    /// including its overwrite confirmation when the destination exists.
    pub(super) fn save_as_from_dialog(&mut self, path: &std::path::Path) -> Result<(), String> {
        match destination_contents(path)? {
            None => self.save_as(path),
            previous => self.save_as_expected(path, previous),
        }
    }
    pub(super) fn save_as_expected(
        &mut self,
        path: &std::path::Path,
        previous: Option<Vec<u8>>,
    ) -> Result<(), String> {
        if path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("dymo") || e.eq_ignore_ascii_case("label"))
        {
            return Err("Save projects with the .420p extension. Use Export DYMO label for .dymo output; the original label was not changed.".into());
        }
        let bytes = self.project_bytes()?;
        if destination_contents(path)? != previous {
            return Err("The label file changed while preparing the save. Choose another file to avoid overwriting those changes.".into());
        }
        if let Some(warning) =
            project_io::write_checked_with_warning(path, &bytes, previous.as_deref(), Self::verify_project)?
        {
            self.file_status = warning;
        }
        self.project_path = Some(path.to_owned());
        self.saved_disk_snapshot = Some(bytes);
        self.saved_key = self.document_key();
        Ok(())
    }
    pub(super) fn save_current(&mut self) -> Result<(), String> {
        let path = self.project_path.as_ref().ok_or("Use Save as to choose a file first.")?;
        if has_extension(path, "dymo") || has_extension(path, "label") {
            return Err("Use the DYMO save operation for native labels.".into());
        }
        let current =
            project_io::read_label(path).map_err(|e| format!("Could not read the existing label: {e}"))?;
        if self.saved_disk_snapshot.as_ref() != Some(&current) {
            return Err(
                "The label file changed outside this app. Use Save as to avoid overwriting those changes."
                    .into(),
            );
        }
        let bytes = self.project_bytes()?;
        if let Some(warning) =
            project_io::write_checked_with_warning(path, &bytes, Some(&current), Self::verify_project)?
        {
            self.file_status = warning;
        }
        self.saved_disk_snapshot = Some(bytes);
        self.saved_key = self.document_key();
        Ok(())
    }
    pub(super) fn request_document_action(&mut self, action: PendingDocumentAction, ctx: &egui::Context) {
        if self.native_import_receiver.is_some() {
            return;
        }
        if self.export_receiver.is_some() {
            self.file_status =
                "Wait for label saving or export to finish before changing documents, closing or restarting."
                    .into();
            return;
        }
        if matches!(action, PendingDocumentAction::Exit | PendingDocumentAction::InstallUpdate)
            && self.conversion_receiver.is_some()
        {
            self.file_status = "Wait for label conversion to finish before closing or restarting.".into();
            return;
        }
        if self.app_update_restarting {
            return;
        }
        if matches!(action, PendingDocumentAction::Exit) && self.app_update_download.is_some() {
            self.app_update_exit_after_download = true;
            if let Some(cancel) = &self.app_update_cancel {
                cancel.store(true, std::sync::atomic::Ordering::Release);
            }
            self.app_update_status = "Cancelling the download before closing…".into();
            return;
        }
        let closing = matches!(action, PendingDocumentAction::Exit | PendingDocumentAction::InstallUpdate);
        if closing && self.print_receiver.is_some() {
            self.print_status =
                "Wait for the current print job to finish, or cancel remaining labels, before exiting."
                    .into();
            return;
        }
        if matches!(action, PendingDocumentAction::InstallUpdate) && self.update_printer_work_busy() {
            self.app_update_status = "Wait for printer operations to finish before restarting.".into();
            return;
        }
        if self.document_key() != self.saved_key || (closing && self.data_tools.has_unsaved_contacts()) {
            self.pending_document_action = Some(action);
        } else {
            self.perform_document_action(action, ctx);
        }
    }
    fn reset_document_views(&mut self) {
        self.document_generation = self.document_generation.wrapping_add(1);
        self.invalidate_batch_preview();
        self.prepared_batch.clear();
        self.batch_selected = 0;
        self.batch_status.clear();
        self.show_batch = false;
        self.clear_render();
        self.preview_snapshot = None;
        self.preview_objects = None;
        self.preview_key = None;
        self.pending_key = None;
        self.object_layouts.clear();
        self.pending_move = None;
        self.preview_context_target = None;
        self.right_click_selection = None;
        self.canvas.cancel();
        self.design_image = None;
        self.design_image_key.clear();
        self.design_image_receiver = None;
        self.preview_base_key = None;
        self.preview_has_ink = false;
        self.preview_print_issue = None;
        self.threshold_image_blank = false;
        self.preview_status = "Generate a preview to see the label.".into();
        self.observed_key.clear();
        self.preview_due = Some(std::time::Instant::now());
    }

    pub(super) fn perform_document_action(&mut self, action: PendingDocumentAction, ctx: &egui::Context) {
        if self.native_import_receiver.is_some() {
            return;
        }
        if self.export_receiver.is_some() {
            self.file_status =
                "Wait for label saving or export to finish before changing documents, closing or restarting."
                    .into();
            return;
        }
        if matches!(action, PendingDocumentAction::Exit | PendingDocumentAction::InstallUpdate)
            && self.conversion_receiver.is_some()
        {
            self.file_status = "Wait for label conversion to finish before closing or restarting.".into();
            return;
        }
        match action {
            PendingDocumentAction::New => {
                self.reset_document_views();
                self.native_template = None;
                self.template_path = built_in_template(self.width_mm).unwrap_or_default();
                self.text.clear();
                self.image_path.clear();
                self.features = features::Features::default();
                self.layout = layout_tools::LayoutState::default();
                self.guides = guides::Guides::default();
                self.known_features.clear();
                self.known_image = false;
                self.removed_objects.clear();
                self.bold = false;
                self.italic = false;
                self.underline = false;
                self.font = "Segoe UI".into();
                self.align = "Center".into();
                self.project_path = None;
                self.saved_disk_snapshot = None;
                self.design_mode = true;
                self.file_status = "New label.".into();
                self.saved_key = self.document_key();
                ctx.data_mut(|data| {
                    data.remove::<egui::text_edit::TextEditState>(egui::Id::new("label-text-editor"))
                });
            }
            PendingDocumentAction::Open(path) => {
                if path
                    .extension()
                    .and_then(|s| s.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("dymo") || e.eq_ignore_ascii_case("label"))
                {
                    let (send, receive) = std::sync::mpsc::channel();
                    self.native_import_receiver = Some(receive);
                    std::thread::spawn(move || {
                        let result = native_labels::read(&path);
                        let _ = send.send((path, result));
                    });
                    return;
                }
                self.file_status = match self.load_project(&path) {
                    Ok(()) => {
                        recents::record(&path);
                        ctx.data_mut(|data| {
                            data.remove::<egui::text_edit::TextEditState>(egui::Id::new("label-text-editor"))
                        });
                        "Label opened.".into()
                    }
                    Err(e) => e,
                };
            }
            PendingDocumentAction::Exit => {
                if self.app_update_download.is_some() {
                    self.request_document_action(PendingDocumentAction::Exit, ctx);
                    return;
                }
                // The unsaved-changes dialogue is non-modal: printing may have
                // started since the exit request. Recheck at the final gate.
                if self.print_receiver.is_some() {
                    self.print_status = "Wait for the current print job to finish, or cancel remaining labels, before exiting.".into();
                    return;
                }
                self.allow_close = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
            PendingDocumentAction::InstallUpdate => {
                if self.update_printer_work_busy()
                    || self.app_update_download.is_some()
                    || self.app_update_restarting
                {
                    self.app_update_status =
                        "Wait for printer operations and downloads to finish before restarting.".into();
                    return;
                }
                let Some(prepared) = self.app_update_prepared.clone() else {
                    self.app_update_status = "Download and verify an update first.".into();
                    return;
                };
                let (send, receive) = std::sync::mpsc::channel();
                let Some(window) = self.app_window.clone() else {
                    self.app_update_status = "Cannot verify the current app window for restart.".into();
                    return;
                };
                self.app_update_install_receiver = Some(receive);
                self.app_update_restarting = true;
                self.app_update_status =
                    "Preparing the verified restart. Your current app will stay open if this fails.".into();
                std::thread::spawn(move || {
                    let _ = send.send(updater::start(&prepared, &window));
                });
            }
        }
    }
    pub(super) fn load_project(&mut self, path: &std::path::Path) -> Result<(), String> {
        let bytes = project_io::read_bounded(path, project_io::PROJECT_LIMIT)
            .map_err(|e| format!("Could not open label: {e}"))?;
        let v: serde_json::Value =
            serde_json::from_slice(&bytes).map_err(|e| format!("Invalid label file: {e}"))?;
        if !matches!(v["version"].as_u64(), Some(1 | 2)) {
            return Err("Unsupported label version.".into());
        }
        let text = v["text"].as_str().ok_or("Label text missing")?;
        let width = v["width"].as_u64().ok_or("Tape width missing")?;
        if ![6, 9, 12, 19].contains(&width) || text.chars().count() > 500 {
            return Err("Invalid label text or tape width.".into());
        }
        let template = v["template"].as_str().ok_or("Template missing")?;
        let image = v["image"].as_str().ok_or("Image path missing")?;
        let threshold =
            v["threshold"].as_u64().filter(|n| (1..=254).contains(n)).ok_or("Invalid image threshold")?;
        let monochrome = v["monochrome"].as_bool().ok_or("Image setting missing")?;
        let bold = v["bold"].as_bool().ok_or("Bold setting missing")?;
        let italic = v["italic"].as_bool().ok_or("Italic setting missing")?;
        let underline = v["underline"].as_bool().unwrap_or(false);
        let font = v["font"].as_str().unwrap_or("Segoe UI");
        let align = v["align"].as_str().unwrap_or("Center");
        if font.trim().is_empty()
            || font.len() > 128
            || font.chars().any(char::is_control)
            || !["Left", "Center", "Right"].contains(&align)
        {
            return Err("Invalid text formatting.".into());
        }
        let mut features = if let Some(objects) = v.get("objects") {
            features::Features::load_value(objects, width as u8)?
        } else {
            features::Features::default()
        };
        let native = v
            .get("nativeTemplate")
            .filter(|value| !value.is_null())
            .map(native_labels::NativeLabel::from_value)
            .transpose()?;
        if v["version"].as_u64() == Some(2) && native.is_none() {
            return Err("The embedded DYMO document is missing.".into());
        }
        if native.as_ref().is_some_and(|n| n.width as u64 != width) {
            return Err("The embedded DYMO label width does not match the project.".into());
        }
        let layout =
            layout_tools::LayoutState::load_value(v.get("layout").unwrap_or(&serde_json::Value::Null))?;
        let guides = guides::Guides::load_value(v.get("guides").unwrap_or(&serde_json::Value::Null))?;
        let mut pending_removals = Vec::new();
        if let Some(value) = v.get("pendingLayoutRemovals") {
            let rows = value.as_array().ok_or("Invalid pending layout removals.")?;
            // Older builds accumulated redundant entries while an object
            // was invalid. Only retained layout identities can need removal.
            let mut seen = std::collections::HashSet::new();
            for row in rows {
                let name = row.as_str().ok_or("Invalid pending layout removal.")?;
                let extra = name
                    .strip_prefix("Extra")
                    .and_then(|s| s.parse::<u32>().ok())
                    .is_some_and(|n| n > 0 && format!("Extra{n}") == name);
                if (!extra && name != "ImageObject0") || !seen.insert(name) {
                    return Err("Invalid pending layout removal.".into());
                }
                if layout.contains(name) {
                    pending_removals.push(name.to_owned());
                }
            }
        }
        let layout_value = layout.save_value();
        let layout_names = layout_value["objects"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|item| item["name"].as_str().map(str::to_owned));
        features.reserve_layout_names(layout_names.chain(pending_removals.iter().cloned()));
        let template = if let Some(document) = &native {
            features.reserve_native_names(&document.object_names);
            native_display_name(std::path::Path::new(template))
        } else if template == format!("builtin:{width}") {
            built_in_template(width as u8).ok_or("Built-in tape template is missing")?
        } else if template.starts_with("builtin:") {
            return Err("Invalid built-in template".into());
        } else {
            template.to_owned()
        };
        self.reset_document_views();
        self.text = text.to_owned();
        self.width_mm = width as u8;
        self.template_path = template;
        self.image_path = image.to_owned();
        self.native_template = native;
        self.threshold = threshold as u8;
        self.black_and_white = monochrome;
        self.bold = bold;
        self.italic = italic;
        self.underline = underline;
        self.font = font.into();
        self.align = align.into();
        self.features = features;
        self.layout = layout;
        self.guides = guides;
        self.known_features = self.features.names();
        self.known_image = !self.image_path.is_empty();
        self.removed_objects = pending_removals;
        if !self.features.is_empty() || self.layout.is_manual() {
            self.design_mode = false;
        }
        self.project_path = Some(path.to_owned());
        self.saved_disk_snapshot = Some(bytes);
        self.saved_key = self.document_key();
        Ok(())
    }

    pub(super) fn apply_native_label(
        &mut self,
        source: &std::path::Path,
        native: native_labels::NativeLabel,
    ) {
        self.reset_document_views();
        self.text = native.text.clone();
        self.width_mm = native.width;
        self.font = native.font.clone();
        self.bold = native.bold;
        self.italic = native.italic;
        self.underline = native.underline;
        self.align = native.align.clone();
        self.template_path = native_display_name(source);
        self.image_path.clear();
        self.features = features::Features::default();
        self.features.reserve_native_names(&native.object_names);
        self.native_template = Some(native);
        self.layout = layout_tools::LayoutState::default();
        self.guides = guides::Guides::default();
        self.known_features.clear();
        self.known_image = false;
        self.removed_objects.clear();
        self.design_mode = false;
        self.project_path = None;
        self.saved_disk_snapshot = None;
        self.saved_key = self.document_key();
        self.file_status = "DYMO label opened. Save as a .420p project or .dymo label; the original is unchanged until you choose to replace it.".into();
    }

    pub(super) fn start_label_conversion(&mut self, request: label_conversion::Request) {
        if self.conversion_receiver.is_some() {
            self.file_status = "A label conversion is already running.".into();
            return;
        }
        let (send, receive) = std::sync::mpsc::channel();
        self.conversion_receiver = Some(receive);
        self.file_status = if request.recycle_originals {
            "Converting labels locally… Only verified originals are eligible for recycling."
        } else {
            "Converting labels locally… Originals will be kept."
        }
        .into();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.label_converter.cancel = Some(cancel.clone());
        self.label_converter.status = "Finding matching labels…".into();
        self.label_converter.details.clear();
        std::thread::spawn(move || {
            label_conversion::run(
                request,
                &cancel,
                |event| {
                    let _ = send.send(event);
                },
                convert_label_file,
            );
        });
    }

    pub(super) fn poll_conversion(&mut self, ctx: &egui::Context) {
        while let Some(result) = self.conversion_receiver.as_ref().map(|receiver| receiver.try_recv()) {
            match result {
                Ok(label_conversion::Event::Progress { processed, total }) => {
                    self.label_converter.status = format!("Processed {processed} of {total} labels…")
                }
                Ok(label_conversion::Event::Finished(summary)) => {
                    self.label_converter.finish(summary);
                    self.file_status = self.label_converter.status.clone();
                    self.conversion_receiver = None;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.file_status = "Conversion stopped unexpectedly. Check the output folders and Recycle Bin before retrying.".into();
                    self.label_converter.status = self.file_status.clone();
                    self.label_converter.cancel = None;
                    self.conversion_receiver = None;
                    break;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    break;
                }
            }
        }
    }

    pub(super) fn poll_save(&mut self, ctx: &egui::Context) {
        if let Some(receiver) = &self.export_receiver {
            match receiver.try_recv() {
                Ok(result) => self.finish_label_write(result, ctx),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.file_status =
                        "Saving or exporting stopped unexpectedly. Check the destination before retrying."
                            .into();
                    self.export_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250))
                }
            }
        }
    }

    pub(super) fn opening_label(&mut self, ui: &mut egui::Ui) -> bool {
        if let Some(receiver) = &self.native_import_receiver {
            match receiver.try_recv() {
                Ok((path, Ok(native))) => {
                    self.native_import_receiver = None;
                    self.apply_native_label(&path, native);
                    recents::record(&path);
                    ui.ctx().data_mut(|data| {
                        data.remove::<egui::text_edit::TextEditState>(egui::Id::new("label-text-editor"))
                    });
                }
                Ok((_, Err(error))) => {
                    self.native_import_receiver = None;
                    self.file_status = format!("Could not open DYMO label: {error}");
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.native_import_receiver = None;
                    self.file_status = "The DYMO import worker stopped; the current label was kept.".into();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.spinner();
                    ui.label("Opening DYMO label…");
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                    return true;
                }
            }
        }
        false
    }

    pub(super) fn document_dialogs(&mut self, ui: &mut egui::Ui) {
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
                    Some(Ok(SaveState::Complete)) => {
                        if !self.file_status.starts_with("Saved, but ")
                            && let Some(action) = self.pending_document_action.take()
                        {
                            self.perform_document_action(action, ui.ctx());
                        }
                    }
                    Some(Err(error)) => self.file_status = error,
                    Some(Ok(SaveState::Pending)) | None => {}
                }
            } else if discard {
                if let Some(action) = self.pending_document_action.take() {
                    self.perform_document_action(action, ui.ctx());
                }
            } else if cancel {
                self.pending_document_action = None;
            }
        }
    }
}
