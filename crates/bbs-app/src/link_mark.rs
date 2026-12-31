use std::ops::Range;

use crate::picture_download::Progress;

pub const RED: u32 = 0xff_0000;
pub const ORANGE: u32 = 0xff_8000;
pub const GREEN: u32 = 0x00_ff00;
pub const GREY: u32 = 0x44_4444;
const BYTES_PER_PASS: u64 = 512 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkMark {
    Plain,
    NotShown,
    Loading(Progress),
}

impl LinkMark {
    pub fn lines(self, width: i32) -> Vec<(Range<i32>, u32)> {
        match self {
            Self::Plain => vec![(0..width, RED)],
            Self::NotShown => vec![(0..width, ORANGE)],
            Self::Loading(progress) => {
                let green = loaded_part(progress, width);
                let mut lines = vec![
                    (0..green.start, GREY),
                    (green.clone(), GREEN),
                    (green.end..width, GREY),
                ];
                lines.retain(|(part, _)| !part.is_empty());
                lines
            }
        }
    }
}

fn loaded_part(Progress { read, whole }: Progress, width: i32) -> Range<i32> {
    let share_of = |part: u64, whole: u64, length: i32| {
        (part.min(whole) as f64 / whole as f64 * f64::from(length)).round() as i32
    };
    match whole {
        _ if read == 0 => 0..0,
        Some(whole) => 0..share_of(read, whole.max(1), width),
        None => {
            let moving = width / 4;
            let end = share_of(read % BYTES_PER_PASS, BYTES_PER_PASS, width + moving);
            (end - moving).max(0)..end.min(width)
        }
    }
}
