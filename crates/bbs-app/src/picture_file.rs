use std::{io::Cursor, sync::Arc};

use gpui::RenderImage;
use image::{
    AnimationDecoder, DynamicImage, Frame, ImageDecoder, ImageFormat, ImageReader, Limits,
    RgbaImage, codecs::gif::GifDecoder, metadata::Orientation,
};

use crate::{picture_download::NotOpened, picture_size::PixelSize};

const BYTES_PER_PIXEL: u64 = 4;
const MOST_PIXELS_PLAYED: u64 = 500_000_000;
const MOST_FRAMES_PLAYED: u64 = 2_000;
const CANVASES_NEEDED_FOR_A_FRAME: u64 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Animation {
    Plays { most_bytes: u64 },
    StaysOnTheFirstFrame,
}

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

pub fn draw(
    file: &[u8],
    size: PixelSize,
    animation: Animation,
) -> Result<Arc<RenderImage>, NotOpened> {
    if let Animation::Plays { most_bytes } = animation
        && is_a_gif(file)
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

pub fn is_a_gif(file: &[u8]) -> bool {
    image::guess_format(file).is_ok_and(|format| format == ImageFormat::Gif)
}

pub fn bytes_in(image: &RenderImage) -> u64 {
    (0..image.frame_count())
        .filter_map(|frame| image.as_bytes(frame))
        .map(|bytes| bytes.len() as u64)
        .sum()
}

pub fn most_frames(canvas: PixelSize, size: PixelSize, most_bytes: u64) -> u64 {
    (most_bytes / (size.count() * BYTES_PER_PIXEL).max(1))
        .min(MOST_PIXELS_PLAYED / canvas.count().max(1))
        .min(MOST_FRAMES_PLAYED)
}

fn every_frame(
    file: &[u8],
    size: PixelSize,
    most_bytes: u64,
) -> Result<Option<Vec<Frame>>, NotOpened> {
    let mut decoder = GifDecoder::new(Cursor::new(file)).map_err(broken)?;
    let (width, height) = decoder.dimensions();
    let canvas = PixelSize { width, height };
    let mut limits = Limits::default();
    limits.max_alloc = Some(canvas.count() * BYTES_PER_PIXEL * CANVASES_NEEDED_FOR_A_FRAME);
    decoder.set_limits(limits).map_err(broken)?;
    let most_frames = most_frames(canvas, size, most_bytes);
    let mut frames = Vec::new();
    for frame in decoder.into_frames() {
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

fn resized(picture: RgbaImage, size: PixelSize) -> RgbaImage {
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
