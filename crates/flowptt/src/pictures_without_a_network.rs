use std::{io::Cursor, sync::Arc};

use futures::future::BoxFuture;
use gpui::http_client::{AsyncBody, HttpClient, Request, Response, Url, http::HeaderValue};
use image::{
    Delay, Frame, ImageFormat, Rgb, RgbImage, Rgba, RgbaImage,
    codecs::gif::{GifEncoder, Repeat},
};

const SIDE: u32 = 900;
const GIF_SIZE: (u32, u32) = (600, 290);
const GIF_FRAMES: u32 = 136;
const GIF_DELAY_IN_MILLIS: u32 = 70;
const FASTEST_ENCODING: i32 = 30;

pub struct PicturesWithoutANetwork {
    file: Option<Arc<[u8]>>,
}

impl PicturesWithoutANetwork {
    pub fn always(file: Vec<u8>) -> Arc<Self> {
        Arc::new(Self {
            file: Some(file.into()),
        })
    }

    pub fn made_up() -> Arc<Self> {
        Arc::new(Self { file: None })
    }
}

impl HttpClient for PicturesWithoutANetwork {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, gpui::Result<Response<AsyncBody>>> {
        let file = self.file.clone();
        Box::pin(async move {
            let file = match file {
                Some(file) => file.to_vec(),
                None if request.uri().path().ends_with(".gif") => gif()?,
                None => picture_made_from(&request.uri().to_string())?,
            };
            Ok(Response::new(AsyncBody::from(file)))
        })
    }
}

fn picture_made_from(address: &str) -> gpui::Result<Vec<u8>> {
    let seed = address
        .bytes()
        .fold(7_u32, |seed, byte| seed.wrapping_mul(31) + u32::from(byte));
    let picture = RgbImage::from_fn(SIDE, SIDE, |x, y| {
        let wave = |step: u32| ((x * step + y * (seed % 7 + 1) + seed) / 3 % 256) as u8;
        Rgb([wave(1), wave(2), wave(3)])
    });
    let mut file = Cursor::new(Vec::new());
    picture.write_to(&mut file, ImageFormat::Jpeg)?;
    Ok(file.into_inner())
}

fn gif() -> gpui::Result<Vec<u8>> {
    let mut file = Vec::new();
    let mut encoder = GifEncoder::new_with_speed(&mut file, FASTEST_ENCODING);
    encoder.set_repeat(Repeat::Infinite)?;
    for frame in 0..GIF_FRAMES {
        let picture = RgbaImage::from_fn(GIF_SIZE.0, GIF_SIZE.1, |x, y| {
            let wave = |step: u32| ((x + y * step + frame * 5) % 256) as u8;
            Rgba([wave(1), wave(2), wave(3), 255])
        });
        let delay = Delay::from_numer_denom_ms(GIF_DELAY_IN_MILLIS, 1);
        encoder.encode_frame(Frame::from_parts(picture, 0, 0, delay))?;
    }
    drop(encoder);
    Ok(file)
}
