use std::{collections::VecDeque, ops::Range};

use gpui::{
    Anchor, App, AppContext, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement, IntoElement, ParentElement, Render, SharedString, Styled, Subscription,
    Window, div, prelude::FluentBuilder, px,
};
use gpui_kit::component::{
    ActiveTheme, Sizable,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState, Paste, Undo},
    menu::{DropdownMenu, PopupMenuItem},
};

#[cfg(windows)]
use crate::composed_text;
use crate::{
    comment::CommentKind,
    comment_sending::{
        Draft, LONGEST_NAME, columns_of, columns_of_a_character, most_columns_with_a_name_of,
    },
    keys::text_to_send,
    live_window,
    site::Encoding,
};

pub const COMMENT_FIELD: &str = "comment-field";
pub const COMMENT_COLUMNS: &str = "comment-columns";
pub const COMMENT_KIND_BUTTON: &str = "comment-kind";
const WARNING_COLUMNS: usize = 10;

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

    fn room(&self, cx: &App) -> impl IntoElement + use<> {
        let columns = columns_of(&self.text_that_fits);
        let (shown, color) = match self.most_columns.checked_sub(columns) {
            Some(left) if left > WARNING_COLUMNS => (left.to_string(), cx.theme().muted_foreground),
            Some(left) => (left.to_string(), cx.theme().warning),
            None => (
                format!("-{}", columns - self.most_columns),
                cx.theme().danger,
            ),
        };
        let selector = format!("{COMMENT_COLUMNS}:{shown}");
        div()
            .debug_selector(|| COMMENT_COLUMNS.to_owned())
            .flex_shrink_0()
            .font_family(cx.theme().mono_font_family.clone())
            .text_xs()
            .text_color(color)
            .child(div().debug_selector(move || selector).child(shown))
    }

    fn kind_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let this = cx.entity();
        let selected = self.kind;
        let field_focus = self.field.focus_handle(cx);
        let restore_focus = field_focus.clone();
        let inner_radius = (cx.theme().radius - px(4.0)).max(px(0.0));
        Button::new(COMMENT_KIND_BUTTON)
            .small()
            .ghost()
            .size_6()
            .px_0()
            .text_xs()
            .rounded(inner_radius)
            .text_color(cx.theme().muted_foreground)
            .label(selected.mark().to_string())
            .accessibility_label(format!("推文類型：{}", selected.mark()))
            .tooltip("選擇推文類型")
            .debug_selector(|| COMMENT_KIND_BUTTON.to_owned())
            .dropdown_menu_with_anchor(Anchor::BottomRight, move |mut menu, _, _| {
                menu = menu
                    .action_context(field_focus.clone())
                    .accessibility_label("推文類型");
                for kind in CommentKind::ALL {
                    let this = this.clone();
                    let field_focus = field_focus.clone();
                    menu = menu.item(
                        PopupMenuItem::new(kind.mark().to_string())
                            .checked(kind == selected)
                            .on_click(move |_, window, cx| {
                                this.update(cx, |this, cx| {
                                    this.kind = kind;
                                    cx.notify();
                                });
                                window.focus(&field_focus, cx);
                            }),
                    );
                }
                menu
            })
            .on_open_change(move |open, window, cx| {
                if !open {
                    window.focus(&restore_focus, cx);
                }
            })
    }
}

impl Focusable for CommentBox {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.field.focus_handle(cx)
    }
}

impl Render for CommentBox {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let suffix = div()
            .flex()
            .items_center()
            .gap_1()
            .flex_shrink_0()
            .child(self.room(cx))
            .child(self.kind_button(cx));
        div()
            .w_full()
            .flex()
            .flex_shrink_0()
            .items_center()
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
                    .child(Input::new(&self.field).h_8().pr_1().suffix(suffix))
                    .map(|field| {
                        #[cfg(windows)]
                        let field = field
                            .child(composed_text::keep_candidates_off_the_text_in(&self.field));
                        field
                    }),
            )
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
