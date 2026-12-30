use super::*;

impl LabelApp {
    pub(super) fn settings_windows(&mut self, ui: &mut egui::Ui) {
        if self.show_about {
            egui::Window::new(format!("About {}", branding::APP_NAME)).open(&mut self.show_about).show(
                ui.ctx(),
                |ui| {
                    ui.horizontal(|ui| {
                        studio_icon::show(ui, 50.0);
                        ui.vertical(|ui| {
                            ui.strong(branding::APP_NAME);
                            ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                        });
                    });
                    ui.small("Copyright (c) 2026 dymo-420p-rust contributors.");
                    ui.label("Uses the bundled DYMO Connect SDK and the Windows printer driver.");
                },
            );
        }
        if self.show_preferences {
            let mut settings_open = self.show_preferences;
            if let Some(worker) = &self.association_worker {
                match worker.try_recv() {
                    Ok(result) => {
                        self.settings_message = result.unwrap_or_else(|error| error);
                        self.association_worker = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        self.settings_message = "File registration stopped unexpectedly.".into();
                        self.association_worker = None;
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(100))
                    }
                }
            }
            if self.model_picture.is_none()
                && let Ok(image) = image::load_from_memory(include_bytes!("../assets/printer-420p-v6.png"))
            {
                let image = image.to_rgba8();
                let pixels = egui::ColorImage::from_rgba_unmultiplied(
                    [image.width() as usize, image.height() as usize],
                    image.as_raw(),
                );
                self.model_picture =
                    Some(ui.ctx().load_texture("settings-420p", pixels, egui::TextureOptions::LINEAR));
            }
            egui::Window::new("Settings")
                .open(&mut settings_open)
                .default_width(540.0)
                .min_width(500.0)
                .max_height(620.0)
                .vscroll(true)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        if let Some(picture) = &self.model_picture {
                            let size = picture.size_vec2();
                            let scale = (200.0 / size.x).min(220.0 / size.y);
                            ui.add(egui::Image::new((picture.id(), size * scale)))
                                .on_hover_text("DYMO LabelManager 420P");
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
                    let mut selected = false;
                    ui.horizontal_wrapped(|ui| {
                        for option in appearance::Appearance::OPTIONS {
                            selected |=
                                ui.selectable_value(&mut self.appearance, option, option.name()).clicked();
                        }
                    });
                    if selected {
                        self.appearance.apply(ui.ctx());
                        self.settings_message = match appearance::save(self.appearance) {
                            Ok(()) => String::new(),
                            Err(error) => format!("Theme applied for this session. Could not save: {error}"),
                        };
                    }
                    if ui
                        .add_enabled(
                            self.association_worker.is_none(),
                            egui::Button::new("Register .420p files with Windows"),
                        )
                        .clicked()
                    {
                        self.settings_message = "Registering .420p files…".into();
                        let (send, receive) = std::sync::mpsc::channel();
                        self.association_worker = Some(receive);
                        std::thread::spawn(move || {
                            let _ = send.send(file_association::register());
                        });
                        ui.ctx().request_repaint();
                    }
                    if !self.settings_message.is_empty() {
                        ui.label(&self.settings_message);
                    }
                    ui.separator();
                    ui.strong("Print settings");
                    ui.horizontal(|ui| {
                        ui.label("Copies");
                        ui.add(egui::DragValue::new(&mut self.copies).range(1..=100));
                    });
                    ui.add_enabled(false, egui::Button::new("Mirror, collate, auto-cut and print quality"))
                        .on_disabled_hover_text("These settings have not been verified for the 420P.");
                    ui.separator();
                    ui.checkbox(&mut self.show_rulers, "Show rulers");
                    ui.horizontal(|ui| {
                        ui.label("Units");
                        ui.selectable_value(&mut self.metric_units, true, "Metric");
                        ui.selectable_value(&mut self.metric_units, false, "Inches");
                    });
                    ui.separator();
                    if self.app_update_scroll_requested {
                        ui.scroll_to_cursor(Some(egui::Align::Min));
                        self.app_update_scroll_requested = false;
                    }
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
    }

    pub(super) fn data_windows(&mut self, ui: &mut egui::Ui) {
        if let Some(request) = self.label_converter.show(ui.ctx(), self.conversion_receiver.is_some()) {
            self.start_label_conversion(request);
        }
        if let Some(action) = self.data_tools.show(ui.ctx()) {
            match action {
                data_tools::DataAction::AppendText(value) => {
                    let separator = if self.text.is_empty() { "" } else { "\n" };
                    if self.text.chars().count() + separator.chars().count() + value.chars().count() > 500 {
                        self.file_status =
                            "The combined label would exceed 500 characters; nothing was added.".into();
                    } else {
                        self.text.push_str(separator);
                        self.text.push_str(&value);
                        self.file_status = "Text added to the label.".into();
                    }
                }
                data_tools::DataAction::PrepareBatch(rows) => {
                    let prefix = self.text.chars().count() + usize::from(!self.text.is_empty());
                    if rows.len() > batch::MAX_JOBS {
                        self.file_status = "Choose at most 100 rows per batch.".into();
                    } else if rows.iter().any(|row| prefix + row.chars().count() > 500) {
                        self.file_status = "A row would make the label longer than 500 characters; the batch was not changed.".into();
                    } else {
                        self.prepared_batch = rows;
                        self.show_batch = true;
                        self.batch_selected = 0;
                        self.batch_preview_key = None;
                        self.batch_preview_texture = None;
                        self.batch_preview_receiver = None;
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
                    ui.horizontal(|ui| {
                        ui.label("Review row");
                        ui.add(egui::DragValue::new(&mut row).range(1..=self.prepared_batch.len()));
                    });
                    self.batch_selected = row - 1;
                    let preview_is_current = self.batch_preview_key.as_ref() == Some(&self.batch_key());
                    egui::ScrollArea::vertical().max_height(90.0).show(ui, |ui| {
                        ui.label(&self.prepared_batch[self.batch_selected]);
                    });
                    preview = ui
                        .add_enabled(
                            self.batch_preview_receiver.is_none(),
                            egui::Button::new("Preview selected row"),
                        )
                        .clicked();
                    if preview_is_current && let Some(image) = &self.batch_preview_texture {
                        egui::ScrollArea::horizontal().show(ui, |ui| {
                            ui.add(egui::Image::new(image).fit_to_exact_size(image.size_vec2() * 2.0));
                        });
                    }
                    let ready = self.batch_ready();
                    print = ui
                        .add_enabled(ready, egui::Button::new("Print batch"))
                        .on_disabled_hover_text("Connect the 420P and preview the selected row first.")
                        .clicked();
                }
                ui.label(&self.batch_status);
                if self.print_receiver.is_some() {
                    ui.label(&self.print_status);
                }
                if let Some(cancel) = &self.print_cancel
                    && ui.button("Cancel remaining labels").clicked()
                {
                    cancel.store(true, std::sync::atomic::Ordering::Release);
                }
            });
            self.show_batch = open;
            if preview {
                self.preview_batch_row();
            }
            if print {
                self.queue_prepared_batch();
            }
        }
    }

    pub(super) fn layout_windows(&mut self, ui: &mut egui::Ui) {
        if self.show_layout {
            let mut open = self.show_layout;
            let snapshot = if self.preview_key.as_ref() == Some(&self.key()) {
                self.all_layouts.as_ref().map(|geometry| &geometry.snapshot)
            } else {
                None
            };
            egui::Window::new("Object layout").open(&mut open).default_width(400.0).show(ui.ctx(), |ui| {
                self.layout.ui(ui, snapshot);
                if self.layout.is_manual()
                    && let Some(items) = snapshot.and_then(|value| value.as_array())
                {
                    ui.separator();
                    ui.label("DYMO resolved positions after preview (mm):");
                    for item in items {
                        if let (Some(name), Some(x), Some(y), Some(width), Some(height)) = (
                            item["Name"].as_str(),
                            item["Xmm"].as_f64(),
                            item["Ymm"].as_f64(),
                            item["WidthMm"].as_f64(),
                            item["HeightMm"].as_f64(),
                        ) {
                            ui.label(format!("{name}: x {x:.1}, y {y:.1}, {width:.1} × {height:.1}"));
                        }
                    }
                }
            });
            self.show_layout = open;
            if self.layout.is_manual() {
                self.design_mode = false;
            }
        }
        if self.show_guides {
            let mut open = self.show_guides;
            let dimensions =
                if self.preview_key.as_ref() == Some(&self.key()) { self.printable_dimensions } else { None };
            egui::Window::new("Guides").open(&mut open).default_width(400.0).show(ui.ctx(), |ui| {
                self.guides.ui(ui, dimensions);
            });
            self.show_guides = open;
        }
    }
}
