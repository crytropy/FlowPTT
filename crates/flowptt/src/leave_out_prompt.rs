use std::rc::Rc;

use gpui::{
    App, FocusHandle, InteractiveElement, ParentElement, StatefulInteractiveElement, Styled,
    Window, div, px,
};
use gpui_kit::component::{
    WindowExt,
    button::{Button, ButtonVariants},
    dialog::{DialogFooter, DialogId},
};

use crate::{
    dialog_buttons::{KEY_CONTEXT, let_enter_press_the_focused_one},
    pasted_text::names_of,
};

pub const PROMPT: &str = "leave-out-prompt";
pub const LEAVE_OUT_BUTTON: &str = "leave-out";
pub const CANCEL_BUTTON: &str = "leave-nothing-out";
const TALLEST_LIST: f32 = 200.0;

pub struct Wording {
    title: &'static str,
    question: &'static str,
    agree: &'static str,
}

pub const PASTING: Wording = Wording {
    title: "有些字貼不上去",
    question: "Big5-UAO 沒有下面這些字。要去掉它們，只貼其他的字嗎？在你決定之前什麼都不會送出。",
    agree: "去掉這些字再貼上",
};

pub const SENDING_A_COMMENT: Wording = Wording {
    title: "有些字送不出去",
    question: "Big5-UAO 沒有下面這些字。要去掉它們，只送出其他的字嗎？在你決定之前，這則推文不會送出。",
    agree: "去掉這些字再送出",
};

pub fn ask_to_leave_out(
    without_code: &[char],
    wording: &'static Wording,
    focus_afterwards: FocusHandle,
    go_on_with_the_rest: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> DialogId {
    let_enter_press_the_focused_one(cx);
    let names = names_of(without_code);
    let go_on_with_the_rest = Rc::new(go_on_with_the_rest);
    window.open_alert_dialog(cx, move |dialog, _, _| {
        let (shown, names) = (names.clone(), names.clone());
        let go_on_with_the_rest = go_on_with_the_rest.clone();
        let focus_afterwards = focus_afterwards.clone();
        dialog
            .title(wording.title)
            .description(wording.question)
            .child(
                div()
                    .id(PROMPT)
                    .debug_selector(|| PROMPT.to_owned())
                    .max_h(px(TALLEST_LIST))
                    .overflow_y_scroll()
                    .child(div().debug_selector(move || shown).child(names)),
            )
            .footer(
                div().key_context(KEY_CONTEXT).child(
                    DialogFooter::new()
                        .child(
                            Button::new(CANCEL_BUTTON)
                                .label("取消")
                                .debug_selector(|| CANCEL_BUTTON.to_owned())
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new(LEAVE_OUT_BUTTON)
                                .primary()
                                .label(wording.agree)
                                .debug_selector(|| LEAVE_OUT_BUTTON.to_owned())
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    go_on_with_the_rest(window, cx);
                                }),
                        ),
                ),
            )
            .on_ok(|_, _, _| false)
            .on_close(move |_, window, cx| window.focus(&focus_afterwards, cx))
    })
}
