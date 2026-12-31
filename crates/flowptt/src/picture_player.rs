use std::{io::Cursor, sync::Arc, thread, time::Duration};

use async_channel::{Receiver, Sender};
use gpui::RenderImage;
use image::{AnimationDecoder, Frame, ImageDecoder, Limits, codecs::gif::GifDecoder};

use crate::{
    picture_file::{as_drawn, is_a_gif, resized},
    picture_size::PixelSize,
};

pub const MOST_PIXELS_PLAYED: u64 = 4_000_000;
const FRAMES_READ_AHEAD: usize = 2;
const BYTES_PER_PIXEL: u64 = 4;
const CANVASES_NEEDED_FOR_A_FRAME: u64 = 3;
const SHORTEST_DELAY: Duration = Duration::from_millis(20);
const DELAY_WITHOUT_ONE: Duration = Duration::from_millis(100);

pub struct PlayedFrame {
    pub image: Arc<RenderImage>,
    pub delay: Duration,
}

pub fn play(
    file: Arc<[u8]>,
    original: PixelSize,
    size: PixelSize,
) -> Option<Receiver<PlayedFrame>> {
    if !is_a_gif(&file) || original.count() > MOST_PIXELS_PLAYED {
        return None;
    }
    let (played, frames) = async_channel::bounded(FRAMES_READ_AHEAD);
    let started = thread::Builder::new()
        .name("gif".to_owned())
        .spawn(move || play_again_and_again(&file, size, &played));
    if let Err(error) = started {
        tracing::error!("could not play a picture: {error}");
        return None;
    }
    Some(frames)
}

fn play_again_and_again(file: &[u8], size: PixelSize, played: &Sender<PlayedFrame>) {
    loop {
        match play_once(file, size, played) {
            Ok(frames) if frames > 1 => {}
            Ok(_) => return,
            Err(error) => {
                tracing::warn!("a picture stopped playing: {error}");
                return;
            }
        }
    }
}

fn play_once(
    file: &[u8],
    size: PixelSize,
    played: &Sender<PlayedFrame>,
) -> image::ImageResult<usize> {
    let mut decoder = GifDecoder::new(Cursor::new(file))?;
    let (width, height) = decoder.dimensions();
    let canvas = PixelSize { width, height };
    let mut limits = Limits::default();
    limits.max_alloc = Some(canvas.count() * BYTES_PER_PIXEL * CANVASES_NEEDED_FOR_A_FRAME);
    decoder.set_limits(limits)?;
    let mut count = 0;
    for frame in decoder.into_frames() {
        let Ok(frame) = frame else {
            break;
        };
        let delay = shown_for(Duration::from(frame.delay()));
        let picture = as_drawn(resized(frame.into_buffer(), size));
        let image = Arc::new(RenderImage::new(vec![Frame::new(picture)]));
        if played.send_blocking(PlayedFrame { image, delay }).is_err() {
            return Ok(0);
        }
        count += 1;
    }
    Ok(count)
}

fn shown_for(delay: Duration) -> Duration {
    if delay < SHORTEST_DELAY {
        DELAY_WITHOUT_ONE
    } else {
        delay
    }
}
