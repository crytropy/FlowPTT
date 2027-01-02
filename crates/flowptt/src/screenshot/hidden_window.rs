use std::{cell::RefCell, rc::Rc, time::Duration};

use anyhow::{Context, Result, ensure};
use gpui::{
    AppContext, AsyncApp, Bounds, QuitMode, TitlebarOptions, WindowBounds, WindowOptions, point,
    px, size,
};
use image::RgbaImage;
use windows::Win32::{
    Foundation::{HWND, RECT},
    UI::WindowsAndMessaging::GetWindowRect,
};

use super::{
    OnceLaidOut, Shot, TIME_TO_GIVE_UP_CONNECTING, TIME_TO_LIST_FONTS, act_once_laid_out, prepare,
    window_content,
};
use crate::{
    grid_view::{INITIAL_HEIGHT, INITIAL_WIDTH},
    icons::Icons,
    win32_window::{change_scale, set_client_size, win32_handle},
};

const TIME_TO_OPEN_PICTURES: Duration = Duration::from_secs(2);

pub fn capture(shot: Shot) -> Result<RgbaImage> {
    let outcome = Rc::new(RefCell::new(None));
    let finished = outcome.clone();
    gpui_platform::application()
        .with_assets(Icons)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            cx.spawn(async move |cx| {
                let image = capture_hidden_window(shot, cx).await;
                finished.replace(Some(image));
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    outcome.take().context("GPUI quit before the capture")?
}

async fn capture_hidden_window(shot: Shot, cx: &mut AsyncApp) -> Result<RgbaImage> {
    let scale_factor = shot.scale_factor;
    let (width, height) = shot.size;
    let with_settings_page = shot.settings_page.is_some();
    let with_status_bar = shot.status_bar;
    let has_pictures = shot.picture.is_some();
    cx.update(|cx| prepare(&shot, cx))?;
    let mouse = shot.mouse;
    let options = WindowOptions {
        show: false,
        focus: false,
        titlebar: Some(TitlebarOptions {
            appears_transparent: shot.title_bar,
            ..Default::default()
        }),
        window_bounds: Some(WindowBounds::Windowed(Bounds {
            origin: point(px(0.0), px(0.0)),
            size: size(px(INITIAL_WIDTH), px(INITIAL_HEIGHT)),
        })),
        ..Default::default()
    };
    let once_laid_out = OnceLaidOut::default();
    let act = once_laid_out.clone();
    let window = cx
        .update(|cx| {
            cx.open_window(options, move |window, cx| {
                window_content(shot, &act, window, cx)
            })
        })
        .await?;
    let handle = window.update(cx, |_, window, _| win32_handle(window))??;
    let wanted = (width as i32, height as i32);
    set_scale_factor(handle, scale_factor)?;
    set_client_size(handle, wanted)?;
    cx.update_window(window.into(), |_, window, cx| {
        act_once_laid_out(&once_laid_out, window, cx);
    })?;
    if has_pictures {
        cx.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
        cx.background_executor().timer(TIME_TO_OPEN_PICTURES).await;
    }
    if with_status_bar {
        cx.background_executor()
            .timer(TIME_TO_GIVE_UP_CONNECTING)
            .await;
    }
    if with_settings_page {
        cx.background_executor().timer(TIME_TO_LIST_FONTS).await;
    }
    if let Some(mouse) = mouse {
        cx.update_window(window.into(), |_, window, cx| mouse.act(window, cx))?;
        cx.background_executor().timer(TIME_TO_OPEN_PICTURES).await;
    }
    let image = cx.update_window(window.into(), |_, window, cx| {
        window.draw(cx).clear(cx);
        window.render_to_image()
    })??;
    let captured = (image.width() as i32, image.height() as i32);
    ensure!(
        captured == wanted,
        "the window is {captured:?} pixels, not {wanted:?}"
    );
    Ok(image)
}

fn set_scale_factor(handle: HWND, scale_factor: f32) -> Result<()> {
    let mut bounds = RECT::default();
    unsafe { GetWindowRect(handle, &mut bounds)? };
    change_scale(handle, scale_factor, bounds);
    Ok(())
}
