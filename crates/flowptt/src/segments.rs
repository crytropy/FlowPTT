use gpui::{
    App, Axis, InteractiveElement, ParentElement, SharedString, StatefulInteractiveElement, Styled,
    px,
};
use gpui_kit::base::{Radio, RadioGroup};
use gpui_kit::component::ActiveTheme;

const INSET: f32 = 2.0;
const CHOSEN_TINT: f32 = 0.14;

pub(crate) struct Choice<T> {
    pub value: T,
    pub name: &'static str,
    pub accessible_name: SharedString,
    pub is_chosen: bool,
}

pub(crate) fn choice_group(title: &'static str) -> RadioGroup {
    RadioGroup::new(title)
        .axis(Axis::Horizontal)
        .aria_label(title)
        .flex()
        .items_center()
}

pub(crate) fn choice_button(
    accessible_name: impl Into<SharedString>,
    is_chosen: bool,
    choose: impl Fn(&mut App) + 'static,
) -> Radio {
    let accessible_name = accessible_name.into();
    Radio::new(accessible_name.clone())
        .accessibility_label(accessible_name)
        .checked(is_chosen)
        .on_change(move |_, _, _, cx| choose(cx))
        .cursor_default()
        .flex()
        .items_center()
        .justify_center()
        .border_1()
        .text_sm()
}

pub(crate) fn segments<T: Copy + 'static>(
    title: &'static str,
    choices: impl IntoIterator<Item = Choice<T>>,
    choose: impl Fn(T, &mut App) + Clone + 'static,
    cx: &App,
) -> RadioGroup {
    let theme = cx.theme();
    let buttons = choices.into_iter().map(|choice| {
        let choose = choose.clone();
        let (surface, text) = if choice.is_chosen {
            (theme.foreground.opacity(CHOSEN_TINT), theme.foreground)
        } else {
            (theme.transparent, theme.muted_foreground)
        };
        let (hovered, ring) = (theme.foreground, theme.ring);
        choice_button(choice.accessible_name, choice.is_chosen, move |cx| {
            choose(choice.value, cx);
        })
        .flex_1()
        .h_7()
        .px_3()
        .rounded(theme.radius)
        .border_color(theme.transparent)
        .bg(surface)
        .text_color(text)
        .hover(move |style| style.text_color(hovered))
        .focus_visible(move |style| style.border_color(ring))
        .child(choice.name)
    });
    choice_group(title)
        .p(px(INSET))
        .gap(px(INSET))
        .rounded(theme.radius_lg)
        .bg(theme.secondary)
        .children(buttons.collect::<Vec<_>>())
}
