use gpui::{Pixels, Size};
use windows::{
    Win32::{
        Foundation::RECT,
        Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromRect},
        UI::{
            HiDpi::GetDpiForWindow,
            WindowsAndMessaging::{
                GWL_EXSTYLE, GetClientRect, GetForegroundWindow, GetWindowLongPtrW,
                GetWindowPlacement, GetWindowRect, HWND_NOTOPMOST, HWND_TOPMOST, IsIconic,
                IsZoomed, SW_SHOWMAXIMIZED, SW_SHOWMINNOACTIVE, SW_SHOWNORMAL, SWP_NOACTIVATE,
                SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPlacement, SetWindowPos, ShowWindow,
                USER_DEFAULT_SCREEN_DPI, WINDOW_EX_STYLE, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
                WS_EX_TOPMOST,
            },
        },
    },
    core::{Error, Result},
};

use crate::window_place::{Area, FIRST_SIZE_IN_LIVE_MODE, WindowPlace, in_pixels};

pub use windows::Win32::Foundation::HWND as Handle;

const MOVES_UNTIL_THE_SCALE_IS_THAT_OF_THE_SCREEN: usize = 3;

#[derive(Clone, Copy)]
pub struct Before {
    area: Area,
    scale_factor: f32,
    was_maximized: bool,
    frame_while_floating: (i32, i32),
}

pub fn float(window: Handle, remembered: Option<WindowPlace>) -> Option<Before> {
    logged(float_and_remember(window, remembered))
}

pub fn place(window: Handle, before: Before) -> Option<WindowPlace> {
    logged(area_when_restored(window)).map(|area| {
        let scale_factor = scale_factor(window);
        let (beside, below) = if is_restored(window) {
            logged(frame(window)).unwrap_or(before.frame_while_floating)
        } else {
            before.frame_while_floating
        };
        let whole = |length: i32| (length as f32 / scale_factor).round() as i32;
        WindowPlace {
            left_in_pixels: area.left,
            top_in_pixels: area.top,
            width_at_100_percent: whole(area.width() - beside),
            height_at_100_percent: whole(area.height() - below),
        }
    })
}

pub fn sink(window: Handle, before: Before) {
    logged(put_back(window, before));
}

fn logged<T>(result: Result<T>) -> Option<T> {
    result
        .inspect_err(|error| tracing::error!("could not place the window for live mode: {error}"))
        .ok()
}

fn float_and_remember(window: Handle, remembered: Option<WindowPlace>) -> Result<Before> {
    let area = area_when_restored(window)?;
    let mut before = Before {
        area,
        scale_factor: scale_factor(window),
        was_maximized: unsafe { IsZoomed(window) }.as_bool(),
        frame_while_floating: (0, 0),
    };
    restore(window);
    let corner = remembered.map_or((area.left, area.top), |place| {
        (place.left_in_pixels, place.top_in_pixels)
    });
    let size = remembered.map_or(FIRST_SIZE_IN_LIVE_MODE, |place| place.size());
    logged(move_to(window, corner, |scale_factor| {
        with_the_frame(window, size, scale_factor)
    }));
    logged(put_in_order(window, HWND_TOPMOST));
    before.frame_while_floating = logged(frame(window)).unwrap_or_default();
    Ok(before)
}

fn put_back(window: Handle, before: Before) -> Result<()> {
    let in_front = unsafe { GetForegroundWindow() };
    put_in_order(window, HWND_NOTOPMOST)?;
    if unsafe { IsIconic(window) }.as_bool() {
        return put_back_once_restored(window, before);
    }
    restore(window);
    move_to(
        window,
        (before.area.left, before.area.top),
        |scale_factor| {
            let ratio = scale_factor / before.scale_factor;
            Ok((
                in_pixels(before.area.width() as f32, ratio),
                in_pixels(before.area.height() as f32, ratio),
            ))
        },
    )?;
    if before.was_maximized {
        let _ = unsafe { ShowWindow(window, SW_SHOWMAXIMIZED) };
    }
    go_behind(window, in_front)
}

fn go_behind(window: Handle, in_front: Handle) -> Result<()> {
    if in_front.is_invalid() || in_front == window || is_on_top(in_front) {
        return Ok(());
    }
    put_in_order(window, in_front)
}

