#[cfg(windows)]
use std::{cell::Cell, rc::Rc};

use gpui::{App, Pixels, Size, Window};

use crate::window_place::{FIRST_SIZE_IN_LIVE_MODE, WindowPlace, in_pixels};

#[cfg(windows)]
mod on_windows;

pub struct FloatingWindow(Platform);

enum Platform {
    #[cfg(windows)]
    Windows(on_windows::Handle, Rc<Cell<Option<on_windows::Before>>>),
    Elsewhere {
        size_before: Size<Pixels>,
    },
}

impl FloatingWindow {
    #[cfg_attr(not(windows), expect(unused_variables))]
    pub fn float(remembered: Option<WindowPlace>, window: &mut Window, cx: &mut App) -> Self {
        #[cfg(windows)]
        if let Some(handle) = crate::win32_handle::win32_handle(window) {
            let before = Rc::new(Cell::new(None));
            let floated = before.clone();
            cx.spawn(async move |_| floated.set(on_windows::float(handle, remembered)))
                .detach();
            return Self(Platform::Windows(handle, before));
        }
        let size_before = window.bounds().size;
        window.resize(remembered.map_or(FIRST_SIZE_IN_LIVE_MODE, |place| place.size()));
        Self(Platform::Elsewhere { size_before })
    }

    pub fn place(&self, window: &Window) -> Option<WindowPlace> {
        match &self.0 {
            #[cfg(windows)]
            Platform::Windows(handle, before) => on_windows::place(*handle, before.get()?),
            Platform::Elsewhere { .. } => {
                let bounds = window.bounds();
                let at_scale = |length: Pixels, scale| in_pixels(length.into(), scale);
                let scale_factor = window.scale_factor();
                Some(WindowPlace {
                    left_in_pixels: at_scale(bounds.origin.x, scale_factor),
                    top_in_pixels: at_scale(bounds.origin.y, scale_factor),
                    width_at_100_percent: at_scale(bounds.size.width, 1.0),
                    height_at_100_percent: at_scale(bounds.size.height, 1.0),
                })
            }
        }
    }

    #[cfg_attr(not(windows), expect(unused_variables))]
    pub fn sink(self, window: &mut Window, cx: &mut App) {
        match self.0 {
            #[cfg(windows)]
            Platform::Windows(handle, before) => cx
                .spawn(async move |_| {
                    if let Some(before) = before.take() {
                        on_windows::sink(handle, before);
                    }
                })
                .detach(),
            Platform::Elsewhere { size_before } => window.resize(size_before),
        }
    }
}
