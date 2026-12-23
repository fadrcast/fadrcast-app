// SPDX-License-Identifier: AGPL-3.0-only
use fadrcast_core::{Error, Result};
use image::codecs::jpeg::JpegEncoder;
use image::{DynamicImage, ImageDecoder, ImageReader, Limits, RgbImage};
use lofty::file::TaggedFileExt;
use lofty::picture::PictureType;
use std::io::Cursor;
use std::path::Path;

/// Sides of the two sizes, in pixels: for a player, and for lists.
const LARGE: u32 = 800;
const SMALL: u32 = 160;
/// Bigger ones are not covers.
const MAX_BYTES: usize = 20 * 1024 * 1024;

/// An image made again from scratch, as JPEG: nothing of the original file is left.
#[derive(Debug)]
pub struct Cover {
    pub large: Vec<u8>,
    pub small: Vec<u8>,
}

/// The image inside an audio file, as it is.
pub fn read_cover(file: &Path) -> Option<Vec<u8>> {
    let tagged = lofty::probe::Probe::open(file).ok()?.guess_file_type().ok()?.read().ok()?;
    let pictures = || tagged.tags().iter().flat_map(|tag| tag.pictures());
    let picture =
        pictures().find(|picture| picture.pic_type() == PictureType::CoverFront).or_else(|| pictures().next());
    picture.map(|picture| picture.data().to_vec()).filter(|data| data.len() <= MAX_BYTES)
}

/// Check an image that comes from anywhere, and make both sizes of it.
pub fn render_cover(image: &[u8]) -> Result<Cover> {
    let unreadable = |e: image::ImageError| Error::Config(format!("not a readable image: {e}"));
    let mut reader = ImageReader::new(Cursor::new(image))
        .with_guessed_format()
        .map_err(|e| Error::Config(format!("not a readable image: {e}")))?;
    let mut limits = Limits::default();
    // A few bytes may describe a huge image.
    limits.max_image_width = Some(12_000);
    limits.max_image_height = Some(12_000);
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().map_err(unreadable)?;
    let orientation = decoder.orientation().map_err(unreadable)?;
    let mut image = DynamicImage::from_decoder(decoder).map_err(unreadable)?;
    image.apply_orientation(orientation);
    let large = shrink(&image, LARGE);
    let small = shrink(&large, SMALL);
    Ok(Cover { large: encode(&large)?, small: encode(&small)? })
}

fn shrink(image: &DynamicImage, side: u32) -> DynamicImage {
    if image.width() <= side && image.height() <= side { image.clone() } else { image.thumbnail(side, side) }
}

fn encode(image: &DynamicImage) -> Result<Vec<u8>> {
    // JPEG has no transparency: white behind it.
    let source = image.to_rgba8();
    let opaque = RgbImage::from_fn(source.width(), source.height(), |x, y| {
        let [red, green, blue, alpha] = source.get_pixel(x, y).0;
        let over = |colour: u8| ((u32::from(colour) * u32::from(alpha) + 255 * (255 - u32::from(alpha))) / 255) as u8;
        image::Rgb([over(red), over(green), over(blue)])
    });
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut bytes, 85)
        .encode_image(&opaque)
        .map_err(|e| Error::Config(format!("not a readable image: {e}")))?;
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageFormat, Rgba, RgbaImage};

    fn png(width: u32, height: u32, pixel: [u8; 4]) -> Vec<u8> {
        let mut bytes = Cursor::new(Vec::new());
        RgbaImage::from_pixel(width, height, Rgba(pixel)).write_to(&mut bytes, ImageFormat::Png).unwrap();
        bytes.into_inner()
    }

    #[test]
    fn a_cover_comes_in_two_sizes() {
        let cover = render_cover(&png(1600, 800, [255, 0, 0, 255])).unwrap();
        let size = |bytes: &[u8]| {
            let image = image::load_from_memory_with_format(bytes, ImageFormat::Jpeg).unwrap();
            (image.width(), image.height())
        };
        assert_eq!((size(&cover.large), size(&cover.small)), ((800, 400), (160, 80)));
        let cover = render_cover(&png(50, 50, [0, 0, 0, 0])).unwrap();
        assert_eq!(size(&cover.large), (50, 50), "never bigger than it was");
        let image = image::load_from_memory(&cover.large).unwrap().to_rgb8();
        assert!(image.get_pixel(25, 25).0.iter().all(|colour| *colour > 250), "transparent becomes white");
    }

    #[test]
    fn anything_else_is_refused() {
        assert!(render_cover(b"not an image").is_err());
        assert!(render_cover(b"<svg xmlns='http://www.w3.org/2000/svg'><script/></svg>").is_err());
        let mut huge = png(10, 10, [0; 4]);
        // The size is in the header: 100,000 pixels wide.
        huge[16..20].copy_from_slice(&100_000_u32.to_be_bytes());
        assert!(render_cover(&huge).is_err());
    }
}
