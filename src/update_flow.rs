use super::*;

impl LabelApp {
    pub(super) fn start_app_update_check(&mut self) {
        self.start_app_update_check_with(true, app_updates::check);
    }

    pub(super) fn start_startup_update_check(&mut self) {
        self.start_startup_update_check_with(app_updates::check);
    }

    pub(super) fn start_startup_update_check_with(
        &mut self,
        check: impl FnOnce(&str) -> Result<app_updates::Release, String> + Send + 'static,
    ) {
        if self.app_update_startup_checked {
            return;
        }
        self.app_update_startup_checked = true;
        if self.app_update_repository.trim().is_empty() {
            return;
        }
        self.start_app_update_check_with(false, check);
    }

    fn start_app_update_check_with(
        &mut self,
        save_repository: bool,
        check: impl FnOnce(&str) -> Result<app_updates::Release, String> + Send + 'static,
    ) {
        if self.app_update_receiver.is_some()
            || self.app_update_download.is_some()
            || self.app_update_restarting
        {
            return;
        }
        let repository = match app_updates::normalise_repository(&self.app_update_repository) {
            Ok(repository) => repository,
            Err(error) => {
                self.app_update_status = error;
                return;
            }
        };
        if save_repository && let Err(error) = app_updates::save_repository(&repository) {
            self.app_update_status = error;
            return;
        }
        if save_repository {
            self.app_update_dismissed_version = None;
        }
        self.update_flow = Default::default();
        self.app_update_repository = repository.clone();
        self.app_update_release = None;
        self.app_update_progress = None;
        self.app_update_status = "Checking the latest stable app release…".into();
        let (send, receive) = std::sync::mpsc::channel();
        self.app_update_receiver = Some(receive);
        std::thread::spawn(move || {
            let result = check(&repository);
            let _ = send.send((repository, result));
        });
    }

    pub(super) fn view_app_update(&mut self) {
        self.show_preferences = true;
        self.app_update_scroll_requested = true;
        self.app_update_dismissed_version =
            self.app_update_release.as_ref().map(|release| release.version.clone());
    }

