use super::*;

impl LabelApp {
    pub(super) fn toolbar_state(&self, ctx: &egui::Context) -> toolbar::ToolbarState {
        let state =
            egui::text_edit::TextEditState::load(ctx, egui::Id::new("label-text-editor")).unwrap_or_default();
        let cursor = state.cursor.char_range().unwrap_or_else(|| {
            egui::text::CCursorRange::one(egui::text::CCursor::new(self.text.chars().count()))
        });
        let current = (cursor, self.text.clone());
        let undoer = state.undoer();
        toolbar::ToolbarState {
            can_print: self.can_print(),
            has_text: !self.text.is_empty(),
            can_undo: undoer.has_undo(&current),
            can_redo: undoer.has_redo(&current),
            has_selection: !cursor.is_empty(),
            bold: self.bold,
            italic: self.italic,
            underline: self.underline,
            rulers: self.show_rulers,
            can_toggle_rulers: true,
            can_change_units: true,
            metric: self.metric_units,
            can_fit: true,
            can_show_about: true,
            can_save: self.export_receiver.is_none() && self.native_import_receiver.is_none(),
            can_export: self.can_export(),
            layout_locked: self.layout.is_locked(),
            can_order: self.layout.can_order(),
            can_align_objects: self.layout.can_align_objects(),
            can_align_label: self.layout.can_align_to_label()
                && self.preview_key.as_ref() == Some(&self.key())
                && self.printable_dimensions.is_some(),
            guides_visible: self.guides.is_visible(),
            guide_snap: self.guides.snapping_enabled(),
        }
    }

    fn open_recent(&mut self, path: std::path::PathBuf, ctx: &egui::Context) {
        if path.is_file() {
            self.request_document_action(PendingDocumentAction::Open(path), ctx);
        } else {
            self.file_status =
                "That recent label is no longer available. Locate it using Open, or clear the recent list."
                    .into();
        }
    }

