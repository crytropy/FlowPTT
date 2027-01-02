use std::sync::Arc;

use anyhow::Result;
use gpui::{HeadlessAppContext, px, size};
use image::RgbaImage;

use super::{
    OnceLaidOut, Shot, TIME_TO_GIVE_UP_CONNECTING, TIME_TO_LIST_FONTS, act_once_laid_out, prepare,
    window_content,
};

pub fn capture(shot: Shot) -> Result<RgbaImage> {
    let text_system = gpui_platform::current_platform(true).text_system();
    let mut cx = HeadlessAppContext::with_platform(
        text_system,
        Arc::new(crate::icons::Icons),
        gpui_platform::current_headless_renderer,
    );
    cx.update(|cx| prepare(&shot, cx))?;
    let scale_factor = shot.scale_factor;
    let (width, height) = shot.size;
    let with_settings_page = shot.settings_page.is_some();
    let with_status_bar = shot.status_bar;
    let has_pictures = shot.picture.is_some();
    let mouse = shot.mouse;
    let logical = |device: u32| px(device as f32 / scale_factor);
    let once_laid_out = OnceLaidOut::default();
    let window = cx.open_window(size(logical(width), logical(height)), |window, cx| {
        window_content(shot, &once_laid_out, window, cx)
    })?;
    cx.simulate_window_scale_factor_change(window.into(), scale_factor);
    cx.run_until_parked();
    cx.update_window(window.into(), |_, window, cx| {
        act_once_laid_out(&once_laid_out, window, cx);
    })?;
    cx.run_until_parked();
    if has_pictures {
        for _ in 0..2 {
            cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
            cx.run_until_parked();
        }
    }
    if with_status_bar {
        cx.allow_parking();
        std::thread::sleep(TIME_TO_GIVE_UP_CONNECTING);
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
    }
    if with_settings_page {
        std::thread::sleep(TIME_TO_LIST_FONTS);
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
    }
    if let Some(mouse) = mouse {
        cx.update_window(window.into(), |_, window, cx| mouse.act(window, cx))?;
        cx.run_until_parked();
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
    }
    cx.capture_screenshot(window.into())
}
