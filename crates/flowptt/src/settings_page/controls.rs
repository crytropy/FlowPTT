use gpui::{
    Anchor, AnyElement, App, Div, FontWeight, IntoElement, ParentElement, SharedString, Styled,
    div, prelude::FluentBuilder,
};
use gpui_kit::component::{
    ActiveTheme,
    button::Button,
    label::Label,
    menu::{DropdownMenu, PopupMenuItem},
    switch::Switch,
};

use super::SettingsPage;
use crate::settings::Settings;

pub(super) struct Row {
    title: SharedString,
    description: Option<SharedString>,
    control: Option<AnyElement>,
}

impl Row {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: None,
            control: None,
        }
    }

    pub fn description(mut self, description: impl Into<SharedString>) -> Self {
        self.description = Some(description.into());
        self
    }

    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    fn draw(self, is_first: bool, cx: &App) -> Div {
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_x_4()
            .gap_y_2()
            .min_h_12()
            .px_3()
            .py_2()
            .when(!is_first, |row| {
                row.border_t_1().border_color(cx.theme().border)
            })
            .child(
                div()
                    .flex_1()
                    .min_w_24()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(Label::new(self.title).text_sm())
                    .when_some(self.description, |texts, description| {
                        texts.child(
                            Label::new(description)
                                .text_xs()
                                .text_color(cx.theme().muted_foreground),
                        )
                    }),
            )
            .children(self.control)
    }
}

pub(super) fn group(title: &'static str, rows: impl IntoIterator<Item = Row>, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(group_title(title))
        .child(
            div()
                .flex()
                .flex_col()
                .border_1()
                .border_color(cx.theme().border)
                .rounded(cx.theme().radius_lg)
                .children(
                    rows.into_iter()
                        .enumerate()
                        .map(|(index, row)| row.draw(index == 0, cx)),
                ),
        )
}

pub(crate) fn group_title(title: impl Into<SharedString>) -> Label {
    Label::new(title)
        .text_sm()
        .font_weight(FontWeight::SEMIBOLD)
}

impl SettingsPage {
    pub(super) fn dropdown(
        &self,
        title: &'static str,
        options: Vec<(SharedString, SharedString)>,
        value: fn(&Settings) -> SharedString,
        choose: fn(&mut Settings, &str),
        cx: &App,
    ) -> impl IntoElement + use<> {
        let chosen = value(self.store.read(cx).settings());
        let shown = options
            .iter()
            .find(|(value, _)| *value == chosen)
            .map_or_else(|| chosen.clone(), |(_, name)| name.clone());
        let store = self.store.clone();
        Button::new(title)
            .outline()
            .label(shown.clone())
            .accessibility_label(format!("{title}: {shown}"))
            .dropdown_caret(true)
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                options
                    .iter()
                    .fold(menu, |menu, (value, name)| {
                        let (store, value) = (store.clone(), value.clone());
                        menu.item(
                            PopupMenuItem::new(name.clone())
                                .checked(value == chosen)
                                .on_click(move |_, _, cx| {
                                    store.update(cx, |store, cx| {
                                        store.change(|settings| choose(settings, &value), cx);
                                    });
                                }),
                        )
                    })
                    .scrollable(true)
            })
    }

    pub(super) fn switch(
        &self,
        title: &'static str,
        value: fn(&Settings) -> bool,
        choose: fn(&mut Settings, bool),
        cx: &App,
    ) -> Switch {
        let store = self.store.clone();
        Switch::new(title)
            .accessibility_label(title)
            .checked(value(self.store.read(cx).settings()))
            .on_change(move |chosen, _, cx| {
                store.update(cx, |store, cx| {
                    store.change(|settings| choose(settings, *chosen), cx);
                });
            })
    }
}
