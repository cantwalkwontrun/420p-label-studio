//! Persistent, non-printing guides in millimetres relative to the SDK's
//! printable layout bounds. Guide geometry never changes the SDK label model.
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Stroke};
use serde_json::{json, Value};

const MAX_GUIDES_PER_AXIS: usize = 64;
const MAX_X_MM: f64 = 2000.0;
const MAX_Y_MM: f64 = 100.0;

pub enum Axis { X, Y }

#[derive(Clone, Debug, PartialEq)]
pub struct Guides {
    visible: bool,
    snap: bool,
    vertical_mm: Vec<f64>,
    horizontal_mm: Vec<f64>,
}

impl Default for Guides {
    fn default() -> Self {
        Self { visible: true, snap: true, vertical_mm: Vec::new(), horizontal_mm: Vec::new() }
    }
}

impl Guides {
    pub fn is_visible(&self) -> bool { self.visible }
    pub fn snapping_enabled(&self) -> bool { self.snap }
    pub fn set_visible(&mut self, value: bool) { self.visible = value; }
    pub fn set_snapping(&mut self, value: bool) { self.snap = value; }

    pub fn save_value(&self) -> Value {
        json!({"version": 1, "visible": self.visible, "snap": self.snap,
            "verticalMm": self.vertical_mm, "horizontalMm": self.horizontal_mm})
    }

    /// Null supports projects saved before guides were introduced. Reject
    /// unknown fields so loading cannot silently discard future guide data.
    pub fn load_value(value: &Value) -> Result<Self, String> {
        if value.is_null() { return Ok(Self::default()); }
        let root = value.as_object().ok_or("Invalid saved guides.")?;
        if root.keys().any(|key| !["version", "visible", "snap", "verticalMm", "horizontalMm"].contains(&key.as_str())) {
            return Err("Saved guides contain an unsupported field.".into());
        }
        if root.get("version").and_then(Value::as_u64) != Some(1) { return Err("Unsupported guide version.".into()); }
        let visible = root.get("visible").and_then(Value::as_bool).ok_or("Guide visibility is missing.")?;
        let snap = root.get("snap").and_then(Value::as_bool).ok_or("Guide snapping setting is missing.")?;
        fn read_axis(value: Option<&Value>, max: f64) -> Result<Vec<f64>, String> {
            let rows = value.and_then(Value::as_array).ok_or("Guide positions are missing.")?;
            if rows.len() > MAX_GUIDES_PER_AXIS { return Err("Too many guides.".into()); }
            rows.iter().map(|value| value.as_f64().filter(|v| v.is_finite() && (0.0..=max).contains(v)).ok_or_else(|| "A guide position is invalid.".into())).collect()
        }
        Ok(Self { visible, snap, vertical_mm: read_axis(root.get("verticalMm"), MAX_X_MM)?, horizontal_mm: read_axis(root.get("horizontalMm"), MAX_Y_MM)? })
    }

    /// Draw over the actual printable-canvas rectangle, not the outer label or
    /// its ruler. The caller must clip this rect to its visible scroll area.
    pub fn draw(&self, painter: &Painter, printable_rect: Rect, width_mm: f64, height_mm: f64) {
        if !self.visible || !valid_canvas(printable_rect, width_mm, height_mm) { return; }
        let painter = painter.with_clip_rect(printable_rect);
        let stroke = Stroke::new(1.0, Color32::from_rgb(40, 210, 225));
        for &x in &self.vertical_mm {
            if (0.0..=width_mm).contains(&x) {
                let px = printable_rect.left() + printable_rect.width() * (x / width_mm) as f32;
                painter.line_segment([Pos2::new(px, printable_rect.top()), Pos2::new(px, printable_rect.bottom())], stroke);
            }
        }
        for &y in &self.horizontal_mm {
            if (0.0..=height_mm).contains(&y) {
                let py = printable_rect.top() + printable_rect.height() * (y / height_mm) as f32;
                painter.line_segment([Pos2::new(printable_rect.left(), py), Pos2::new(printable_rect.right(), py)], stroke);
            }
        }
    }

