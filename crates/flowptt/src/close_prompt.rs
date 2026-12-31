use std::rc::Rc;

use gpui::{App, Div, InteractiveElement, ParentElement, SharedString, Window, div};
use gpui_kit::component::{
    WindowExt,
    button::{Button, ButtonVariants},
    dialog::{DialogFooter, DialogId},
};

use semver::Version;

use crate::dialog_buttons::{KEY_CONTEXT, let_enter_press_the_focused_one};

pub const PROMPT: &str = "close-prompt";
pub const CLOSE_BUTTON: &str = "close-window";
pub const KEEP_OPEN_BUTTON: &str = "keep-window-open";

#[derive(Clone)]
pub struct Question {
    title: &'static str,
    text: SharedString,
    agree: &'static str,
}

impl Question {
    pub fn to_close() -> Self {
        Self {
            title: "關閉視窗？",
            text: "關掉視窗會中斷連線。".into(),
            agree: "關閉",
        }
    }

    pub fn to_update_to(version: &Version) -> Self {
        Self {
            title: "關閉並更新？",
            text: format!("更新至 v{version} 會中斷連線並重新開啟程式。").into(),
            agree: "更新並重開",
        }
    }
}

fn found_by_its_text(text: SharedString) -> Div {
    let selector = text.clone();
    div()
        .debug_selector(move || selector.to_string())
        .child(text)
}

pub fn ask_to_close(
    question: Question,
    on_answered: impl Fn(&mut App) + 'static,
    before_closing: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> DialogId {
    let_enter_press_the_focused_one(cx);
    let on_answered = Rc::new(on_answered);
    let before_closing = Rc::new(before_closing);
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let on_kept_open = on_answered.clone();
        let on_answered = on_answered.clone();
        let before_closing = before_closing.clone();
        dialog
            .title(found_by_its_text(question.title.into()))
            .child(
                div()
                    .debug_selector(|| PROMPT.to_owned())
                    .child(found_by_its_text(question.text.clone())),
            )
            .footer(
                div().key_context(KEY_CONTEXT).child(
                    DialogFooter::new()
                        .child(
                            Button::new(KEEP_OPEN_BUTTON)
                                .label("取消")
                                .debug_selector(|| KEEP_OPEN_BUTTON.to_owned())
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    on_kept_open(cx);
                                }),
                        )
                        .child(
                            Button::new(CLOSE_BUTTON)
                                .danger()
                                .label(question.agree)
                                .debug_selector(|| CLOSE_BUTTON.to_owned())
                                .on_click(move |_, window, cx| {
                                    before_closing(window, cx);
                                    window.remove_window();
                                }),
                        ),
                ),
            )
            .on_ok(|_, _, _| false)
            .on_close(move |_, _, cx| on_answered(cx))
    })
}
