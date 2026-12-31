//! Screen frames: downscaled, timestamped and change-gated.

use base64::Engine;
use image::{imageops::FilterType, DynamicImage, GenericImageView, ImageBuffer, Rgba, RgbaImage};
use std::io::Cursor;
use std::time::SystemTime;

/// A frame as the model sees it.
#[derive(Clone)]
pub struct Frame {
    /// JPEG bytes of the (possibly downscaled) screenshot.
    pub jpeg: Vec<u8>,
    pub width: u32,
    pub height: u32,
    /// Multiply a screenshot pixel by these to get a screen point.
    pub scale_x: f64,
    pub scale_y: f64,
    /// Top-left of the captured display, in screen points (multi-monitor).
    pub origin_x: i32,
    pub origin_y: i32,
    pub captured_at: SystemTime,
    /// Small grayscale thumbnail, for change detection.
    pub thumb: Vec<u8>,
}

impl std::fmt::Debug for Frame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Frame").field("width", &self.width).field("height", &self.height).field("bytes", &self.jpeg.len()).finish()
    }
}

impl Frame {
    /// Build a frame from a full-resolution capture.
    ///
    /// `points_w`/`points_h` is the display size in screen points (logical
    /// pixels), which can differ from the capture on HiDPI screens.
    pub fn from_rgba(img: RgbaImage, points_w: u32, points_h: u32, origin: (i32, i32), max_width: u32) -> anyhow::Result<Self> {
        let dynimg = DynamicImage::ImageRgba8(img);
        let (w, h) = dynimg.dimensions();
        let scaled = if w > max_width && max_width > 0 {
            let nh = ((h as f64) * (max_width as f64) / (w as f64)).round() as u32;
            dynimg.resize_exact(max_width, nh.max(1), FilterType::Triangle)
        } else {
            dynimg
        };
        let (sw, sh) = scaled.dimensions();
        let thumb = thumbnail(&scaled);
        let mut jpeg = Vec::new();
        let rgb = scaled.to_rgb8();
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(Cursor::new(&mut jpeg), 78);
        enc.encode_image(&rgb)?;
        Ok(Frame {
            jpeg,
            width: sw,
            height: sh,
            scale_x: points_w as f64 / sw as f64,
            scale_y: points_h as f64 / sh as f64,
            origin_x: origin.0,
            origin_y: origin.1,
            captured_at: SystemTime::now(),
            thumb,
        })
    }

    pub fn base64(&self) -> String {
        base64::engine::general_purpose::STANDARD.encode(&self.jpeg)
    }

    pub fn data_url(&self) -> String {
        format!("data:image/jpeg;base64,{}", self.base64())
    }

    /// Screenshot pixel → screen point.
    pub fn to_screen(&self, x: i32, y: i32) -> (i32, i32) {
        (self.origin_x + (x as f64 * self.scale_x).round() as i32, self.origin_y + (y as f64 * self.scale_y).round() as i32)
    }

    /// Screen point → screenshot pixel.
    pub fn from_screen(&self, x: i32, y: i32) -> (i32, i32) {
        (((x - self.origin_x) as f64 / self.scale_x).round() as i32, ((y - self.origin_y) as f64 / self.scale_y).round() as i32)
    }

    /// How many thumbnail cells differ visibly (0 = same picture).
    pub fn distance(&self, other: &Frame) -> usize {
        self.thumb.iter().zip(&other.thumb).filter(|(a, b)| a.abs_diff(**b) > CELL_STEP).count()
    }

    /// The picture changed: a word typed in a field is enough.
    pub fn changed_from(&self, other: &Frame) -> bool {
        self.width != other.width || self.height != other.height || self.distance(other) >= CHANGE_CELLS
    }

    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && (x as u32) < self.width && (y as u32) < self.height
    }
}

const THUMB_W: u32 = 160;
const THUMB_H: u32 = 100;
/// Brightness step (0-255) that counts as a different cell.
const CELL_STEP: u8 = 5;
/// Cells that must differ. A blinking text cursor touches fewer.
const CHANGE_CELLS: usize = 3;

fn thumbnail(img: &DynamicImage) -> Vec<u8> {
    img.resize_exact(THUMB_W, THUMB_H, FilterType::Triangle).to_luma8().into_raw()
}

/// A synthetic desktop used by the demo and the tests: a window with a search
/// field and a Search button, so nothing real is ever captured.
pub fn demo_desktop(width: u32, height: u32, typed: &str) -> RgbaImage {
    let mut img: RgbaImage = ImageBuffer::from_fn(width, height, |x, y| {
        let t = (x + y) as f32 / (width + height) as f32;
        Rgba([(14.0 + 30.0 * t) as u8, (16.0 + 10.0 * t) as u8, (34.0 + 40.0 * t) as u8, 255])
    });
    let rect = |img: &mut RgbaImage, x0: u32, y0: u32, w: u32, h: u32, c: [u8; 4]| {
        for y in y0..(y0 + h).min(height) {
            for x in x0..(x0 + w).min(width) {
                img.put_pixel(x, y, Rgba(c));
            }
        }
    };
    let (ww, wh) = (width * 3 / 5, height * 3 / 5);
    let (wx, wy) = ((width - ww) / 2, (height - wh) / 2);
    rect(&mut img, wx, wy, ww, wh, [32, 34, 48, 255]);
    rect(&mut img, wx, wy, ww, 28, [44, 46, 64, 255]);
    // Search field and button.
    rect(&mut img, wx + 24, wy + 60, ww * 3 / 5, 36, [240, 242, 248, 255]);
    rect(&mut img, wx + 36 + ww * 3 / 5, wy + 60, ww / 5, 36, [124, 116, 255, 255]);
    // "Typed" text as dark blocks, so a changed field changes the hash.
    for (i, _) in typed.chars().take(40).enumerate() {
        rect(&mut img, wx + 32 + i as u32 * 9, wy + 70, 6, 16, [20, 20, 30, 255]);
    }
    img
}

/// Where the demo desktop's field and button are, in pixels of a `width`×`height` frame.
pub fn demo_targets(width: u32, height: u32) -> ((i32, i32), (i32, i32)) {
    let (ww, wh) = (width * 3 / 5, height * 3 / 5);
    let (wx, wy) = ((width - ww) / 2, (height - wh) / 2);
    let field = ((wx + 24 + ww * 3 / 10) as i32, (wy + 78) as i32);
    let button = ((wx + 36 + ww * 3 / 5 + ww / 10) as i32, (wy + 78) as i32);
    (field, button)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_and_change() {
        let a = Frame::from_rgba(demo_desktop(2560, 1600, ""), 1280, 800, (0, 0), 1280).unwrap();
        assert_eq!((a.width, a.height), (1280, 800));
        assert_eq!(a.to_screen(100, 100), (100, 100));
        let b = Frame::from_rgba(demo_desktop(2560, 1600, ""), 1280, 800, (0, 0), 640).unwrap();
        assert_eq!(b.to_screen(100, 100), (200, 200));
        assert_eq!(b.from_screen(200, 200), (100, 100));
        let c = Frame::from_rgba(demo_desktop(2560, 1600, ""), 1280, 800, (0, 0), 640).unwrap();
        assert!(!c.changed_from(&b));
        // One short word typed in a field is a change.
        let d = Frame::from_rgba(demo_desktop(2560, 1600, "Jev"), 1280, 800, (0, 0), 640).unwrap();
        assert!(d.changed_from(&b), "{}", d.distance(&b));
    }
}
