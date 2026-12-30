use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use gpui_kit::component::{
    Selectable, Sizable,
    button::{Button, ButtonGroup, ButtonVariants},
    input::{Input, InputEvent, InputState, Paste},
};

#[cfg(windows)]
use crate::composed_text;
use crate::{
    bundled_font, comment::CommentKind, comment_sending::Draft, live_window, site::Encoding,
};

pub const COMMENT_FIELD: &str = "comment-field";
pub const PUSH_BUTTON: &str = "comment-push";
pub const BOO_BUTTON: &str = "comment-boo";
pub const ARROW_BUTTON: &str = "comment-arrow";

const KINDS: [(CommentKind, &str, &str); 3] = [
    (CommentKind::Push, PUSH_BUTTON, "推"),
    (CommentKind::Boo, BOO_BUTTON, "噓"),
    (CommentKind::Arrow, ARROW_BUTTON, "→"),
];

pub struct EnterPressed;

pub struct CommentBox {
    field: Entity<InputState>,
    kind: CommentKind,
    _follows_the_field: Subscription,
}

impl EventEmitter<EnterPressed> for CommentBox {}

impl CommentBox {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("打完按 Enter 送出推文"));
        Self {
            _follows_the_field: cx.subscribe(&field, |_, _, event, cx| {
                if matches!(event, InputEvent::PressEnter { .. }) {
                    cx.emit(EnterPressed);
                }
            }),
            field,
            kind: CommentKind::Push,
        }
    }

    pub fn field(&self) -> &Entity<InputState> {
        &self.field
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.field.read(cx).value()
    }

    pub fn has_the_keyboard(&self, window: &Window, cx: &App) -> bool {
        self.focus_handle(cx).is_focused(window)
    }

    pub fn is_composing(&self, cx: &App) -> bool {
        self.field.read(cx).is_composing()
    }

    pub fn take(
        &mut self,
        encoding: Encoding,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Draft> {
        let draft = Draft::new(self.kind, &self.text(cx), encoding)?;
        self.field
            .update(cx, |field, cx| field.set_value("", window, cx));
        Some(draft)
    }

    fn kinds(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        ButtonGroup::new("comment-kind")
            .small()
            .children(KINDS.map(|(kind, selector, mark)| {
                Button::new(selector)
                    .label(mark)
                    .map(|button| {
                        if self.kind == kind {
                            button.primary().selected(true)
                        } else {
                            button.outline()
                        }
                    })
                    .debug_selector(move || selector.to_owned())
            }))
            .on_click(cx.listener(|this, clicked: &Vec<usize>, _, cx| {
                if let Some(index) = clicked.first() {
                    this.kind = KINDS[*index].0;
                    cx.notify();
                }
            }))
    }
}

impl Focusable for CommentBox {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl Render for CommentBox {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap_2()
            .p_2()
            .font_family(bundled_font::FAMILY)
            .on_action(cx.listener(|_, _: &live_window::Paste, window, cx| {
                window.dispatch_action(Box::new(Paste), cx);
            }))
            .child(
                div()
                    .debug_selector(|| COMMENT_FIELD.to_owned())
                    .flex_1()
                    .min_w_0()
                    .child(Input::new(&self.field).small())
                    .map(|field| {
                        #[cfg(windows)]
                        let field = field
                            .child(composed_text::keep_candidates_off_the_text_in(&self.field));
                        field
                    }),
            )
            .child(self.kinds(cx))
    }
}