    /// Compare all candidates to the original pointer position, so a snap to
    /// an object cannot pull the label a second time towards a user guide.
    /// The optional highlight identifies an automatic (canvas/object) guide.
    pub fn snap_axis(
        &self,
        axis: Axis,
        position: f64,
        extent: f64,
        canvas: f64,
        tolerance: f64,
        automatic: impl Iterator<Item = f64>,
    ) -> (f64, Option<f64>) {
        let maximum = (canvas - extent).max(0.0);
        let position = position.clamp(0.0, maximum);
        if !self.snap || extent > canvas || tolerance <= 0.0 {
            return (position, None);
        }
        let guides = match axis {
            Axis::X => &self.vertical_mm,
            Axis::Y => &self.horizontal_mm,
        };
        let targets = automatic.map(|anchor| (anchor, true))
            .chain(guides.iter().map(|&guide| (guide, false)));
        let mut best = None;
        for (anchor, highlight) in targets {
            if !(0.0..=canvas).contains(&anchor) { continue; }
            for offset in [0.0, extent / 2.0, extent] {
                let candidate = anchor - offset;
                if !(0.0..=maximum).contains(&candidate) { continue; }
                let distance = (candidate - position).abs();
                if distance <= tolerance && best.is_none_or(|(previous, _, _)| distance < previous) {
                    best = Some((distance, candidate, (highlight && self.visible).then_some(anchor)));
                }
            }
        }
        best.map_or((position, None), |(_, candidate, guide)| (candidate, guide))
    }

    /// Draw management controls. Existing guide positions are never silently
    /// truncated when tape or label dimensions change. Returns true on changes.
    pub fn ui(&mut self, ui: &mut egui::Ui, printable_dimensions: Option<(f64, f64)>) -> bool {
        let mut changed = false;
        ui.label("Guides are measured from the printable canvas and do not print.");
        changed |= ui.checkbox(&mut self.visible, "Show guides").changed();
        changed |= ui.checkbox(&mut self.snap, "Snap object edges and centres to guides").changed();
        if !self.visible && self.snap { ui.label("Snapping is still active while guides are hidden."); }
        changed |= axis_controls(ui, "Vertical guides (mm)", &mut self.vertical_mm,
            printable_dimensions.map(|size| size.0), MAX_X_MM, "vertical-guide");
        changed |= axis_controls(ui, "Horizontal guides (mm)", &mut self.horizontal_mm,
            printable_dimensions.map(|size| size.1), MAX_Y_MM, "horizontal-guide");
        changed
    }
}

fn axis_controls(ui: &mut egui::Ui, heading: &str, positions: &mut Vec<f64>, size: Option<f64>, max: f64, id: &str) -> bool {
    let mut changed = false;
    ui.separator();
    ui.label(heading);
    if let Some(size) = size.filter(|value| value.is_finite() && *value > 0.0) {
        ui.label(format!("Printable extent: {size:.2} mm"));
    } else { ui.label("Generate a preview to see the printable extent."); }
    let mut remove = None;
    egui::ScrollArea::vertical().id_salt(id).max_height(120.0).show(ui, |ui| {
        for (index, position) in positions.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("{}", index + 1));
                changed |= ui.add(egui::DragValue::new(position).range(0.0..=max).speed(0.1).suffix(" mm")).changed();
                if size.is_some_and(|limit| *position > limit) { ui.label("Outside current canvas"); }
                if ui.button("Remove").clicked() { remove = Some(index); }
            });
        }
    });
    if let Some(index) = remove { positions.remove(index); changed = true; }
    if ui.add_enabled(positions.len() < MAX_GUIDES_PER_AXIS, egui::Button::new("Add guide")).clicked() {
        positions.push(size.filter(|v| v.is_finite() && *v > 0.0).map(|v| (v / 2.0).min(max)).unwrap_or(0.0));
        changed = true;
    }
    changed
}

