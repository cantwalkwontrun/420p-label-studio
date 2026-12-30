use super::*;

impl LabelApp {
    pub(super) fn poll_printer(&mut self, ctx: &egui::Context) {
        if self.app_update_restarting || self.allow_close {
            return;
        }
        if let Some(tray) = &mut self.tray {
            tray.expire_status();
        }
        if let Some(receiver) = &self.status_receiver {
            match receiver.try_recv() {
                Ok(result) => {
                    self.apply_device_status(result);
                    self.status_receiver = None;
                    self.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(15);
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.apply_device_status(Err("Printer check failed.".into()));
                    self.status_receiver = None;
                    self.next_status_check = std::time::Instant::now() + std::time::Duration::from_secs(15);
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(300))
                }
            }
        }
        if self.status_receiver.is_none()
            && self.print_receiver.is_none()
            && std::time::Instant::now() >= self.next_status_check
        {
            self.start_status_check();
            ctx.request_repaint_after(std::time::Duration::from_millis(300));
        } else if self.status_receiver.is_none() && self.print_receiver.is_none() {
            ctx.request_repaint_after(
                self.next_status_check.saturating_duration_since(std::time::Instant::now()),
            );
        }
    }

    pub(super) fn start_status_check(&mut self) {
        if self.status_receiver.is_some() || self.print_receiver.is_some() {
            return;
        }
        let (send, receive) = std::sync::mpsc::channel();
        self.status_receiver = Some(receive);
        std::thread::spawn(move || {
            let _ = send.send(dymo_service::status());
        });
    }

    pub(super) fn apply_device_status(&mut self, result: Result<sdk::DeviceStatus, String>) {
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
        if let Some(tray) = &mut self.tray {
            tray.set_status(self.device_status.as_ref());
        }
    }

    pub(super) fn device_status_ui(&self, ui: &mut egui::Ui, expanded: bool) {
        if self.connected != Some(true) {
            if expanded {
                ui.label("Connect the 420P to read battery and cassette details.");
            }
            return;
        }
        let Some(status) = &self.device_status else {
            return;
        };
        if !status.available {
            ui.label(
                status
                    .message
                    .as_deref()
                    .unwrap_or("Printer details are unavailable. Try refreshing the connection."),
            );
            return;
        }
        ui.horizontal_wrapped(|ui| {
            ui.label("Battery");
            if let Some(percent) = status.battery_percent {
                ui.add(
                    egui::ProgressBar::new(f32::from(percent) / 100.0)
                        .desired_width(90.0)
                        .text(format!("{percent}%")),
                );
            } else {
                ui.label("Unavailable");
            }
            match status.charging {
                Some(true) => {
                    ui.label("Charging");
                }
                Some(false) => {
                    ui.label("Not charging");
                }
                None => {
                    ui.label("Charging status unavailable");
                }
            }
            if let Some(width) = status.tape_width_mm {
                ui.label(format!("Detected tape: {}", tape_width_label(width)));
            }
        });
        for issue in &status.issues {
            ui.colored_label(ui.visuals().warn_fg_color, issue);
        }
        if let Some(width) = status.tape_width_mm.filter(|width| *width != self.width_mm) {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                format!("Detected {width} mm tape; {} mm is selected for this label.", self.width_mm),
            );
        }
        if let Some(time) = self.device_status_time
            && (expanded || time.elapsed() > std::time::Duration::from_secs(60))
        {
            ui.small(format!("Last status read {} seconds ago.", time.elapsed().as_secs()));
        }
    }

    fn has_print_content(&self) -> bool {
        if self.preview_image.is_some() && self.preview_key.as_ref() == Some(&self.key()) {
            return self.preview_has_ink;
        }
        !self.text.trim().is_empty() || !self.image_path.trim().is_empty() || !self.features.is_empty()
    }

    pub(super) fn device_print_block(&self) -> Option<&sdk::PrintBlock> {
        self.device_status.as_ref()?.print_block.as_ref()
    }

    pub(super) fn can_print(&self) -> bool {
        self.native_import_receiver.is_none()
            && self.has_print_content()
            && self.preview_print_issue.is_none()
            && self.device_print_block().is_none()
            && self.connected == Some(true)
            && self.preview_key.as_ref() == Some(&self.key())
            && self.preview_receiver.is_none()
            && self.print_receiver.is_none()
            && !self.canvas.is_dragging()
            && self.preview_snapshot.is_some()
            && self.preview_objects.is_some()
            && ((self.features.is_empty() && !self.layout.is_manual()) || !self.design_mode)
    }

    pub(super) fn queue_print(&mut self) {
        if !self.can_print() {
            return;
        }
        let objects = match self.preview_objects.clone() {
            Some(objects) => objects,
            None => {
                self.print_status = "Check the additional objects before printing.".into();
                return;
            }
        };
        let snapshot = self.preview_snapshot.clone().expect("print requires a current preview snapshot");
        if self.features.has_counter() && self.copies > 1 {
            match sequence::plan(&objects, self.copies) {
                Ok(plan) => {
                    let jobs = plan
                        .labels
                        .into_iter()
                        .map(|objects| batch::Job { text: self.text.clone(), objects })
                        .collect();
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
        std::thread::spawn(move || {
            let _ = send.send(PrintEvent::Single(sdk::print_snapshot(&snapshot, text, copies, objects)));
        });
    }

    fn start_batch_jobs(&mut self, jobs: Vec<batch::Job>, snapshot: std::sync::Arc<sdk::PrintSnapshot>) {
        if jobs.is_empty() || jobs.len() > batch::MAX_JOBS {
            self.print_status = "Choose between 1 and 100 labels.".into();
            return;
        }
        if self.print_receiver.is_some() {
            self.print_status = "A print job is already running.".into();
            return;
        }
        let (send, receive) = std::sync::mpsc::channel();
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.print_cancel = Some(cancel.clone());
        self.print_receiver = Some(receive);
        self.print_status = format!("Checking {} labels before printing…", jobs.len());
        std::thread::spawn(move || {
            let mut counter_history = batch::CounterHistory::default();
            let result = batch::run(
                &jobs,
                &cancel,
                |job| {
                    let preview =
                        sdk::preview_snapshot(snapshot.clone(), job.text.clone(), job.objects.clone())?;
                    preview.check_printable()?;
                    counter_history.check(job, &preview.counter_marks)
                },
                |job, _| sdk::print_snapshot(&snapshot, job.text.clone(), 1, job.objects.clone()),
                |progress| {
                    let _ = send.send(PrintEvent::Progress(progress));
                },
            );
            let _ = send.send(PrintEvent::BatchDone(result));
        });
    }

    pub(super) fn prepared_batch_jobs(&self) -> Result<Vec<batch::Job>, String> {
        self.batch_jobs_for(0..self.prepared_batch.len())
    }

    pub(super) fn batch_jobs_for(&self, rows: std::ops::Range<usize>) -> Result<Vec<batch::Job>, String> {
        let count = self.prepared_batch.len();
        if !(1..=batch::MAX_JOBS).contains(&count) {
            return Err("Choose between 1 and 100 rows.".into());
        }
        let selected = self.prepared_batch.get(rows.clone()).ok_or("Select a batch row.")?;
        let objects = self.preview_objects.as_ref().ok_or("Generate the current label preview first.")?;
        let each = if self.features.has_counter() {
            sequence::plan_range(objects, count as u16, rows.start as u16..rows.end as u16)?.labels
        } else {
            vec![objects.clone(); selected.len()]
        };
        let prefix = self.text.chars().count() + usize::from(!self.text.is_empty());
        if let Some(index) = self.prepared_batch.iter().position(|row| prefix + row.chars().count() > 500) {
            return Err(format!("Row {} would exceed the 500-character limit.", index + 1));
        }
        Ok(selected
            .iter()
            .zip(each)
            .map(|(row, objects)| {
                let text = if self.text.is_empty() { row.clone() } else { format!("{}\n{row}", self.text) };
                batch::Job { text, objects }
            })
            .collect())
    }

    pub(super) fn invalidate_batch_preview(&mut self) {
        self.preview_generation = self.preview_generation.wrapping_add(1);
        self.batch_preview_receiver = None;
        self.batch_preview_key = None;
        self.batch_preview_texture = None;
        if !self.prepared_batch.is_empty() {
            self.batch_status = "Preview the selected row again to check the updated label.".into();
        }
    }

    pub(super) fn batch_key(&self) -> String {
        format!(
            "{:?}",
            (
                self.preview_generation,
                self.key(),
                self.batch_selected,
                self.prepared_batch.get(self.batch_selected)
            )
        )
    }

    pub(super) fn preview_batch_row(&mut self) {
        if self.preview_receiver.is_some() || self.preview_key.as_ref() != Some(&self.key()) {
            self.batch_status = "Wait for the current label preview before previewing a batch row.".into();
            return;
        }
        let Some(snapshot) = self.preview_snapshot.clone() else {
            self.batch_status = "Generate the current label preview first.".into();
            return;
        };
        let job = match self
            .batch_jobs_for(self.batch_selected..self.batch_selected.saturating_add(1))
            .and_then(|mut jobs| jobs.pop().ok_or("Select a batch row.".into()))
        {
            Ok(job) => job,
            Err(error) => {
                self.batch_status = error;
                return;
            }
        };
        let key = self.batch_key();
        let (send, receive) = std::sync::mpsc::channel();
        self.batch_preview_key = None;
        self.batch_preview_texture = None;
        self.batch_preview_receiver = Some(receive);
        self.batch_status = "Generating row preview…".into();
        std::thread::spawn(move || {
            let _ = send.send((key, sdk::preview_snapshot(snapshot, job.text, job.objects)));
        });
    }

    pub(super) fn batch_ready(&self) -> bool {
        self.native_import_receiver.is_none()
            && self.connected == Some(true)
            && self.device_print_block().is_none()
            && self.print_receiver.is_none()
            && !self.canvas.is_dragging()
            && self.preview_key.as_ref() == Some(&self.key())
            && self.batch_preview_key.as_ref() == Some(&self.batch_key())
    }

    pub(super) fn queue_prepared_batch(&mut self) {
        if !self.batch_ready() {
            self.batch_status = "Connect the 420P and preview the selected row before printing.".into();
            return;
        }
        let Some(snapshot) = self.preview_snapshot.clone() else {
            self.batch_status = "Generate the label preview first.".into();
            return;
        };
        match self.prepared_batch_jobs() {
            Ok(jobs) => {
                self.batch_status = "Checking every row before printing.".into();
                self.printing_batch_key = Some(self.batch_key());
                self.start_batch_jobs(jobs, snapshot);
            }
            Err(error) => self.batch_status = error,
        }
    }

    fn finish_batch_print(&mut self) {
        self.print_receiver = None;
        self.print_cancel = None;
        if self.printing_batch_key.take().is_some_and(|key| key == self.batch_key()) {
            self.batch_status.clone_from(&self.print_status);
        }
    }

    pub(super) fn poll_print(&mut self, ctx: &egui::Context) {
        while let Some(receiver) = &self.print_receiver {
            match receiver.try_recv() {
                Ok(PrintEvent::Single(Ok(()))) => {
                    self.print_status = "Print job accepted by DYMO.".into();
                    self.print_receiver = None;
                }
                Ok(PrintEvent::Single(Err(error))) => {
                    self.print_status = error;
                    self.print_receiver = None;
                }
                Ok(PrintEvent::Progress(progress)) => {
                    self.print_status = match progress.phase {
                        batch::Phase::Preflight => format!(
                            "Checking label {} of {} before printing…",
                            progress.completed, progress.total
                        ),
                        batch::Phase::Submit => format!(
                            "{} of {} label jobs accepted by DYMO…",
                            progress.accepted, progress.total
                        ),
                    };
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
                Ok(PrintEvent::BatchDone(outcome)) => {
                    self.print_status = match outcome {
                        batch::Outcome::Completed { accepted } => {
                            format!("{accepted} label jobs accepted by DYMO.")
                        }
                        batch::Outcome::Cancelled { accepted, .. } => {
                            format!("Cancelled; {accepted} label jobs were accepted by DYMO.")
                        }
                        batch::Outcome::InvalidInput(error) => error,
                        batch::Outcome::PreflightFailed { label, reason } => {
                            format!("Label {label} could not be checked: {reason}. No labels were sent.")
                        }
                        batch::Outcome::SubmitFailed { label, accepted, reason, .. } => format!(
                            "Stopped at label {label}; {accepted} earlier jobs were accepted. The last job may have been submitted; check the queue before retrying. {reason}"
                        ),
                    };
                    self.finish_batch_print();
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.print_status =
                        "Print worker stopped unexpectedly. Check the print queue before retrying.".into();
                    self.finish_batch_print();
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                    break;
                }
            }
        }
    }

    pub(super) fn poll_batch_preview(&mut self, ctx: &egui::Context) {
        if let Some(receiver) = &self.batch_preview_receiver {
            match receiver.try_recv() {
                Ok((key, Ok(preview))) => {
                    if key == self.batch_key() {
                        let printable = preview.check_printable();
                        let image = preview.image;
                        let pixels = egui::ColorImage::from_rgba_unmultiplied(
                            [image.width() as usize, image.height() as usize],
                            image.as_raw(),
                        );
                        self.batch_preview_texture =
                            Some(ctx.load_texture("batch-preview", pixels, egui::TextureOptions::NEAREST));
                        match printable {
                            Ok(()) => {
                                self.batch_preview_key = Some(key);
                                self.batch_status = "Row rendered by DYMO. Every batch row will be checked before any are sent.".into();
                            }
                            Err(issue) => {
                                self.batch_preview_key = None;
                                self.batch_status = issue;
                            }
                        }
                    } else if !self.prepared_batch.is_empty() {
                        self.batch_status = "The label or selected row changed; preview it again.".into();
                    }
                    self.batch_preview_receiver = None;
                }
                Ok((key, Err(error))) => {
                    if key == self.batch_key() {
                        self.batch_status = error;
                    }
                    self.batch_preview_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.batch_status = "Row preview stopped unexpectedly.".into();
                    self.batch_preview_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250))
                }
            }
        }
    }

    pub(super) fn print_controls(&mut self, ui: &mut egui::Ui) {
        ui.add_space(3.0);
        let has_content = self.has_print_content();
        let can_print = self.can_print();
        let button_colour =
            if can_print { Color32::from_rgb(35, 130, 78) } else { ui.visuals().widgets.inactive.bg_fill };
        let icon_colour = if can_print { Color32::WHITE } else { ui.visuals().text_color() };
        let print_button = ui
            .horizontal_wrapped(|ui| {
                ui.set_row_height(38.0);
                ui.label("Copies");
                ui.add(egui::DragValue::new(&mut self.copies).range(1..=100));
                ui.add_space(4.0);
                let button = ui.add_enabled(
                    can_print,
                    egui::Button::new(RichText::new("        Print label").strong().color(icon_colour))
                        .fill(button_colour)
                        .min_size(Vec2::new(138.0, 38.0)),
                );
                let hint_width = ui.available_size_before_wrap().x.max(80.0);
                ui.allocate_ui_with_layout(
                    Vec2::new(hint_width, 38.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                        if let Some(issue) = self
                            .preview_print_issue
                            .as_ref()
                            .filter(|_| self.preview_key.as_ref() == Some(&self.key()))
                        {
                            ui.label(issue);
                        } else if !has_content
                            && self.preview_image.is_some()
                            && self.preview_key.as_ref() == Some(&self.key())
                        {
                            ui.label("The preview contains no printable ink.");
                        } else if !has_content {
                            ui.label("Add text or an image before printing.");
                        } else if let Some(block) = self.device_print_block() {
                            ui.label(block.message());
                        } else if self.connected != Some(true) {
                            ui.label("Connect the 420P.");
                        } else if (!self.features.is_empty() || self.layout.is_manual()) && self.design_mode {
                            ui.label("Select DYMO print preview to check the objects before printing.");
                        } else if !can_print {
                            ui.label("Generate a current preview before printing.");
                        }
                    },
                );
                button
            })
            .inner;
        #[cfg(test)]
        ui.ctx().data_mut(|data| data.insert_temp(egui::Id::new("test-print-rect"), print_button.rect));
        let icon_origin = print_button.rect.left_center() + Vec2::new(12.0, -10.0);
        let stroke = egui::Stroke::new(1.5, icon_colour);
        let printer_body =
            egui::Rect::from_min_size(icon_origin + Vec2::new(0.0, 6.0), Vec2::new(20.0, 11.0));
        let top_sheet = egui::Rect::from_min_size(icon_origin + Vec2::new(4.0, 0.0), Vec2::new(12.0, 8.0));
        let bottom_sheet =
            egui::Rect::from_min_size(icon_origin + Vec2::new(4.0, 12.0), Vec2::new(12.0, 8.0));
        ui.painter().rect_stroke(top_sheet, 0.0, stroke, egui::StrokeKind::Inside);
        ui.painter().rect_stroke(printer_body, 2.0, stroke, egui::StrokeKind::Inside);
        ui.painter().rect_filled(bottom_sheet, 0.0, button_colour);
        ui.painter().rect_stroke(bottom_sheet, 0.0, stroke, egui::StrokeKind::Inside);
        ui.painter()
            .line_segment([icon_origin + Vec2::new(7.0, 15.0), icon_origin + Vec2::new(13.0, 15.0)], stroke);
        if print_button.clicked() {
            self.queue_print();
        }
        if !self.print_status.is_empty() {
            ui.label(RichText::new(&self.print_status).strong());
        }
        if let Some(cancel) = &self.print_cancel
            && ui.button("Cancel remaining labels").clicked()
        {
            cancel.store(true, std::sync::atomic::Ordering::Release);
        }
    }
}
