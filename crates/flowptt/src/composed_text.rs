use gpui::{
    App, Entity, EntityInputHandler, Focusable, IntoElement, Pixels, Styled, Window, canvas,
};
use gpui_kit::component::input::InputState;

use crate::{composed_cell::tell_the_input_method, paint_plan::PixelRect};

pub fn keep_candidates_off_the_text_in(field: &Entity<InputState>) -> impl IntoElement + use<> {
    let field = field.clone();
    canvas(
        |_, _, _| (),
        move |_, (), window, cx| {
            if let Some(text) = composed_in(&field, window, cx) {
                window.on_next_frame(move |window, _| {
                    if window.is_window_active() {
                        tell_the_input_method(text, window);
                    }
                });
            }
        },
    )
    .absolute()
    .size_0()
}

fn composed_in(field: &Entity<InputState>, window: &mut Window, cx: &mut App) -> Option<PixelRect> {
    if !field.focus_handle(cx).is_focused(window) {
        return None;
    }
    let text = field.update(cx, |field, cx| {
        let composed = field.marked_text_range(window, cx)?;
        let everything = field.text_bounds()?;
        let text = field.bounds_for_range(composed, everything, window, cx)?;
        Some(text.intersect(&field.input_bounds()))
    })?;
    let scale_factor = window.scale_factor();
    let outward = |start: Pixels, end: Pixels| {
        let start = (f32::from(start) * scale_factor).floor() as i32;
        let end = (f32::from(end) * scale_factor).ceil() as i32;
        (start, end - start)
    };
    let (x, width) = outward(text.left(), text.right());
    let (y, height) = outward(text.top(), text.bottom());
    Some(PixelRect {
        x,
        y,
        width,
        height,
    })
}