fn valid_canvas(rect: Rect, width_mm: f64, height_mm: f64) -> bool {
    rect.is_finite() && rect.width() > 0.0 && rect.height() > 0.0 &&
        width_mm.is_finite() && width_mm > 0.0 && height_mm.is_finite() && height_mm > 0.0
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_guides_round_trip_and_legacy_projects_load() {
        let guides = Guides { visible: false, snap: true, vertical_mm: vec![1.5, 25.0], horizontal_mm: vec![3.0] };
        assert_eq!(Guides::load_value(&guides.save_value()).unwrap(), guides);
        assert_eq!(Guides::load_value(&Value::Null).unwrap(), Guides::default());
    }
    #[test]
    fn saved_guides_reject_invalid_or_unknown_values() {
        assert!(Guides::load_value(&json!({"version":1,"visible":true,"snap":true,"verticalMm":[-1],"horizontalMm":[]})).is_err());
        assert!(Guides::load_value(&json!({"version":1,"visible":true,"snap":true,"verticalMm":[],"horizontalMm":[101]})).is_err());
        assert!(Guides::load_value(&json!({"version":1,"visible":true,"snap":true,"verticalMm":[],"horizontalMm":[],"future":1})).is_err());
        assert!(Guides::load_value(&json!({"version":1,"visible":true,"snap":true,"verticalMm":vec![0; 65],"horizontalMm":[]})).is_err());
    }
    #[test]
    fn snap_uses_nearest_edge_or_centre_and_respects_bounds() {
        let guides = Guides { vertical_mm: vec![20.0, 30.0], horizontal_mm: vec![5.0], ..Default::default() };
        let x = |position| guides.snap_axis(Axis::X, position, 10.0, 50.0, 0.5, std::iter::empty()).0;
        let y = |position| guides.snap_axis(Axis::Y, position, 4.0, 9.0, 0.2, std::iter::empty()).0;
        assert_eq!((x(15.2), y(2.9)), (15.0, 3.0));
        assert_eq!((x(29.8), y(2.1)), (30.0, 2.1));
        assert_eq!(guides.snap_axis(Axis::Y, 0.0, 4.0, 9.0, 1.0, std::iter::empty()).0, 1.0);
    }

    #[test]
    fn snap_can_be_disabled_and_oversize_objects_are_clamped_to_origin() {
        let mut guides = Guides { vertical_mm: vec![5.0], ..Default::default() };
        guides.set_snapping(false);
        assert_eq!(guides.snap_axis(Axis::X, 4.8, 2.0, 10.0, 1.0, [5.0].into_iter()), (4.8, None));
        guides.set_snapping(true);
        assert_eq!(guides.snap_axis(Axis::X, 0.0, 20.0, 10.0, 1.0, std::iter::empty()), (0.0, None));
    }

    #[test]
    fn invisible_guides_still_snap_but_never_highlight() {
        let mut guides = Guides::default();
        assert_eq!(guides.snap_axis(Axis::X, 4.8, 2.0, 10.0, 1.0, std::iter::empty()), (4.8, None));
        guides.vertical_mm.push(5.0);
        guides.set_visible(false);
        assert_eq!(guides.snap_axis(Axis::X, 4.8, 2.0, 10.0, 1.0, std::iter::empty()), (5.0, None));
        assert_eq!(guides.snap_axis(Axis::Y, 4.8, 2.0, 10.0, 1.0, [5.0].into_iter()), (5.0, None));
    }

    #[test]
    fn user_and_automatic_guides_share_one_snap_tolerance() {
        let guides = Guides { vertical_mm: vec![10.4], ..Default::default() };
        let snap = |x| guides.snap_axis(Axis::X, x, 4.0, 40.0, 0.5, [10.0].into_iter());
        assert_eq!(snap(9.6), (10.0, Some(10.0)));
        assert_eq!(snap(10.3), (10.4, None));
    }
}
