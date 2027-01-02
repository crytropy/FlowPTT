use gpui::{
    AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, Styled, Window, div,
};
use gpui_kit::component::{
    ActiveTheme,
    input::{InputEvent, InputState, NumberInput},
};

use super::{
    SettingsPage,
    controls::{Row, group},
    fixed_sizes,
};
use crate::settings::SECONDS_BETWEEN_UPDATES;

pub(super) fn seconds_input(
    seconds: u16,
    window: &mut Window,
    cx: &mut Context<SettingsPage>,
) -> Entity<InputState> {
    let input = cx.new(|cx| {
        InputState::new(window, cx)
            .default_value(seconds.to_string())
            .step(1.0)
            .min(f64::from(*SECONDS_BETWEEN_UPDATES.start()))
            .max(f64::from(*SECONDS_BETWEEN_UPDATES.end()))
    });
    cx.subscribe(&input, |page, _, event, cx| {
        if matches!(event, InputEvent::Change)
            && let Some(seconds) = page.typed_seconds(cx)
        {
            page.store.update(cx, |store, cx| {
                store.change(
                    |settings| settings.live.seconds_between_updates = seconds,
                    cx,
                );
            });
        }
    })
    .detach();
    input
}

impl SettingsPage {
    pub(super) fn live_mode(&self, cx: &App) -> AnyElement {
        let live = self.store.read(cx).settings().live;
        let font_size = self.dropdown(
            "字級",
            fixed_sizes(Some(live.font_size)),
            |settings| settings.live.font_size.to_string().into(),
            |settings, size| {
                if let Ok(size) = size.parse() {
                    settings.live.font_size = size;
                }
            },
            cx,
        );
        let times = self.switch(
            "顯示時間",
            |settings| settings.live.shows_times,
            |settings, shows| settings.live.shows_times = shows,
            cx,
        );
        let seconds = NumberInput::new(&self.seconds)
            .accessibility_label("更新間隔")
            .suffix(
                div()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("秒"),
            )
            .flex_none()
            .w_32()
            .font_family(cx.theme().mono_font_family.clone());
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(group(
                "更新",
                [Row::new("更新間隔")
                    .description(format!(
                        "{} 到 {} 秒，過快可能被站方限速",
                        SECONDS_BETWEEN_UPDATES.start(),
                        SECONDS_BETWEEN_UPDATES.end()
                    ))
                    .control(seconds)],
                cx,
            ))
            .child(group(
                "推文清單",
                [
                    Row::new("字級").control(font_size),
                    Row::new("顯示時間").control(times),
                ],
                cx,
            ))
            .into_any_element()
    }

    pub(super) fn show_the_saved_seconds(&self, window: &mut Window, cx: &mut Context<Self>) {
        let saved = self.store.read(cx).settings().live.seconds_between_updates;
        if self.typed_seconds(cx).is_some_and(|typed| typed != saved) {
            self.seconds.update(cx, |input, cx| {
                input.set_value(saved.to_string(), window, cx);
            });
        }
    }

    fn typed_seconds(&self, cx: &App) -> Option<u16> {
        let typed: f64 = self.seconds.read(cx).value().parse().ok()?;
        let (shortest, longest) = SECONDS_BETWEEN_UPDATES.into_inner();
        Some((typed.round() as u16).clamp(shortest, longest))
    }
}
