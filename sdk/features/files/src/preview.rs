//! Small pictures of pictures, for lists.

use std::io::Cursor;
use std::path::Path;

use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, Rgb, RgbImage};

const LONGEST_SIDE: u32 = 512;
/// What the server takes.
const LARGEST: usize = 200_000;

/// A JPEG, the right way up and without anything the camera wrote into the picture. `None` for what
/// isn't a picture we can read. This may take a second.
pub fn of(path: &Path) -> Option<Vec<u8>> {
    let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(20_000);
    limits.max_image_height = Some(20_000);
    // Enough for the largest cameras in phones, and little enough for the phones.
    limits.max_alloc = Some(300 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turned = decoder.orientation().ok()?;
    let picture = DynamicImage::from_decoder(decoder).ok()?;
    let mut small = if picture.width().max(picture.height()) > LONGEST_SIDE {
        picture.thumbnail(LONGEST_SIDE, LONGEST_SIDE)
    } else {
        picture
    };
    small.apply_orientation(turned);
    let small = on_white(small);
    [80, 50, 20].into_iter().find_map(|quality| {
        let mut jpeg = Cursor::new(Vec::new());
        small
            .write_with_encoder(JpegEncoder::new_with_quality(&mut jpeg, quality))
            .ok()?;
        Some(jpeg.into_inner()).filter(|jpeg| jpeg.len() <= LARGEST)
    })
}

/// JPEG has no transparency, and would show it black.
fn on_white(picture: DynamicImage) -> RgbImage {
    if !picture.color().has_alpha() {
        return picture.into_rgb8();
    }
    let picture = picture.into_rgba8();
    RgbImage::from_fn(picture.width(), picture.height(), |x, y| {
        let [red, green, blue, alpha] = picture.get_pixel(x, y).0.map(u32::from);
        Rgb([red, green, blue].map(|color| ((color * alpha + 255 * (255 - alpha)) / 255) as u8))
    })
}

#[cfg(test)]
mod tests {
    use image::{ImageFormat, Rgba, RgbaImage};

    use super::*;

    fn preview(name: &str, bytes: &[u8]) -> Option<RgbImage> {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        let jpeg = of(&path)?;
        assert!(jpeg.starts_with(&[0xFF, 0xD8, 0xFF]) && jpeg.len() <= LARGEST);
        Some(image::load_from_memory(&jpeg).unwrap().into_rgb8())
    }

    fn encoded(picture: &DynamicImage, format: ImageFormat) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        picture.write_to(&mut bytes, format).unwrap();
        bytes.into_inner()
    }

    /// Left red, right blue.
    fn two_colors(width: u32, height: u32) -> DynamicImage {
        let picture = RgbImage::from_fn(width, height, |x, _| {
            Rgb(if x < width / 2 { [250, 0, 0] } else { [0, 0, 250] })
        });
        picture.into()
    }

    #[test]
    fn every_kind_of_picture_gets_smaller() {
        for format in [ImageFormat::Jpeg, ImageFormat::Png, ImageFormat::WebP, ImageFormat::Gif] {
            // The name says nothing.
            let small = preview("file", &encoded(&two_colors(2000, 1000), format)).unwrap();
            assert_eq!(small.dimensions(), (512, 256), "{format:?}");
            assert!(small.get_pixel(10, 100).0[0] > 200 && small.get_pixel(500, 100).0[2] > 200);
        }
        let tiny = preview("a.png", &encoded(&two_colors(20, 10), ImageFormat::Png)).unwrap();
        assert_eq!(tiny.dimensions(), (20, 10));
    }

    #[test]
    fn a_photo_is_turned_the_right_way_up_and_loses_what_the_camera_wrote() {
        let photo = encoded(&two_colors(1000, 500), ImageFormat::Jpeg);
        // "Turn me clockwise", as phones write it.
        let exif = b"\xFF\xE1\x00\x22Exif\0\0II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0\x06\0\0\0\0\0\0\0";
        let turned = [&photo[..2], exif, &photo[2..]].concat();
        let small = preview("a.jpg", &turned).unwrap();
        assert_eq!(small.dimensions(), (256, 512));
        assert!(small.get_pixel(100, 10).0[0] > 200, "red is on top");

        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.jpg");
        std::fs::write(&path, &turned).unwrap();
        let jpeg = of(&path).unwrap();
        assert!(!jpeg.windows(4).any(|part| part == b"Exif"));
    }

    #[test]
    fn what_is_transparent_becomes_white() {
        let empty: DynamicImage = RgbaImage::from_pixel(10, 10, Rgba([0, 0, 0, 0])).into();
        let small = preview("a.png", &encoded(&empty, ImageFormat::Png)).unwrap();
        assert!(small.get_pixel(5, 5).0.iter().all(|color| *color > 250));
    }

    #[test]
    fn what_is_not_a_picture_has_no_preview() {
        assert!(preview("a.jpg", b"not a picture").is_none());
        let broken = encoded(&two_colors(500, 500), ImageFormat::Png);
        assert!(preview("a.png", &broken[..broken.len() / 2]).is_none());
        // Says it is 30,000 pixels wide. Never even tried.
        let mut huge = encoded(&two_colors(10, 10), ImageFormat::Gif);
        huge[6..10].copy_from_slice(&[0x30, 0x75, 0x30, 0x75]);
        assert!(preview("a.gif", &huge).is_none());
    }
}
