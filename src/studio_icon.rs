//! The Studio mark is separate from the printer photograph in Settings.
use eframe::egui::{self, ColorImage, Context, TextureHandle, TextureOptions, Ui, Vec2};

pub const PNG: &[u8] = include_bytes!("../assets/studio.png");
// winresource::set_icon assigns the app icon to group 1. Group 2 is the .420p document.
#[cfg(test)]
const RESOURCE: u16 = 1;

pub fn texture(ctx: &Context) -> TextureHandle {
    let id = egui::Id::new("studio-mark");
    if let Some(handle) = ctx.data(|data| data.get_temp::<TextureHandle>(id)) {
        return handle;
    }
    let icon = eframe::icon_data::from_png_bytes(PNG).expect("bundled Studio icon");
    let pixels =
        ColorImage::from_rgba_unmultiplied([icon.width as usize, icon.height as usize], &icon.rgba);
    let options = TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..TextureOptions::LINEAR
    };
    let handle = ctx.load_texture("studio-mark", pixels, options);
    ctx.data_mut(|data| data.insert_temp(id, handle.clone()));
    handle
}

pub fn show(ui: &mut Ui, size: f32) {
    ui.image((texture(ui.ctx()).id(), Vec2::splat(size)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_mark_is_transparent_and_cached() {
        let icon = eframe::icon_data::from_png_bytes(PNG).unwrap();
        assert_eq!((icon.width, icon.height), (256, 256));
        assert_eq!(icon.rgba[3], 0);
        let ctx = Context::default();
        assert_eq!(texture(&ctx).id(), texture(&ctx).id());
    }

    #[test]
    fn windows_contains_both_icon_groups() {
        for group in [RESOURCE, 2] {
            for edge in [16, 24, 32, 48, 256] {
                assert!(tray_icon::Icon::from_resource(group, Some((edge, edge))).is_ok());
            }
        }
    }
}