    pub(super) fn app_updates_ui(&mut self, ui: &mut egui::Ui) {
        ui.strong("App updates");
        ui.label(format!("Installed app version: {}", env!("CARGO_PKG_VERSION")));
        ui.label("GitHub repository");
        let busy = self.app_update_receiver.is_some()
            || self.app_update_download.is_some()
            || self.app_update_restarting;
        if ui
            .add_enabled(
                !busy,
                egui::TextEdit::singleline(&mut self.app_update_repository)
                    .hint_text("owner/repository")
                    .char_limit(180)
                    .desired_width(400.0),
            )
            .changed()
        {
            self.app_update_release = None;
            self.app_update_prepared = None;
            self.app_update_dismissed_version = None;
            self.app_update_status = "Repository changed. Save it or check for an app update.".into();
        }
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy, egui::Button::new("Check app updates")).clicked() {
                self.start_app_update_check();
            }
            if ui.add_enabled(!busy, egui::Button::new("Save repository")).clicked() {
                self.app_update_status = match app_updates::save_repository(&self.app_update_repository) {
                    Ok(()) if self.app_update_repository.trim().is_empty() => {
                        "App update repository cleared.".into()
                    }
                    Ok(()) => "App update repository saved locally.".into(),
                    Err(error) => error,
                };
            }
        });
        ui.label(&self.app_update_status);
        if let Some(message) = &self.app_update_startup_message
            && message != &self.app_update_status
        {
            ui.label(message);
        }
        if self.app_update_download.is_some() {
            if let Some((received, total)) = self.app_update_progress.filter(|(_, total)| *total > 0) {
                ui.add(egui::ProgressBar::new((received as f64 / total as f64).clamp(0.0, 1.0) as f32).text(
                    format!("{:.1} / {:.1} MB", received as f64 / 1_048_576.0, total as f64 / 1_048_576.0),
                ));
            } else {
                ui.spinner();
            }
            if ui.button("Cancel download").clicked() {
                self.cancel_update_download();
            }
        }
        let mut download = false;
        if let Some(release) = &self.app_update_release {
            if release.newer && ui.add_enabled(!busy, egui::Button::new("What’s new")).clicked() {
                self.app_update_dismissed_version = None;
                self.update_flow = Default::default();
            }
            if release.newer
                && self
                    .app_update_prepared
                    .as_ref()
                    .is_none_or(|prepared| prepared.version != release.version)
            {
                let label = if self.app_update_prepared.is_some() {
                    "Download latest update"
                } else {
                    "Download update"
                };
                download =
                    ui.add_enabled(!busy && release.package.is_some(), egui::Button::new(label)).clicked();
                if release.package.is_none() {
                    ui.small("Automatic installation requires an official Windows release with verified package and checksum assets.");
                }
            }
            ui.hyperlink_to("Open release and downloads", &release.url);
            if !release.notes.is_empty() {
                ui.collapsing("Release notes", |ui| {
                    egui::ScrollArea::vertical().id_salt("app-release-notes").max_height(140.0).show(
                        ui,
                        |ui| {
                            ui.label(&release.notes);
                        },
                    );
                });
            }
        }
        if download {
            self.start_app_update_download();
        }
        if let Some(prepared) = &self.app_update_prepared {
            ui.label(format!("Version {} is downloaded and verified.", prepared.version));
            let ready = !busy && !self.update_printer_work_busy();
            if ui
                .add_enabled(ready, egui::Button::new("Restart and install"))
                .on_disabled_hover_text("Wait for printer operations and exports to finish.")
                .clicked()
            {
                self.request_document_action(PendingDocumentAction::InstallUpdate, ui.ctx());
            }
        }
        ui.small("Downloads are verified before installation. Save your work before restarting. The previous version is kept locally for recovery.");
    }

    pub(super) fn update_printer_work_busy(&self) -> bool {
        self.native_import_receiver.is_some()
            || self.conversion_receiver.is_some()
            || self.print_receiver.is_some()
            || self.export_receiver.is_some()
            || self.preview_receiver.is_some()
            || self.batch_preview_receiver.is_some()
            || self.status_receiver.is_some()
            || self.fonts_receiver.is_some()
    }

    pub(super) fn start_app_update_download(&mut self) {
        if self.app_update_download.is_some() || self.app_update_restarting {
            return;
        }
        let Some(package) = self
            .app_update_release
            .as_ref()
            .filter(|release| release.newer)
            .and_then(|release| release.package.clone())
        else {
            return;
        };
        let install = match update_package::install_directory() {
            Ok(path) => path,
            Err(error) => {
                self.app_update_status = error;
                return;
            }
        };
        let (send, receive) = std::sync::mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.app_update_cancel = Some(cancel.clone());
        self.app_update_download = Some(receive);
        self.app_update_progress = None;
        self.app_update_status = "Preparing the verified update download…".into();
        std::thread::spawn(move || {
            let result = update_package::prepare(&package, &install, &cancel, |message, done, total| {
                let _ = send.send(update_package::DownloadEvent::Progress(message, done, total));
            });
            let _ = send.send(update_package::DownloadEvent::Finished(result));
        });
    }

    pub(super) fn poll_app_update_download(&mut self, ctx: &egui::Context) {
        for _ in 0..64 {
            let Some(receiver) = &self.app_update_download else {
                break;
            };
            match receiver.try_recv() {
                Ok(update_package::DownloadEvent::Progress(message, done, total)) => {
                    if !self
                        .app_update_cancel
                        .as_ref()
                        .is_some_and(|cancel| cancel.load(std::sync::atomic::Ordering::Acquire))
                    {
                        self.app_update_status = message;
                    }
                    self.app_update_progress = Some((done, total));
                }
                Ok(update_package::DownloadEvent::Finished(result)) => {
                    let verified = result.is_ok()
                        && !self
                            .app_update_cancel
                            .as_ref()
                            .is_some_and(|flag| flag.load(std::sync::atomic::Ordering::Acquire));
                    match result {
                        // Publication is the worker's commit point. A later
                        // cancel click cannot undo an already verified stage.
                        Ok(prepared) => {
                            self.app_update_status =
                                "Update verified. Save your work, then restart to install it.".into();
                            self.app_update_prepared = Some(prepared);
                        }
                        Err(error) => self.app_update_status = error,
                    }
                    self.app_update_download = None;
                    self.app_update_cancel = None;
                    self.app_update_progress = None;
                    self.finish_dialog_download(verified, ctx);
                    if self.app_update_exit_after_download {
                        self.app_update_exit_after_download = false;
                        self.request_document_action(PendingDocumentAction::Exit, ctx);
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => break,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.app_update_download = None;
                    self.app_update_cancel = None;
                    self.app_update_progress = None;
                    self.app_update_status =
                        "The update download stopped unexpectedly. Nothing was installed.".into();
                    self.finish_dialog_download(false, ctx);
                    if self.app_update_exit_after_download {
                        self.app_update_exit_after_download = false;
                        self.request_document_action(PendingDocumentAction::Exit, ctx);
                    }
                }
            }
        }
        if self.app_update_download.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }
    }

    pub(super) fn poll_release_check(&mut self, ctx: &egui::Context) {
        if let Some(receiver) = &self.app_update_receiver {
            match receiver.try_recv() {
                Ok((repository, result)) => {
                    if app_updates::normalise_repository(&self.app_update_repository).ok().as_deref()
                        == Some(repository.as_str())
                    {
                        match result {
                            Ok(release) => {
                                self.app_update_status = if release.newer {
                                    format!("App update available: {}", release.version)
                                } else {
                                    format!(
                                        "No newer app release. Latest published version: {}",
                                        release.version
                                    )
                                };
                                self.app_update_release = Some(release);
                            }
                            Err(error) => {
                                self.app_update_status = error;
                                self.app_update_release = None;
                            }
                        }
                    }
                    self.app_update_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.app_update_status = "App update check stopped unexpectedly. Try again.".into();
                    self.app_update_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250))
                }
            }
        }
    }

    pub(super) fn update_in_progress(&mut self, ui: &mut egui::Ui) -> bool {
        // A verified, user-requested update can enter restart here. Do not
        // start another preview or printer check after the final busy check.
        self.poll_app_update_download(ui.ctx());
        if self.app_update_restarting {
            let received = self.app_update_install_receiver.as_ref().map(|receiver| receiver.try_recv());
            match received {
                Some(Ok(Ok(()))) => {
                    self.app_update_install_receiver = None;
                    self.allow_close = true;
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
                Some(Ok(Err(error))) => {
                    self.app_update_install_receiver = None;
                    self.app_update_restarting = false;
                    self.app_update_status = error;
                }
                Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                    self.app_update_install_receiver = None;
                    self.app_update_restarting = false;
                    self.app_update_status =
                        "The restart worker stopped. The current app has been kept open.".into();
                }
                _ => {}
            }
            if self.app_update_restarting {
                ui.heading("Installing app update");
                ui.label(&self.app_update_status);
                ui.spinner();
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
                return true;
            }
            self.show_preferences = true;
            self.app_update_scroll_requested = true;
        }
        false
    }
}
