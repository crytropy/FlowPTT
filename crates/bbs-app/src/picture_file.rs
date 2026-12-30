use std::{io::Cursor, sync::Arc};

use gpui::RenderImage;
use image::{
    DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, RgbaImage, metadata::Orientation,
};

use crate::{picture_download::NotOpened, picture_size::PixelSize};

pub fn size_of(file: &[u8], most_pixels: u64) -> Result<PixelSize, NotOpened> {
    let mut decoder = decoder_of(file)?;
    let (width, height) = decoder.dimensions();
    let stored = PixelSize { width, height };
    if stored.count() > most_pixels {
        return Err(NotOpened::TooLarge);
    }
    let is_on_its_side = matches!(
        decoder.orientation(),
        Ok(Orientation::Rotate90
            | Orientation::Rotate270
            | Orientation::Rotate90FlipH
            | Orientation::Rotate270FlipH)
    );
    Ok(if is_on_its_side {
        PixelSize {
            width: height,
            height: width,
        }
    } else {
        stored
    })
}

pub fn draw(file: &[u8], size: PixelSize) -> Result<Arc<RenderImage>, NotOpened> {
    let mut decoder = decoder_of(file)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(broken)?;
    picture.apply_orientation(orientation);
    let picture = resized(picture.into_rgba8(), size);
    Ok(Arc::new(RenderImage::new(vec![Frame::new(as_drawn(
        picture,
    ))])))
}

pub fn is_a_gif(file: &[u8]) -> bool {
    image::guess_format(file).is_ok_and(|format| format == ImageFormat::Gif)
}

pub fn bytes_in(image: &RenderImage) -> u64 {
    (0..image.frame_count())
        .filter_map(|frame| image.as_bytes(frame))
        .map(|bytes| bytes.len() as u64)
        .sum()
}

fn decoder_of(file: &[u8]) -> Result<impl ImageDecoder, NotOpened> {
    ImageReader::new(Cursor::new(file))
        .with_guessed_format()
        .map_err(|_| NotOpened::Broken)?
        .into_decoder()
        .map_err(broken)
}

pub fn resized(picture: RgbaImage, size: PixelSize) -> RgbaImage {
    if picture.dimensions() == (size.width, size.height) {
        picture
    } else {
        image::imageops::thumbnail(&picture, size.width, size.height)
    }
}

pub fn as_drawn(mut picture: RgbaImage) -> RgbaImage {
    for pixel in picture.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    picture
}

fn broken(error: image::ImageError) -> NotOpened {
    tracing::warn!("a picture could not be read: {error}");
    NotOpened::Broken
}
