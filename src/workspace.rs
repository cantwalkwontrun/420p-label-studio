use super::*;

impl LabelApp {
    pub(super) fn header_ui(&mut self, ui: &mut egui::Ui) {
        let toolbar_state = self.toolbar_state(ui.ctx());
        if let Some(action) = toolbar::menu_bar(ui, &toolbar_state) {
            self.toolbar_action(action, ui.ctx());
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            let compact = ui.available_width() < 800.0;
            if compact {
                ui.spacing_mut().item_spacing.x = 5.0;
            }
            studio_icon::show(ui, if compact { 26.0 } else { 34.0 });
            ui.heading(RichText::new(branding::APP_NAME).size(if compact { 20.0 } else { 23.0 }).strong());
            ui.add_space(6.0);
            egui::Frame::new()
                .fill(ui.visuals().faint_bg_color)
                .corner_radius(15)
                .inner_margin(egui::Margin::symmetric(10, 5))
                .show(ui, |ui| {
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
                })
                .response
                .on_hover_ui(|ui| self.device_status_ui(ui, true));
            if ui
                .add_enabled(
                    self.status_receiver.is_none() && self.print_receiver.is_none(),
                    egui::Button::new("Refresh").frame_when_inactive(false),
                )
                .on_hover_text("Read the printer connection, battery and cassette status")
                .clicked()
            {
                self.service_status = "Checking…".into();
                self.start_status_check();
                ui.ctx().request_repaint();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if self.tray.is_some() && ui.button("Minimise to tray").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Visible(false));
                }
                if ui.add_enabled(toolbar_state.can_save, egui::Button::new("Save as…")).clicked() {
                    self.save_label_command(true);
                }
                if ui.button("Open…").clicked()
                    && let Some(path) = open_label_dialog().pick_file()
                {
                    self.request_document_action(PendingDocumentAction::Open(path), ui.ctx());
                }
            });
        });
        if !self.file_status.is_empty() {
            ui.label(&self.file_status);
        }
        if let Some(error) = &self.tray_error {
            ui.label(format!("Notification area unavailable: {error}"));
        }
        self.device_status_ui(ui, false);
        ui.add_space(6.0);
    }

    pub(super) fn sidebar_ui(&mut self, ui: &mut egui::Ui, sidebar_width: f32) {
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
                if ui.add_enabled(!self.layout.is_locked() || !self.image_path.is_empty(), egui::Button::new("Choose…")).clicked() { self.toolbar_action(toolbar::Action::Image, ui.ctx()); }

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
    }

    pub(super) fn editor_ui(&mut self, ui: &mut egui::Ui) {
        appearance::panel(ui, 12).show(ui, |ui| {
            formatting_controls(
                ui,
                &mut self.bold,
                &mut self.italic,
                &mut self.underline,
                &mut self.font,
                &self.fonts,
                &mut self.align,
            );
            ui.add_space(2.0);
            egui::Frame::new()
                .fill(Color32::WHITE)
                .corner_radius(5)
                .stroke(egui::Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color))
                .inner_margin(8)
                .show(ui, |ui| {
                    ui.visuals_mut().override_text_color = Some(Color32::BLACK);
                    ui.visuals_mut().text_cursor.stroke = egui::Stroke::new(2.0, Color32::BLACK);
                    let text_id = egui::Id::new("label-text-editor");
                    let previous_selection = egui::text_edit::TextEditState::load(ui.ctx(), text_id)
                        .and_then(|state| state.cursor.char_range())
                        .filter(|range| !range.is_empty());
                    if ui.input(|input| input.pointer.button_pressed(egui::PointerButton::Secondary)) {
                        self.right_click_selection = previous_selection;
                    }
                    let response = ui.add_sized(
                        [ui.available_width(), 64.0],
                        egui::TextEdit::multiline(&mut self.text)
                            .id(text_id)
                            .desired_rows(2)
                            .hint_text(RichText::new("Type your label here").color(Color32::from_gray(99)))
                            .font(egui::FontId::proportional(20.0))
                            .horizontal_align(match self.align.as_str() {
                                "Left" => egui::Align::Min,
                                "Right" => egui::Align::Max,
                                _ => egui::Align::Center,
                            })
                            .vertical_align(egui::Align::Center)
                            .frame(egui::Frame::NONE)
                            .char_limit(500),
                    );
                    if response.secondary_clicked()
                        && let (Some(selection), Some(mut state)) = (
                            self.right_click_selection.take(),
                            egui::text_edit::TextEditState::load(ui.ctx(), text_id),
                        )
                    {
                        state.cursor.set_char_range(Some(selection));
                        state.store(ui.ctx(), text_id);
                    }
                    self.text_context_menu(&response);
                });
        });
        ui.add_space(1.0);
    }

    pub(super) fn preview_ui(&mut self, ui: &mut egui::Ui) {
        appearance::panel(ui, 12).show(ui, |ui| {
            let source_size =
                self.preview_image.as_ref().map(|image| image.size_vec2()).unwrap_or(Vec2::new(169.0, 38.0));
            let margin = if self.show_rulers && self.preview_dimensions.is_some() {
                Vec2::new(36.0, 22.0)
            } else {
                Vec2::ZERO
            };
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
                ui.selectable_value(
                    &mut self.design_mode,
                    true,
                    if compact { "Design" } else { "Smooth design" },
                )
                .on_hover_text("Smooth design at high resolution");
                ui.selectable_value(
                    &mut self.design_mode,
                    false,
                    if compact { "Print preview" } else { "DYMO print preview" },
                )
                .on_hover_text("Preview at DYMO printer resolution");
                let space = ui.available_size_before_wrap().x - 4.0 * 38.0 - 16.0;
                if space > 0.0 {
                    ui.add_space(space);
                }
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
                if data.get_temp(view_id) == Some(view) {
                    return false;
                }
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
                let mut scroll = egui::ScrollArea::horizontal()
                    .id_salt("label-preview-scroll")
                    .max_width(available_width)
                    .auto_shrink([false, true])
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
                if recentre {
                    scroll = scroll
                        .horizontal_scroll_offset(((size.x + margin.x - available_width) / 2.0).max(0.0));
                }
                scroll.show(ui, |ui| {
                    let (space, _) = ui.allocate_exact_size(
                        Vec2::new(available_width.max(size.x + margin.x), size.y + margin.y),
                        egui::Sense::hover(),
                    );
                    let outer_rect = egui::Rect::from_center_size(space.center(), size + margin);
                    let preview_response =
                        ui.interact(outer_rect, ui.id().with("label-surface"), egui::Sense::click_and_drag());
                    let rect = egui::Rect::from_min_size(outer_rect.min + margin, size);
                    #[cfg(test)]
                    ui.ctx()
                        .data_mut(|data| data.insert_temp(egui::Id::new("test-label-preview-rect"), rect));
                    if self.show_rulers
                        && let Some((length, width)) = self.preview_dimensions
                    {
                        draw_rulers(ui, rect, length, width, self.metric_units);
                    }
                    self.preview_context_menu(&preview_response, rect);
                    if self.design_mode
                        && let Some(image) = &self.highres_design
                    {
                        ui.painter().image(
                            image.id(),
                            rect,
                            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else if self.design_mode && self.native_template.is_none() && !self.uses_sdk_geometry()
                    {
                        let painter = ui.painter().with_clip_rect(rect);
                        painter.rect_filled(rect, 0.0, self.preview_paper);
                        let padding = (rect.height() * 0.12).max(3.0);
                        let mut text_rect = rect.shrink(padding);

                        if let Some(image) =
                            self.design_image.as_ref().filter(|_| self.image_key() == self.design_image_key)
                        {
                            let extent =
                                (rect.height() - 2.0 * padding).max(1.0).min(text_rect.width() * 0.45);
                            let source = image.size_vec2();
                            let factor = (extent / source.x).min(extent / source.y);
                            let image_size = source * factor;
                            let image_rect = egui::Rect::from_min_size(
                                egui::pos2(text_rect.left(), rect.center().y - image_size.y / 2.0),
                                image_size,
                            );
                            painter.image(
                                image.id(),
                                image_rect,
                                egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                                Color32::WHITE,
                            );
                            text_rect.min.x = (image_rect.right() + padding).min(text_rect.right());
                        }
                        if !self.text.is_empty() && text_rect.is_positive() {
                            let mut font_size = (rect.height() * 0.48).max(6.0);
                            let galley = loop {
                                let mut job = egui::text::LayoutJob::default();
                                job.wrap.max_width = text_rect.width().max(1.0);
                                job.append(
                                    &self.text,
                                    0.0,
                                    egui::TextFormat {
                                        font_id: egui::FontId::proportional(font_size),
                                        color: Color32::BLACK,
                                        italics: self.italic,
                                        underline: if self.underline {
                                            egui::Stroke::new(1.0, Color32::BLACK)
                                        } else {
                                            egui::Stroke::NONE
                                        },
                                        ..Default::default()
                                    },
                                );
                                let galley = painter.layout_job(job);
                                if galley.size().y <= text_rect.height() || font_size <= 6.0 {
                                    break galley;
                                }
                                font_size = (font_size * 0.8).max(6.0);
                            };
                            let x = match self.align.as_str() {
                                "Left" => text_rect.left(),
                                "Right" => text_rect.right() - galley.size().x,
                                _ => text_rect.center().x - galley.size().x / 2.0,
                            };
                            let pos = egui::pos2(x, text_rect.center().y - galley.size().y / 2.0);
                            painter.galley(pos, galley.clone(), Color32::BLACK);
                            if self.bold {
                                painter.galley(pos + Vec2::new(0.7, 0.0), galley, Color32::BLACK);
                            }
                        }
                    } else if let Some(image) = &self.preview_image {
                        ui.painter().image(
                            image.id(),
                            rect,
                            egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)),
                            Color32::WHITE,
                        );
                    } else {
                        ui.painter().rect_filled(rect, 3.0, Color32::WHITE);
                        ui.painter().rect_stroke(
                            rect,
                            3.0,
                            egui::Stroke::new(1.0, Color32::GRAY),
                            egui::StrokeKind::Inside,
                        );
                        let preview = if self.text.trim().is_empty() { "Your label" } else { &self.text };
                        ui.painter().with_clip_rect(rect.shrink(4.0)).text(
                            rect.center(),
                            egui::Align2::CENTER_CENTER,
                            preview,
                            egui::FontId::proportional((rect.height() * 0.32).clamp(12.0, 24.0)),
                            Color32::BLACK,
                        );
                    }
                    if self.preview_key.as_ref() == Some(&self.key()) {
                        if let (
                            Some((label_width, label_height)),
                            Some((origin_x, origin_y)),
                            Some((print_width, print_height)),
                            Some(geometry),
                        ) = (
                            self.preview_dimensions,
                            self.printable_origin,
                            self.printable_dimensions,
                            self.all_layouts.as_ref(),
                        ) && label_width > 0.0
                            && label_height > 0.0
                            && origin_x + print_width <= label_width + 0.15
                            && origin_y + print_height <= label_height + 0.15
                        {
                            let bounds = egui::Rect::from_min_max(
                                egui::pos2(
                                    rect.left() + rect.width() * (origin_x / label_width) as f32,
                                    rect.top() + rect.height() * (origin_y / label_height) as f32,
                                ),
                                egui::pos2(
                                    rect.left()
                                        + rect.width() * ((origin_x + print_width) / label_width) as f32,
                                    rect.top()
                                        + rect.height() * ((origin_y + print_height) / label_height) as f32,
                                ),
                            );
                            self.guides.draw(
                                &ui.painter().with_clip_rect(ui.clip_rect()),
                                bounds,
                                print_width,
                                print_height,
                            );
                            if self.uses_sdk_geometry()
                                && let Some(objects) = geometry.visible.as_deref()
                            {
                                let surface = canvas_layout::Surface {
                                    rect: bounds,
                                    width_mm: print_width,
                                    height_mm: print_height,
                                };
                                let image = if self.design_mode {
                                    self.highres_design.as_ref().or(self.preview_image.as_ref())
                                } else {
                                    self.preview_image.as_ref()
                                }
                                .map(|texture| (rect, texture.id(), self.preview_paper));
                                let action = self.canvas.show(
                                    ui,
                                    &preview_response,
                                    canvas_layout::Scene {
                                        surface,
                                        objects,
                                        selected: &self.layout.selected_names(),
                                        locked: self.layout.is_locked(),
                                        guides: &self.guides,
                                        image,
                                    },
                                );
                                if let Some((name, x, y)) = action.move_to {
                                    match self.layout.try_drop(&geometry.snapshot, objects, &name, x, y) {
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
                            } else {
                                self.canvas.cancel();
                            }
                        }
                    } else {
                        self.canvas.cancel();
                    }
                    if self.preview_key.as_ref() != Some(&self.key())
                        && let (
                            Some(visual),
                            Some((label_width, label_height)),
                            Some((origin_x, origin_y)),
                            Some((print_width, print_height)),
                            Some(geometry),
                            Some(texture),
                        ) = (
                            &self.pending_move,
                            self.preview_dimensions,
                            self.printable_origin,
                            self.printable_dimensions,
                            self.all_layouts.as_ref(),
                            self.preview_image.as_ref(),
                        )
                        && label_width > 0.0
                        && label_height > 0.0
                    {
                        let bounds = egui::Rect::from_min_max(
                            egui::pos2(
                                rect.left() + rect.width() * (origin_x / label_width) as f32,
                                rect.top() + rect.height() * (origin_y / label_height) as f32,
                            ),
                            egui::pos2(
                                rect.left() + rect.width() * ((origin_x + print_width) / label_width) as f32,
                                rect.top()
                                    + rect.height() * ((origin_y + print_height) / label_height) as f32,
                            ),
                        );
                        if let Some(objects) = geometry.visible.as_deref() {
                            canvas_layout::paint_move(
                                ui,
                                canvas_layout::Surface {
                                    rect: bounds,
                                    width_mm: print_width,
                                    height_mm: print_height,
                                },
                                rect,
                                texture.id(),
                                self.preview_paper,
                                visual,
                                objects,
                            );
                        }
                    }
                });
            });
            ui.horizontal_wrapped(|ui| {
                if let Some((length, width)) = self.preview_dimensions {
                    let dimensions = if self.metric_units {
                        format!("{length:.1} × {width:.1} mm")
                    } else {
                        format!("{:.2} × {:.2} in", length / 25.4, width / 25.4)
                    };
                    ui.strong(dimensions).on_hover_text("SDK canvas size. The final cut length may differ.");
                }
                if self.preview_status != "Preview generated by DYMO SDK." {
                    ui.label(&self.preview_status);
                } else {
                    ui.small(if self.design_mode && self.highres_design.is_some() {
                        "High-resolution design"
                    } else {
                        "Printer resolution"
                    })
                    .on_hover_text(&self.preview_status);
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
                        if let (Some(x), Some(y), Some(width), Some(height)) = (
                            layout["Xmm"].as_f64(),
                            layout["Ymm"].as_f64(),
                            layout["WidthMm"].as_f64(),
                            layout["HeightMm"].as_f64(),
                        ) {
                            let scale = if self.metric_units { 1.0 } else { 25.4 };
                            let unit = if self.metric_units { "mm" } else { "in" };
                            ui.label(
                                RichText::new(format!(
                                    "{kind} {name}: position {:.2}, {:.2}; size {:.2} × {:.2} {unit}",
                                    x / scale,
                                    y / scale,
                                    width / scale,
                                    height / scale
                                ))
                                .small(),
                            );
                        }
                    }
                });
            }
        });
    }
}
