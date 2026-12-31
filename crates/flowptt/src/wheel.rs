use gpui::{App, Hitbox, ScrollDelta, ScrollEvent, Window};

use crate::grid_placement::GridPlacement;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowsTurned {
    Smoothly(f64),
    Exactly(f64),
}

pub fn follow_the_wheel(
    placement: GridPlacement,
    hitbox: Hitbox,
    window: &mut Window,
    scroll: impl Fn(RowsTurned, &mut App) + 'static,
) {
    window.on_mouse_event(move |event: &ScrollEvent, phase, window, cx| {
        if !phase.bubble() || !hitbox.should_handle_scroll(window) {
            return;
        }
        let rows = match event.delta {
            ScrollDelta::Lines(lines) => RowsTurned::Smoothly(-f64::from(lines.y)),
            ScrollDelta::Pixels(pixels) => {
                let rows = pixels.y / placement.length(placement.metrics.line_height);
                RowsTurned::Exactly(-f64::from(rows))
            }
        };
        scroll(rows, cx);
    });
}
