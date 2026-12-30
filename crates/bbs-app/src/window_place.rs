use gpui::{Pixels, Size, px, size};
use serde::{Deserialize, Serialize};

use crate::titled_window::TITLE_BAR_HEIGHT;

pub const SMALLEST_SIZE: Size<Pixels> = size(px(240.0), px(200.0));
pub const FIRST_SIZE_IN_LIVE_MODE: Size<Pixels> = size(px(360.0), px(600.0));
const TITLE_BAR_TO_GRAB: f32 = 4.0 * TITLE_BAR_HEIGHT;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowPlace {
    #[serde(rename = "x")]
    pub left_in_pixels: i32,
    #[serde(rename = "y")]
    pub top_in_pixels: i32,
    #[serde(rename = "width")]
    pub width_at_100_percent: i32,
    #[serde(rename = "height")]
    pub height_at_100_percent: i32,
}

impl WindowPlace {
    pub fn size(&self) -> Size<Pixels> {
        size(
            px(self.width_at_100_percent as f32),
            px(self.height_at_100_percent as f32),
        )
        .max(&SMALLEST_SIZE)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Area {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub fn title_bar(&self, scale_factor: f32) -> Self {
        Self {
            bottom: self.top + in_pixels(TITLE_BAR_HEIGHT, scale_factor),
            ..*self
        }
    }

    pub fn within_reach_on(self, screen: Self, scale_factor: f32) -> Self {
        let title_bar = self.title_bar(scale_factor);
        let across = title_bar.right.min(screen.right) - title_bar.left.max(screen.left);
        let down = title_bar.bottom.min(screen.bottom) - title_bar.top.max(screen.top);
        let enough = in_pixels(TITLE_BAR_TO_GRAB, scale_factor).min(self.width());
        if across >= enough && down >= title_bar.height() / 2 {
            return self;
        }
        let width = self.width().min(screen.width());
        let height = self.height().min(screen.height());
        let left = self.left.clamp(screen.left, screen.right - width);
        let top = self.top.clamp(screen.top, screen.bottom - height);
        Self {
            left,
            top,
            right: left + width,
            bottom: top + height,
        }
    }
}

pub(crate) fn in_pixels(length: f32, scale_factor: f32) -> i32 {
    (length * scale_factor).round() as i32
}