fn is_on_top(window: Handle) -> bool {
    let style = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) };
    WINDOW_EX_STYLE(style as u32).contains(WS_EX_TOPMOST)
}

fn put_back_once_restored(window: Handle, before: Before) -> Result<()> {
    let mut placement = placement(window)?;
    placement.showCmd = SW_SHOWMINNOACTIVE.0 as u32;
    placement.rcNormalPosition = rect_of(before.area);
    if before.was_maximized {
        placement.flags |= WPF_RESTORETOMAXIMIZED;
    } else {
        placement.flags &= !WPF_RESTORETOMAXIMIZED;
    }
    unsafe { SetWindowPlacement(window, &placement) }
}

fn move_to(
    window: Handle,
    (left, top): (i32, i32),
    size_at: impl Fn(f32) -> Result<(i32, i32)>,
) -> Result<()> {
    for _ in 0..MOVES_UNTIL_THE_SCALE_IS_THAT_OF_THE_SCREEN {
        let scale_factor = scale_factor(window);
        let (width, height) = size_at(scale_factor)?;
        let wanted = Area {
            left,
            top,
            right: left + width,
            bottom: top + height,
        };
        let screen = nearest_screen(wanted.title_bar(scale_factor))?;
        let wanted = wanted.within_reach_on(screen, scale_factor);
        if area(window)? == wanted {
            break;
        }
        unsafe {
            SetWindowPos(
                window,
                None,
                wanted.left,
                wanted.top,
                wanted.width(),
                wanted.height(),
                SWP_NOZORDER | SWP_NOACTIVATE,
            )?;
        }
    }
    Ok(())
}

fn put_in_order(window: Handle, after: Handle) -> Result<()> {
    let in_place = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
    unsafe { SetWindowPos(window, Some(after), 0, 0, 0, 0, in_place) }
}

fn is_restored(window: Handle) -> bool {
    unsafe { !IsZoomed(window).as_bool() && !IsIconic(window).as_bool() }
}

fn restore(window: Handle) {
    if !is_restored(window) {
        let _ = unsafe { ShowWindow(window, SW_SHOWNORMAL) };
    }
}

fn placement(window: Handle) -> Result<WINDOWPLACEMENT> {
    let mut placement = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe { GetWindowPlacement(window, &mut placement)? };
    Ok(placement)
}

fn area(window: Handle) -> Result<Area> {
    let mut outer = RECT::default();
    unsafe { GetWindowRect(window, &mut outer)? };
    Ok(area_of(outer))
}

fn area_when_restored(window: Handle) -> Result<Area> {
    if is_restored(window) {
        area(window)
    } else {
        Ok(area_of(placement(window)?.rcNormalPosition))
    }
}

fn frame(window: Handle) -> Result<(i32, i32)> {
    let outer = area(window)?;
    let mut client = RECT::default();
    unsafe { GetClientRect(window, &mut client)? };
    Ok((outer.width() - client.right, outer.height() - client.bottom))
}

fn with_the_frame(window: Handle, size: Size<Pixels>, scale_factor: f32) -> Result<(i32, i32)> {
    let (beside, below) = frame(window)?;
    Ok((
        in_pixels(size.width.into(), scale_factor) + beside,
        in_pixels(size.height.into(), scale_factor) + below,
    ))
}

fn scale_factor(window: Handle) -> f32 {
    let dpi = unsafe { GetDpiForWindow(window) };
    dpi as f32 / USER_DEFAULT_SCREEN_DPI as f32
}

fn nearest_screen(to: Area) -> Result<Area> {
    let mut monitor = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    unsafe {
        let nearest = MonitorFromRect(&rect_of(to), MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(nearest, &mut monitor).as_bool() {
            return Err(Error::from_thread());
        }
    }
    Ok(area_of(monitor.rcWork))
}

fn area_of(rect: RECT) -> Area {
    Area {
        left: rect.left,
        top: rect.top,
        right: rect.right,
        bottom: rect.bottom,
    }
}

fn rect_of(area: Area) -> RECT {
    RECT {
        left: area.left,
        top: area.top,
        right: area.right,
        bottom: area.bottom,
    }
}
