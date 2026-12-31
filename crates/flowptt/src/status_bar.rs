use gpui::{IntoElement, Rems, Styled, rems};
use gpui_kit::component::status_bar::StatusBar;

use crate::bundled_font;

pub const HEIGHT: Rems = rems(2.0);

pub fn status_bar(text: impl IntoElement) -> StatusBar {
    StatusBar::new()
        .w_full()
        .h(HEIGHT)
        .flex_shrink_0()
        .font_family(bundled_font::FAMILY)
        .left(text)
}
