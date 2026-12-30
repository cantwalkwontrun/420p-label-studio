//! Convert an image to solid black and white, compositing transparency onto white.
use image::{Rgba, RgbaImage};

#[cfg(test)]
pub fn threshold(image: &image::DynamicImage, cutoff: u8) -> RgbaImage {
    let mut result = image.to_rgba8();
    threshold_in_place(&mut result, cutoff);
    result
}

pub(crate) fn threshold_in_place(image: &mut RgbaImage, cutoff: u8) {
    for pixel in image.pixels_mut() {
        let [r, g, b, a] = pixel.0;
        let luminance = (u32::from(r) * 2126 + u32::from(g) * 7152 + u32::from(b) * 722) / 10000;
        let on_white = (luminance * u32::from(a) + 255 * (255 - u32::from(a))) / 255;
        let value = if on_white < u32::from(cutoff) { 0 } else { 255 };
        *pixel = Rgba([value, value, value, 255]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::DynamicImage;

    #[test]
    fn cutoff_is_exclusive_after_compositing_and_reuses_storage() {
        let mut pixels = RgbaImage::from_raw(2, 1, vec![0, 0, 0, 127, 0, 0, 0, 128]).unwrap();
        let original = pixels.as_ptr();
        threshold_in_place(&mut pixels, 128);
        assert_eq!(pixels.as_ptr(), original);
        assert_eq!(pixels.get_pixel(0, 0).0, [255; 4]);
        assert_eq!(pixels.get_pixel(1, 0).0, [0, 0, 0, 255]);
    }

    #[test] fn transparent_black_is_white_and_gray_thresholds() {
        let mut image = RgbaImage::new(3, 1);
        image.put_pixel(0, 0, Rgba([0, 0, 0, 0]));
        image.put_pixel(1, 0, Rgba([64, 64, 64, 255]));
        image.put_pixel(2, 0, Rgba([192, 192, 192, 255]));
        let out = threshold(&DynamicImage::ImageRgba8(image), 128);
        assert_eq!(out.get_pixel(0, 0).0, [255, 255, 255, 255]);
        assert_eq!(out.get_pixel(1, 0).0, [0, 0, 0, 255]);
        assert_eq!(out.get_pixel(2, 0).0, [255, 255, 255, 255]);
    }
}