    pub(super) fn tray_action(&mut self, command: tray_menu::Command, ctx: &egui::Context) {
        use toolbar::Action;
        use tray_menu::Command;
        if self.pending_document_action.is_some()
            || self.native_import_receiver.is_some()
            || self.app_update_restarting
            || self.app_update_notice_version().is_some()
        {
            return;
        }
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

    pub(super) fn toolbar_action(&mut self, action: toolbar::Action, ctx: &egui::Context) {
        use toolbar::Action;
        match action {
            Action::LayoutPanel => self.show_layout = true,
            Action::GuidesPanel => self.show_guides = true,
            Action::ToggleGuides => self.guides.set_visible(!self.guides.is_visible()),
            Action::ToggleGuideSnap => self.guides.set_snapping(!self.guides.snapping_enabled()),
            Action::ToggleLayoutLock => self.layout.toggle_locked(),
            Action::LayoutOrder(order) => {
                self.layout.move_selected(order);
            }
            Action::LayoutAlignObjects(alignment) => {
                if let Err(error) = self.layout.align_selected(alignment) {
                    self.file_status = error;
                }
            }
            Action::LayoutAlignLabel(alignment) => {
                if self.preview_key.as_ref() == Some(&self.key())
                    && let Some((width, height)) = self.printable_dimensions
                    && let Err(error) = self.layout.align_to_canvas(alignment, width, height)
                {
                    self.file_status = error;
                }
            }
            Action::New => self.request_document_action(PendingDocumentAction::New, ctx),
            Action::Open => {
                if let Some(path) = open_label_dialog().pick_file() {
                    self.request_document_action(PendingDocumentAction::Open(path), ctx);
                }
            }
            Action::OpenRecent(index) => {
                if let Some(path) = toolbar::recent_path(ctx, index) {
                    self.open_recent(path, ctx);
                }
            }
            Action::ClearRecents => {
                self.file_status = match recents::clear() {
                    Ok(()) => "Recent labels cleared.".into(),
                    Err(e) => format!("Could not clear recent labels: {e}"),
                }
            }
            Action::Save => self.save_label_command(false),
            Action::SaveAs => self.save_label_command(true),
            Action::ExportDymo => self.export_dymo(),
            Action::ImportData => self.data_tools.show_import = true,
            Action::ManageContacts => self.data_tools.show_contacts = true,
            Action::ImportTemplate => {
                if let Some(path) =
                    rfd::FileDialog::new().add_filter("DYMO labels", &["dymo", "label"]).pick_file()
                {
                    self.request_document_action(PendingDocumentAction::Open(path), ctx);
                }
            }
            Action::ConvertDymo => self.label_converter.open = true,
            Action::Image if self.layout.is_locked() && self.image_path.is_empty() => {
                self.file_status = "Unlock the layout before adding an image.".into()
            }
            Action::Image => {
                if let Some(path) =
                    rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg"]).pick_file()
                {
                    self.image_path = path.to_string_lossy().into_owned();
                }
            }
            Action::Print => self.queue_print(),
            Action::Text => {
                if self.text.is_empty() {
                    ctx.memory_mut(|memory| memory.request_focus(egui::Id::new("label-text-editor")));
                } else {
                    self.add_feature(features::FeatureKind::Text);
                }
            }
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
            Action::HelpContents | Action::UserGuides => {
                ctx.open_url(egui::OpenUrl::new_tab("https://www.dymo.co.uk/support?cfid=user-guide"))
            }
            Action::About => self.show_about = true,
            Action::QuickTips => self.show_tips = true,
            Action::BuyLabels => ctx.open_url(egui::OpenUrl::new_tab(
                "https://www.dymo.co.uk/labels-tapes/labelmanager-d1-tapes/",
            )),
            Action::Register => ctx
                .open_url(egui::OpenUrl::new_tab("https://www.dymo.co.uk/support?cfid=product-registration")),
            Action::Preferences => self.show_preferences = true,
            Action::Exit => self.request_document_action(PendingDocumentAction::Exit, ctx),
            Action::CheckAppUpdates => {
                self.show_preferences = true;
                if !self.app_update_repository.trim().is_empty() {
                    self.start_app_update_check();
                }
            }
            Action::Undo | Action::Redo | Action::Cut | Action::Copy | Action::Paste | Action::SelectAll => {
                self.toolbar_text_action(action, ctx)
            }
        }
    }

    pub(super) fn add_feature(&mut self, kind: features::FeatureKind) {
        if self.layout.is_locked() {
            self.file_status = "Unlock the layout before adding an object.".into();
            return;
        }
        match self.features.add(kind, self.width_mm) {
            Ok(()) => {
                self.design_mode = false;
                self.file_status = format!("Added {}. Edit it in Objects.", kind.label());
            }
            Err(error) => self.file_status = error,
        }
    }

    fn toolbar_text_action(&mut self, action: toolbar::Action, ctx: &egui::Context) {
        use toolbar::Action;
        let id = egui::Id::new("label-text-editor");
        let mut state = egui::text_edit::TextEditState::load(ctx, id).unwrap_or_default();
        let cursor = state.cursor.char_range().unwrap_or_else(|| {
            egui::text::CCursorRange::one(egui::text::CCursor::new(self.text.chars().count()))
        });
        let count = self.text.chars().count();
        let [start, end] = cursor.sorted_cursors();
        let range = start.index.0.min(count)..end.index.0.min(count);
        let current = (cursor, self.text.clone());
        let mut undoer = state.undoer();
        match action {
            Action::Undo | Action::Redo => {
                let value =
                    if action == Action::Undo { undoer.undo(&current) } else { undoer.redo(&current) }
                        .cloned();
                if let Some((selection, text)) = value {
                    self.text = text;
                    state.cursor.set_char_range(Some(selection));
                }
            }
            Action::Copy | Action::Cut if !range.is_empty() => {
                ctx.copy_text(text_range(&self.text, range.clone()).to_owned());
                if action == Action::Cut {
                    undoer.add_undo(&current);
                    replace_text_range(&mut self.text, range.clone(), "");
                    state.cursor.set_char_range(Some(egui::text::CCursorRange::one(
                        egui::text::CCursor::new(range.start),
                    )));
                }
            }
            Action::Paste => match arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()) {
                Ok(value) => {
                    undoer.add_undo(&current);
                    let caret = replace_text_range(&mut self.text, range, &value);
                    state
                        .cursor
                        .set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(caret))));
                }
                Err(e) => {
                    self.file_status = format!("Could not read clipboard: {e}");
                    return;
                }
            },
            Action::SelectAll => state.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                egui::text::CCursor::new(0),
                egui::text::CCursor::new(count),
            ))),
            _ => {}
        }
        state.set_undoer(undoer);
        state.store(ctx, id);
        ctx.memory_mut(|memory| memory.request_focus(id));
    }
    pub(super) fn uses_sdk_geometry(&self) -> bool {
        !self.design_mode
            || self.highres_design.is_some()
            || (self.preview_image.is_some()
                && (self.native_template.is_some() || !self.features.is_empty() || self.layout.is_manual()))
    }

    pub(super) fn preview_target_at(
        &self,
        point: egui::Pos2,
        label_rect: egui::Rect,
    ) -> Option<PreviewContextTarget> {
        if self.preview_key.as_ref() != Some(&self.key()) || !self.uses_sdk_geometry() {
            return None;
        }
        let ((label_width, label_height), (origin_x, origin_y), (width, height), geometry) = (
            self.preview_dimensions?,
            self.printable_origin?,
            self.printable_dimensions?,
            self.all_layouts.as_ref()?,
        );
        if label_width <= 0.0 || label_height <= 0.0 {
            return None;
        }
        let surface = canvas_layout::Surface {
            rect: egui::Rect::from_min_max(
                egui::pos2(
                    label_rect.left() + label_rect.width() * (origin_x / label_width) as f32,
                    label_rect.top() + label_rect.height() * (origin_y / label_height) as f32,
                ),
                egui::pos2(
                    label_rect.left() + label_rect.width() * ((origin_x + width) / label_width) as f32,
                    label_rect.top() + label_rect.height() * ((origin_y + height) / label_height) as f32,
                ),
            ),
            width_mm: width,
            height_mm: height,
        };
        if !surface.valid() {
            return None;
        }
        let objects = geometry.visible.as_deref()?;
        let name = canvas_layout::topmost_at(objects, surface, point)?.name.clone();
        let feature_names = self.features.names();
        if feature_names.iter().any(|item| item.eq_ignore_ascii_case(&name)) {
            return Some(PreviewContextTarget::Feature(name));
        }
        let rows = geometry.snapshot.as_array()?;
        let template_objects = |kind: &str| {
            rows.iter()
                .filter(|row| {
                    row["Kind"].as_str() == Some(kind)
                        && !feature_names.iter().any(|item| {
                            row["Name"].as_str().is_some_and(|name| item.eq_ignore_ascii_case(name))
                        })
                })
                .filter_map(|row| row["Name"].as_str())
                .collect::<Vec<_>>()
        };
        if template_objects("TextObject") == [name.as_str()] {
            return Some(PreviewContextTarget::PrimaryText(name));
        }
        if !self.image_path.is_empty() && template_objects("ImageObject") == [name.as_str()] {
            return Some(PreviewContextTarget::Image(name));
        }
        Some(PreviewContextTarget::TemplateObject(name))
    }

    pub(super) fn delete_preview_target(&mut self, target: &PreviewContextTarget) {
        if self.layout.is_locked() {
            self.file_status = "Unlock the layout before removing an object.".into();
            return;
        }
        match target {
            PreviewContextTarget::PrimaryText(_) => self.text.clear(),
            PreviewContextTarget::Image(_) => self.image_path.clear(),
            PreviewContextTarget::Feature(name) => {
                self.features.remove_by_name(name);
            }
            PreviewContextTarget::TemplateObject(_) => {
                self.file_status = "Edit this object in the original DYMO template.".into();
            }
        }
    }

    pub(super) fn preview_context_menu(&mut self, response: &egui::Response, label_rect: egui::Rect) {
        if response.secondary_clicked() {
            self.preview_context_target =
                response.interact_pointer_pos().and_then(|point| self.preview_target_at(point, label_rect));
            if let Some(target) = &self.preview_context_target {
                self.features.select_by_name(target.name());
                self.layout.select_only(target.name());
            }
        }
        response.context_menu(|ui| {
            if let Some(target) = self.preview_context_target.clone() {
                ui.strong(target.name());
                if matches!(&target, PreviewContextTarget::PrimaryText(_)) {
                    if ui.button("Edit text").clicked() {
                        ui.ctx()
                            .memory_mut(|memory| memory.request_focus(egui::Id::new("label-text-editor")));
                        ui.close();
                    }
                    if ui.button("Copy text").clicked() {
                        ui.ctx().copy_text(self.text.clone());
                        ui.close();
                    }
                    ui.checkbox(&mut self.bold, "Bold");
                    ui.checkbox(&mut self.italic, "Italic");
                    ui.checkbox(&mut self.underline, "Underline");
                } else if let PreviewContextTarget::Feature(name) = &target {
                    if ui.button("Edit object in sidebar").clicked() {
                        self.features.select_by_name(name);
                        ui.close();
                    }
                } else if matches!(&target, PreviewContextTarget::Image(_)) {
                    ui.checkbox(&mut self.black_and_white, "Black and white");
                }
                let removable =
                    !matches!(&target, PreviewContextTarget::TemplateObject(_)) && !self.layout.is_locked();
                if ui.add_enabled(removable, egui::Button::new("Delete object")).clicked() {
                    self.delete_preview_target(&target);
                    ui.close();
                }
                ui.separator();
                if !self.layout.is_manual()
                    && ui
                        .add_enabled(
                            !self.layout.is_locked() && self.preview_key.as_ref() == Some(&self.key()),
                            egui::Button::new("Enable manual layout"),
                        )
                        .clicked()
                {
                    if let Some(geometry) = &self.all_layouts {
                        match self.layout.enable_manual(&geometry.snapshot) {
                            Ok(()) => {
                                self.layout.select_only(target.name());
                                self.design_mode = false;
                            }
                            Err(error) => self.file_status = error,
                        }
                    }
                    ui.close();
                }
                for (label, order) in [
                    ("Bring to front", layout_tools::Order::Front),
                    ("Bring forward", layout_tools::Order::Forward),
                    ("Send backward", layout_tools::Order::Backward),
                    ("Send to back", layout_tools::Order::Back),
                ] {
                    if ui.add_enabled(self.layout.can_order(), egui::Button::new(label)).clicked() {
                        self.layout.move_selected(order);
                        ui.close();
                    }
                }
                ui.menu_button("Align to label", |ui| {
                    let enabled = self.layout.can_align_to_label()
                        && self.preview_key.as_ref() == Some(&self.key())
                        && self.printable_dimensions.is_some();
                    for (label, direction) in [
                        ("Left", layout_tools::Alignment::Left),
                        ("Centre", layout_tools::Alignment::Centre),
                        ("Right", layout_tools::Alignment::Right),
                        ("Top", layout_tools::Alignment::Top),
                        ("Middle", layout_tools::Alignment::Middle),
                        ("Bottom", layout_tools::Alignment::Bottom),
                    ] {
                        if ui.add_enabled(enabled, egui::Button::new(label)).clicked() {
                            self.toolbar_action(toolbar::Action::LayoutAlignLabel(direction), ui.ctx());
                            ui.close();
                        }
                    }
                });
                if ui.button("Object layout…").clicked() {
                    self.show_layout = true;
                    ui.close();
                }
            } else {
                ui.label("Label preview");
                if ui.button("Add text").clicked() {
                    self.toolbar_action(toolbar::Action::Text, ui.ctx());
                    ui.close();
                }
                if ui.button("Add image…").clicked() {
                    self.toolbar_action(toolbar::Action::Image, ui.ctx());
                    ui.close();
                }
                if ui.button("Object layout…").clicked() {
                    self.show_layout = true;
                    ui.close();
                }
            }
        });
    }

    pub(super) fn text_context_menu(&mut self, response: &egui::Response) {
        let text_id = egui::Id::new("label-text-editor");
        response.context_menu(|ui| {
            let mut state = egui::text_edit::TextEditState::load(ui.ctx(), text_id).unwrap_or_default();
            let cursor = state.cursor.char_range().unwrap_or_else(|| {
                egui::text::CCursorRange::one(egui::text::CCursor::new(self.text.chars().count()))
            });
            let [start, end] = cursor.sorted_cursors();
            let count = self.text.chars().count();
            let range = start.index.0.min(count)..end.index.0.min(count);
            let selected = range.start < range.end;
            let current = (cursor, self.text.clone());
            let mut undoer = state.undoer();
            use toolbar::Action;
            for (action, title, enabled) in [
                (Action::Undo, "Undo", undoer.has_undo(&current)),
                (Action::Redo, "Redo", undoer.has_redo(&current)),
                (Action::Cut, "Cut", selected),
                (Action::Copy, "Copy", selected),
                (Action::Paste, "Paste", true),
            ] {
                if action == Action::Cut {
                    ui.separator();
                }
                if ui.add_enabled(enabled, egui::Button::new(title)).clicked() {
                    if action == Action::Copy {
                        ui.ctx().copy_text(text_range(&self.text, range.clone()).to_owned());
                    } else {
                        self.toolbar_text_action(action, ui.ctx());
                    }
                    ui.close();
                    return;
                }
            }
            if ui.add_enabled(selected, egui::Button::new("Delete selection")).clicked() {
                undoer.add_undo(&current);
                replace_text_range(&mut self.text, range.clone(), "");
                state.cursor.set_char_range(Some(egui::text::CCursorRange::one(egui::text::CCursor::new(
                    range.start,
                ))));
                state.set_undoer(undoer);
                state.store(ui.ctx(), text_id);
                ui.ctx().memory_mut(|memory| memory.request_focus(text_id));
                ui.close();
                return;
            }
            if ui.add_enabled(count > 0, egui::Button::new("Select all text")).clicked() {
                self.toolbar_text_action(Action::SelectAll, ui.ctx());
                ui.close();
                return;
            }
            ui.separator();
            ui.checkbox(&mut self.bold, "Bold");
            ui.checkbox(&mut self.italic, "Italic");
            ui.checkbox(&mut self.underline, "Underline");
            ui.menu_button("Alignment", |ui| {
                for (value, display) in [("Left", "Left"), ("Center", "Centre"), ("Right", "Right")] {
                    if ui.selectable_value(&mut self.align, value.to_owned(), display).clicked() {
                        ui.close();
                    }
                }
            });
            if !self.image_path.is_empty()
                && ui.add_enabled(!self.layout.is_locked(), egui::Button::new("Remove image")).clicked()
            {
                self.image_path.clear();
                ui.close();
            }
            if ui.button("Object layout…").clicked() {
                self.show_layout = true;
                ui.close();
            }
        });
    }

    pub(super) fn handle_input(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| match i.raw.dropped_files.as_slice() {
            [file] => Some(file.path().to_path_buf()),
            _ => None,
        });
        if self.app_update_notice_version().is_none()
            && let Some(path) = dropped
            && startup_label_path([path.clone().into_os_string()]).is_some()
        {
            self.request_document_action(PendingDocumentAction::Open(path), ctx);
            return;
        }
        if self.pending_document_action.is_none() && self.app_update_notice_version().is_none() {
            let action = ctx.input_mut(|input| {
                if input.consume_key(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::S) {
                    Some(toolbar::Action::SaveAs)
                } else if input.consume_key(egui::Modifiers::CTRL, egui::Key::N) {
                    Some(toolbar::Action::New)
                } else if input.consume_key(egui::Modifiers::CTRL, egui::Key::O) {
                    Some(toolbar::Action::Open)
                } else if input.consume_key(egui::Modifiers::CTRL, egui::Key::S) {
                    Some(if self.project_path.is_some() {
                        toolbar::Action::Save
                    } else {
                        toolbar::Action::SaveAs
                    })
                } else if input.consume_key(egui::Modifiers::CTRL, egui::Key::P) {
                    Some(toolbar::Action::Print)
                } else if input.consume_key(egui::Modifiers::NONE, egui::Key::F1) {
                    Some(toolbar::Action::HelpContents)
                } else {
                    None
                }
            });
            if let Some(action) = action {
                self.toolbar_action(action, ctx);
            }
        }
    }
}
