use gpui::{Context, EntityInputHandler, TestAppContext, Window};
use gpui_kit::component::input::InputState;

use crate::comment_prompts::{CommentPrompts, Offers};
use crate::live_mode::{TOGGLE, live, long_thread};
use crate::long_page::Site;
use crate::{Client, LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY};

impl Client<'_> {
    fn in_the_comment_box<T>(
        &mut self,
        act: impl FnOnce(&mut InputState, &mut Window, &mut Context<InputState>) -> T,
    ) -> T {
        let field = self.live.read_with(self.cx, |live, cx| {
            let live = live.live_mode().expect("live mode is on").read(cx);
            live.comment_box().read(cx).field().clone()
        });
        let result = self
            .cx
            .update(|window, cx| field.update(cx, |field, cx| act(field, window, cx)));
        self.cx.run_until_parked();
        result
    }

    pub(crate) fn compose_in_the_comment_box(&mut self, text: &str) {
        let end = text.encode_utf16().count();
        self.in_the_comment_box(|field, window, cx| {
            field.replace_and_mark_text_in_range(None, text, Some(end..end), window, cx);
        });
    }

    pub(crate) fn confirm_in_the_comment_box(&mut self, text: &str) {
        self.in_the_comment_box(|field, window, cx| {
            field.replace_text_in_range(None, text, window, cx);
        });
    }

    pub(crate) fn typed(&mut self) -> String {
        self.cx.run_until_parked();
        self.in_the_comment_box(|field, _, _| field.value().to_string())
    }

    pub(crate) fn is_composing_a_comment(&mut self) -> bool {
        self.in_the_comment_box(|field, _, _| field.is_composing())
    }
}

#[gpui::test]
fn keys_the_input_method_lets_through_while_composing_do_nothing(cx: &mut TestAppContext) {
    let mut pager = long_thread();
    pager.prompts = Some(CommentPrompts::offering(Offers::EveryKind));
    let site = Site::with(pager);
    let mut client = live(&site, cx);
    client.cx.simulate_input("a");
    client.compose_in_the_comment_box("ㄏㄠ");
    let listed = client.listed();
    for key in [
        "enter",
        "escape",
        "up",
        "down",
        "left",
        "right",
        "pageup",
        "pagedown",
        "home",
        "end",
        "tab",
        "backspace",
    ] {
        client.cx.simulate_keystrokes(key);
        client.settle();
        assert_eq!(client.typed(), "aㄏㄠ", "{key}");
        assert!(client.is_composing_a_comment(), "{key}");
        assert_eq!(client.listed(), listed, "{key}");
        assert!(client.is_live(), "{key}");
    }
    assert_eq!(site.sent_since_entering(), b"");

    client.confirm_in_the_comment_box("好");
    assert_eq!(client.typed(), "a好");
    assert!(!client.is_composing_a_comment());
}

#[gpui::test]
fn leaving_live_mode_leaves_no_composition_to_the_site(cx: &mut TestAppContext) {
    let site = Site::with(long_thread());
    let mut client = live(&site, cx);
    client.compose_in_the_comment_box("好");
    client.cx.simulate_keystrokes(TOGGLE);
    assert!(!client.is_live());
    assert!(!client.accepts_text_input());
    client.confirm("好");
    client.next_frame();
    client.next_frame();
    assert!(client.accepts_text_input());
    client.keep_running_for(LONG_ENOUGH_TO_NOTICE_UNWANTED_ACTIVITY);
    assert_eq!(site.sent_since_entering(), b"");
}
