use std::{io::Cursor, sync::Arc};

use gpui::RenderImage;
use image::{
    AnimationDecoder, DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, RgbaImage,
    codecs::gif::GifDecoder, metadata::Orientation,
};

use crate::{picture_download::NotOpened, picture_size::Pixels};

const BYTES_PER_PIXEL: u64 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Animation {
    Plays { most_bytes: u64 },
    StaysOnTheFirstFrame,
}

pub fn size_of(file: &[u8], most_pixels: u64) -> Result<Pixels, NotOpened> {
    let mut decoder = decoder_of(file)?;
    let (width, height) = decoder.dimensions();
    let stored = Pixels { width, height };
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
        Pixels {
            width: height,
            height: width,
        }
    } else {
        stored
    })
}

pub fn draw(
    file: &[u8],
    size: Pixels,
    animation: Animation,
) -> Result<Arc<RenderImage>, NotOpened> {
    if let Animation::Plays { most_bytes } = animation
        && image::guess_format(file).is_ok_and(|format| format == ImageFormat::Gif)
        && let Some(frames) = every_frame(file, size, most_bytes)?
    {
        return Ok(Arc::new(RenderImage::new(frames)));
    }
    let mut decoder = decoder_of(file)?;
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut picture = DynamicImage::from_decoder(decoder).map_err(broken)?;
    picture.apply_orientation(orientation);
    let picture = resized(picture.into_rgba8(), size);
    Ok(Arc::new(RenderImage::new(vec![Frame::new(as_drawn(
        picture,
    ))])))
}

pub fn bytes_in(image: &RenderImage) -> u64 {
    (0..image.frame_count())
        .filter_map(|frame| image.as_bytes(frame))
        .map(|bytes| bytes.len() as u64)
        .sum()
}

fn every_frame(
    file: &[u8],
    size: Pixels,
    most_bytes: u64,
) -> Result<Option<Vec<Frame>>, NotOpened> {
    let most_frames = most_bytes / (size.count() * BYTES_PER_PIXEL).max(1);
    let mut frames = Vec::new();
    for frame in GifDecoder::new(Cursor::new(file))
        .map_err(broken)?
        .into_frames()
    {
        let Ok(frame) = frame else {
            break;
        };
        if frames.len() as u64 == most_frames {
            return Ok(None);
        }
        let delay = frame.delay();
        let picture = as_drawn(resized(frame.into_buffer(), size));
        frames.push(Frame::from_parts(picture, 0, 0, delay));
    }
    Ok((!frames.is_empty()).then_some(frames))
}

fn decoder_of(file: &[u8]) -> Result<impl ImageDecoder, NotOpened> {
    ImageReader::new(Cursor::new(file))
        .with_guessed_format()
        .map_err(|_| NotOpened::Broken)?
        .into_decoder()
        .map_err(broken)
}

fn resized(picture: RgbaImage, size: Pixels) -> RgbaImage {
    if picture.dimensions() == (size.width, size.height) {
        picture
    } else {
        image::imageops::thumbnail(&picture, size.width, size.height)
    }
}

fn as_drawn(mut picture: RgbaImage) -> RgbaImage {
    for pixel in picture.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    picture
}

fn broken(error: image::ImageError) -> NotOpened {
    tracing::warn!("a picture could not be read: {error}");
    NotOpened::Broken
}
