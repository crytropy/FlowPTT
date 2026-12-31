use std::{collections::VecDeque, ops::Range};

use gpui::{
    App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable, InteractiveElement,
    IntoElement, ParentElement, Render, SharedString, Styled, Subscription, Window, div,
    prelude::FluentBuilder,
};
use gpui_kit::component::{
    Selectable, Sizable,
    button::{Button, ButtonGroup, ButtonVariants},
    input::{Input, InputEvent, InputState, Paste, Undo},
};

#[cfg(windows)]
use crate::composed_text;
use crate::{
    bundled_font,
    comment::CommentKind,
    comment_sending::{
        Draft, LONGEST_NAME, columns_of, columns_of_a_character, most_columns_with_a_name_of,
    },
    keys::text_to_send,
    live_window,
    site::Encoding,
};

pub const COMMENT_FIELD: &str = "comment-field";
pub const PUSH_BUTTON: &str = "comment-push";
pub const BOO_BUTTON: &str = "comment-boo";
pub const ARROW_BUTTON: &str = "comment-arrow";

const fn button_of(kind: CommentKind) -> &'static str {
    match kind {
        CommentKind::Push => PUSH_BUTTON,
        CommentKind::Boo => BOO_BUTTON,
        CommentKind::Arrow => ARROW_BUTTON,
    }
}

pub struct EnterPressed;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unsent {
    pub kind: CommentKind,
    pub text: String,
}

impl Unsent {
    pub fn starts_like(&self, content: &str) -> bool {
        let without_spaces = |text: &str| -> String { text.split_whitespace().collect() };
        without_spaces(&self.text).starts_with(&without_spaces(content))
    }
}

impl From<Draft> for Unsent {
    fn from(draft: Draft) -> Self {
        Self {
            kind: draft.kind,
            text: draft.text,
        }
    }
}

pub struct CommentBox {
    field: Entity<InputState>,
    kind: CommentKind,
    text_that_fits: String,
    most_columns: usize,
    held_back: VecDeque<Unsent>,
    is_undoing: bool,
    _follows_the_field: [Subscription; 2],
}

impl EventEmitter<EnterPressed> for CommentBox {}

impl CommentBox {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("打完按 Enter 送出推文"));
        Self {
            _follows_the_field: [
                cx.subscribe(&field, |_, _, event, cx| {
                    if matches!(event, InputEvent::PressEnter { .. }) {
                        cx.emit(EnterPressed);
                    }
                }),
                cx.observe_in(&field, window, |this, _, window, cx| {
                    this.follow_the_field(window, cx);
                }),
            ],
            field,
            kind: CommentKind::Push,
            text_that_fits: String::new(),
            most_columns: most_columns_with_a_name_of(LONGEST_NAME),
            held_back: VecDeque::new(),
            is_undoing: false,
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

    pub fn most_columns(&self) -> usize {
        self.most_columns
    }

    pub fn set_most_columns(&mut self, columns: usize, cx: &mut Context<Self>) {
        if self.most_columns != columns {
            self.most_columns = columns;
            cx.notify();
        }
    }

    pub fn without_code(&self, encoding: Encoding, cx: &App) -> Vec<char> {
        text_to_send(&self.text(cx), encoding).without_code
    }

    pub fn leave_out(&mut self, characters: &[char], window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text(cx).replace(characters, "");
        self.write(text, window, cx);
    }

    pub fn take(
        &mut self,
        encoding: Encoding,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Draft> {
        let text = self.text(cx);
        if columns_of(text.trim()) > self.most_columns {
            return None;
        }
        let draft = Draft::new(self.kind, &text, encoding)?;
        self.write(String::new(), window, cx);
        Some(draft)
    }

    pub fn put_back(&mut self, unsent: Unsent, cx: &mut Context<Self>) {
        self.held_back.push_back(unsent);
        self.field.update(cx, |_, cx| cx.notify());
    }

    pub fn holds_text_back(&self) -> bool {
        !self.held_back.is_empty()
    }

    pub fn is_empty(&self) -> bool {
        self.text_that_fits.is_empty() && self.held_back.is_empty()
    }

    pub fn unsent(&self) -> impl Iterator<Item = Unsent> {
        let written = Unsent {
            kind: self.kind,
            text: self.text_that_fits.clone(),
        };
        std::iter::once(written)
            .chain(self.held_back.iter().cloned())
            .filter(|unsent| !unsent.text.trim().is_empty())
    }

    fn write(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.text_that_fits.clone_from(&text);
        self.field
            .update(cx, |field, cx| field.set_value(text, window, cx));
        cx.notify();
    }

    fn follow_the_field(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.field.read(cx);
        if field.is_composing() {
            return;
        }
        let (text, caret) = (field.value(), field.cursor());
        if text.is_empty()
            && let Some(unsent) = self.held_back.pop_front()
        {
            self.kind = unsent.kind;
            self.write(unsent.text, window, cx);
            return;
        }
        if *text == *self.text_that_fits {
            return;
        }
        let is_undoing = std::mem::take(&mut self.is_undoing);
        let excess = excess(&self.text_that_fits, &text, caret, self.most_columns);
        if let Some(excess) = excess {
            if is_undoing {
                window.dispatch_action(Box::new(Undo), cx);
                return;
            }
            self.text_that_fits = [&text[..excess.start], &text[excess.end..]].concat();
            self.field.update(cx, |field, cx| {
                field.set_selected_range(excess, cx);
                field.replace("", window, cx);
            });
        } else {
            self.text_that_fits = text.to_string();
        }
        cx.notify();
    }

    fn room(&self) -> impl IntoElement + use<> {
        let columns = columns_of(&self.text_that_fits);
        let room = match self.most_columns.checked_sub(columns) {
            Some(left) => format!("剩 {left} 欄"),
            None => format!("超過 {} 欄", columns - self.most_columns),
        };
        let selector = room.clone();
        div()
            .debug_selector(move || selector)
            .flex_shrink_0()
            .text_sm()
            .child(room)
    }

    fn kinds(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        ButtonGroup::new("comment-kind")
            .small()
            .children(CommentKind::ALL.map(|kind| {
                let selector = button_of(kind);
                Button::new(selector)
                    .label(kind.mark().to_string())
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
                    this.kind = CommentKind::ALL[*index];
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
            .capture_action(cx.listener(|this, _: &Undo, _, _| this.is_undoing = true))
            .on_action(cx.listener(|this, _: &Undo, _, _| this.is_undoing = false))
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
            .child(self.room())
            .child(self.kinds(cx))
    }
}

fn excess(before: &str, now: &str, caret: usize, most_columns: usize) -> Option<Range<usize>> {
    let columns = columns_of(now);
    if columns <= most_columns.max(columns_of(before)) {
        return None;
    }
    let after_the_caret = &now[caret..];
    let end = if before.ends_with(after_the_caret) {
        caret
    } else {
        now.len()
    };
    let kept_after = now.len() - end;
    let start = now[..end]
        .char_indices()
        .zip(before[..before.len() - kept_after].chars())
        .find(|((_, new), old)| new != old)
        .map_or_else(
            || end.min(before.len() - kept_after),
            |((index, _), _)| index,
        );
    let mut over = columns - most_columns;
    let mut cut = end;
    for (index, character) in now[start..end].char_indices().rev() {
        if over == 0 {
            break;
        }
        cut = start + index;
        over = over.saturating_sub(columns_of_a_character(character));
    }
    (cut < end).then_some(cut..end)
}
