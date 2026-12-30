use super::*;

/// The editable snapshot includes the SDK placeholder for blank text.
/// Hit testing and drawing share a single validated list without that placeholder.
pub(super) struct Geometry {
    pub(super) snapshot: serde_json::Value,
    pub(super) visible: Option<Vec<canvas_layout::Object>>,
}

impl Geometry {
    pub(super) fn new(snapshot: serde_json::Value, empty: Option<&str>) -> Self {
        let visible = canvas_layout::objects_from_snapshot(&snapshot).ok().map(|mut objects| {
            if let Some(name) = empty {
                objects.retain(|object| !object.name.eq_ignore_ascii_case(name));
            }
            objects
        });
        Self { snapshot, visible }
    }
}

impl LabelApp {
    // Exclude selection and transient UI state. Compare persisted object
    // fields directly on redraw so we serialise only when content changes.
    fn object_key(&self) -> std::cell::Ref<'_, str> {
        let mut cache = self.object_cache.borrow_mut();
        if !cache.features.same_contents(&self.features)
            || !cache.layout.same_contents(&self.layout)
            || cache.encoded.is_empty()
        {
            cache.features = self.features.clone();
            cache.layout = self.layout.clone();
            cache.encoded = format!("{:?}", (self.features.save_value(), self.layout.save_value()));
        }
        drop(cache);
        std::cell::Ref::map(self.object_cache.borrow(), |cached| cached.encoded.as_str())
    }

    pub(super) fn image_key(&self) -> String {
        format!("{:?}", (&self.image_path, self.black_and_white, self.threshold))
    }

    pub(super) fn key(&self) -> String {
        self.render_key(Some(self.threshold))
    }
    pub(super) fn threshold_base_key(&self) -> String {
        self.render_key(None)
    }
    fn render_key(&self, threshold: Option<u8>) -> String {
        format!(
            "{:?}{}",
            (
                (
                    &self.template_path,
                    &self.text,
                    &self.image_path,
                    self.black_and_white,
                    threshold,
                    self.width_mm,
                    self.bold,
                    self.italic,
                    self.underline,
                    &self.font,
                    &self.align
                ),
                &self.removed_objects,
                self.native_template.as_ref().map(|n| &n.key)
            ),
            self.object_key()
        )
    }
    fn keep_preview_during_threshold_change(&self) -> bool {
        !self.image_path.is_empty()
            && self.preview_image.is_some()
            && self.preview_base_key.as_ref() == Some(&self.threshold_base_key())
    }
    pub(super) fn document_key(&self) -> String {
        format!("{:?}", (self.key(), self.guides.save_value()))
    }
    pub(super) fn finish_preview_error(&mut self, error: String) {
        self.preview_receiver = None;
        if self.pending_key.take().as_ref() == Some(&self.key()) {
            self.preview_due = None;
            self.pending_move = None;
            self.preview_status = error;
        }
    }

    pub(super) fn clear_render(&mut self) {
        self.preview_image = None;
        self.highres_design = None;
        self.preview_dimensions = None;
        self.printable_dimensions = None;
        self.printable_origin = None;
        self.all_layouts = None;
    }

    pub(super) fn start_preview(&mut self, ctx: &egui::Context) {
        self.invalidate_batch_preview();
        let key = self.key();
        if self.observed_key != key {
            self.object_layouts.clear();
            self.canvas.cancel();
            self.observed_key.clone_from(&key);
        }
        let objects = match self.features.capture_request(self.width_mm) {
            Ok(value) => value.as_array().cloned().unwrap_or_default(),
            Err(error) => {
                self.preview_key = None;
                self.clear_render();
                self.preview_snapshot = None;
                self.preview_objects = None;
                self.pending_move = None;
                self.object_layouts.clear();
                self.preview_status = error;
                self.preview_due = None;
                return;
            }
        };
        self.design_image_key = self.image_key();
        self.design_image = None;
        self.design_image_receiver = None;
        let fallback = (!self.image_path.trim().is_empty()
            && self.native_template.is_none()
            && self.features.is_empty()
            && !self.layout.is_manual())
        .then(|| {
            let (send, receive) = std::sync::mpsc::channel();
            self.design_image_receiver = Some(receive);
            send
        });
        let source = self.label_source(fallback);
        let (send, receive) = std::sync::mpsc::channel();
        self.preview_receiver = Some(receive);
        self.preview_key = None;
        if self.pending_move.is_none() && !self.keep_preview_during_threshold_change() {
            self.clear_render();
        }
        self.preview_snapshot = None;
        self.preview_objects = None;
        self.preview_status = if self.keep_preview_during_threshold_change() {
            "Updating image threshold… Previous preview shown.".into()
        } else {
            "Generating preview…".into()
        };
        self.pending_key = Some(key);
        self.preview_due = None;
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

    pub(super) fn poll_preview(&mut self, ctx: &egui::Context) {
        if let Some(receiver) = &self.preview_receiver {
            match receiver.try_recv() {
                Ok(Ok(attempt)) => {
                    let completed_key = self.pending_key.take();
                    if completed_key.as_ref() == Some(&self.key()) {
                        self.preview_due = None;
                        if let Some(mut layout) = attempt.layout {
                            layout.restore_selection(&self.layout.selected_names());
                            self.layout = layout;
                            self.removed_objects.clear();
                            self.observed_key = self.key();
                        }
                        match attempt.preview {
                            Ok(preview) => {
                                self.preview_dimensions = preview.dimensions_mm;
                                self.printable_dimensions = preview.printable_dimensions_mm;
                                self.printable_origin = preview.printable_origin_mm;
                                self.preview_objects = Some(preview.objects);
                                self.all_layouts = preview.all_layouts.map(|items| {
                                    Geometry::new(
                                        serde_json::Value::Array(items),
                                        preview.empty_primary_text.as_deref(),
                                    )
                                });
                                self.threshold_image_blank = preview.threshold_image_blank;
                                self.pending_move = None;
                                self.preview_base_key = Some(self.threshold_base_key());
                                self.preview_snapshot = Some(preview.snapshot);
                                self.highres_design = preview.design_image.map(|image| {
                                    let pixels = egui::ColorImage::from_rgba_unmultiplied(
                                        [image.width() as usize, image.height() as usize],
                                        image.as_raw(),
                                    );
                                    ctx.load_texture(
                                        "dymo-highres-design",
                                        pixels,
                                        egui::TextureOptions::LINEAR,
                                    )
                                });
                                self.object_layouts = preview.object_layouts;
                                let adjustments = preview.adjusted_objects;
                                let image = preview.image;
                                if image.width() > 0 && image.height() > 0 {
                                    let [r, g, b, a] = preview.paper.0;
                                    self.preview_paper =
                                        if a == 0 { Color32::WHITE } else { Color32::from_rgb(r, g, b) };
                                }
                                self.preview_has_ink = preview.has_ink;
                                self.preview_print_issue = preview.print_issue;
                                let size = [image.width() as usize, image.height() as usize];
                                let pixels = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
                                self.preview_image = Some(ctx.load_texture(
                                    "dymo-preview",
                                    pixels,
                                    egui::TextureOptions::NEAREST,
                                ));
                                self.preview_status = if adjustments.is_empty() {
                                    "Preview generated by DYMO SDK.".into()
                                } else {
                                    "DYMO adjusted object sizes or positions; check the print preview and object measurements.".into()
                                };
                                self.preview_key = Some(self.key());
                            }
                            Err(error) => {
                                self.pending_move = None;
                                self.preview_status = error;
                            }
                        }
                    }
                    self.preview_receiver = None;
                }
                Ok(Err(error)) => self.finish_preview_error(error),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.finish_preview_error("Preview worker stopped unexpectedly.".into())
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250));
                }
            }
        }
    }

    pub(super) fn poll_design_image(&mut self, ctx: &egui::Context) {
        if let Some(receiver) = &self.design_image_receiver {
            match receiver.try_recv() {
                Ok(image) => {
                    if self.highres_design.is_none() && self.design_image_key == self.image_key() {
                        let pixels = egui::ColorImage::from_rgba_unmultiplied(
                            [image.width() as usize, image.height() as usize],
                            image.as_raw(),
                        );
                        self.design_image =
                            Some(ctx.load_texture("design-image", pixels, egui::TextureOptions::LINEAR));
                    }
                    self.design_image_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.design_image_receiver = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(250))
                }
            }
        }
    }

    pub(super) fn schedule_preview(&mut self, ctx: &egui::Context) {
        let current = self.key();
        if current != self.observed_key {
            self.observed_key = current;
            self.preview_key = None;
            let threshold_only = self.keep_preview_during_threshold_change();
            if self.pending_move.is_none() && !threshold_only {
                self.clear_render();
            }
            self.preview_snapshot = None;
            self.preview_objects = None;
            self.canvas.cancel();
            self.object_layouts.clear();
            self.preview_status = if self.template_path.trim().is_empty() {
                "Choose a matching DYMO template.".into()
            } else if threshold_only {
                "Updating image threshold… Previous preview shown.".into()
            } else {
                "Preview updating…".into()
            };
            self.preview_due = Some(
                std::time::Instant::now()
                    + std::time::Duration::from_millis(if threshold_only { 150 } else { 700 }),
            );
        }
        if let Some(due) = self.preview_due {
            if std::time::Instant::now() >= due && self.preview_receiver.is_none() {
                if !self.template_path.trim().is_empty() {
                    self.start_preview(ctx);
                } else {
                    self.preview_due = None;
                }
            } else {
                ctx.request_repaint_after(
                    due.saturating_duration_since(std::time::Instant::now())
                        .max(std::time::Duration::from_millis(100)),
                );
            }
        }
    }

    pub(super) fn reconcile_objects(&mut self) {
        let names = self.features.names();
        if self.known_features.iter().any(|name| !names.contains(name))
            && self.file_status.starts_with("Added ")
        {
            self.file_status.clear();
        }
        if self.layout.is_manual() {
            let removed: Vec<_> = self
                .known_features
                .iter()
                .filter(|name| !names.contains(name) && self.layout.contains(name))
                .cloned()
                .collect();
            if !removed.is_empty()
                && let Err(error) = self.layout.remove_intentionally(&removed)
            {
                self.file_status = error;
            }
            self.removed_objects.retain(|name| self.layout.contains(name));
            for name in removed {
                if self.layout.contains(&name) && !self.removed_objects.contains(&name) {
                    self.removed_objects.push(name);
                }
            }
            if self.known_image
                && self.image_path.is_empty()
                && self.layout.contains("ImageObject0")
                && !self.removed_objects.iter().any(|name| name == "ImageObject0")
            {
                self.removed_objects.push("ImageObject0".into());
            }
        } else {
            self.removed_objects.clear();
        }
        self.known_features = names;
        self.known_image = !self.image_path.is_empty();
    }
}
