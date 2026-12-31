use image::{Rgba, RgbaImage};
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap, CreateCompatibleDC,
    DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};

const DARK: u8 = 128;

pub fn picture_of_the_screen(area: RECT) -> RgbaImage {
    let (width, height) = (area.right - area.left, area.bottom - area.top);
    let mut pixels = vec![0; (width * height * 4) as usize];
    let mut layout = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    unsafe {
        let screen = GetDC(None);
        let copy = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, width, height);
        let usual = SelectObject(copy, bitmap.into());
        BitBlt(
            copy,
            0,
            0,
            width,
            height,
            Some(screen),
            area.left,
            area.top,
            SRCCOPY | CAPTUREBLT,
        )
        .unwrap();
        SelectObject(copy, usual);
        let rows = GetDIBits(
            copy,
            bitmap,
            0,
            height as u32,
            Some(pixels.as_mut_ptr().cast()),
            &mut layout,
            DIB_RGB_COLORS,
        );
        assert_eq!(rows, height, "Windows gives every row of the picture");
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(copy);
        ReleaseDC(None, screen);
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = u8::MAX;
    }
    RgbaImage::from_raw(width as u32, height as u32, pixels).unwrap()
}

pub fn share_that_changed(before: &RgbaImage, after: &RgbaImage) -> f32 {
    let changed = before
        .pixels()
        .zip(after.pixels())
        .filter(|(before, after)| before != after)
        .count();
    changed as f32 / before.pixels().len() as f32
}

pub fn share_of_the_writing_gone(before: &RgbaImage, after: &RgbaImage) -> f32 {
    let is_dark = |pixel: &Rgba<u8>| pixel.0[..3].iter().all(|channel| *channel < DARK);
    let writing = before
        .pixels()
        .zip(after.pixels())
        .filter(|(before, _)| is_dark(before));
    let gone = writing.clone().filter(|(_, after)| !is_dark(after)).count();
    gone as f32 / writing.count() as f32
}
