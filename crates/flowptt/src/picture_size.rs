use serde::{Deserialize, Serialize};

use crate::paint_plan::CellMetrics;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PictureSize {
    Normal,
    Small,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelSize {
    pub width: u32,
    pub height: u32,
}

impl PictureSize {
    pub const ALL: [Self; 3] = [Self::Normal, Self::Small, Self::Off];

    pub fn room_for_a_video(self, metrics: CellMetrics) -> Option<PixelSize> {
        let PixelSize { width, height } = self.most_room(metrics)?;
        Some(PixelSize {
            width: width * 4 / 5,
            height,
        })
    }

    pub fn most_room(self, metrics: CellMetrics) -> Option<PixelSize> {
        let (columns, rows) = match self {
            Self::Normal => (40, 20),
            Self::Small => (28, 14),
            Self::Off => return None,
        };
        Some(PixelSize {
            width: (columns * metrics.cell_width) as u32,
            height: (rows * metrics.line_height) as u32,
        })
    }
}

impl PixelSize {
    pub fn count(self) -> u64 {
        u64::from(self.width) * u64::from(self.height)
    }

    pub fn shrunk_into(self, room: Self) -> Self {
        self.scaled_by(self.scale_to_fit(room).min(1.0))
    }

    pub fn fitted_into(self, room: Self) -> Self {
        self.scaled_by(self.scale_to_fit(room))
    }

    pub fn scaled_to_cover(self, room: Self) -> Self {
        let (across, down) = self.scales_to(room);
        self.scaled_by(across.max(down))
    }

    fn scale_to_fit(self, room: Self) -> f64 {
        let (across, down) = self.scales_to(room);
        across.min(down)
    }

    fn scales_to(self, room: Self) -> (f64, f64) {
        let ratio = |room: u32, side: u32| f64::from(room) / f64::from(side.max(1));
        (
            ratio(room.width, self.width),
            ratio(room.height, self.height),
        )
    }

    fn scaled_by(self, scale: f64) -> Self {
        let side = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
        Self {
            width: side(self.width),
            height: side(self.height),
        }
    }

    pub fn covering(self, other: Self) -> Self {
        Self {
            width: self.width.max(other.width),
            height: self.height.max(other.height),
        }
    }
}
