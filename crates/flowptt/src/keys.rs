use bbs_codec::encode_in;
use gpui::{KeyDownEvent, Keystroke, Modifiers};

use crate::{article_reader::ScrollKey, site::Encoding};

pub const SPACE: &str = " ";
pub const ENTER: &[u8] = b"\r";
pub const UP: &[u8] = b"\x1b[A";
pub const DOWN: &[u8] = b"\x1b[B";
pub const RIGHT: &[u8] = b"\x1b[C";
pub const LEFT: &[u8] = b"\x1b[D";
pub const HOME: &[u8] = b"\x1b[1~";
pub const END: &[u8] = b"\x1b[4~";
pub const PAGE_UP: &[u8] = b"\x1b[5~";
pub const PAGE_DOWN: &[u8] = b"\x1b[6~";

#[derive(Debug, PartialEq, Eq)]
pub enum CharacterKey {
    Typed(String),
    LeftToTextInput,
    Reserved,
}

pub fn bytes_for_key(keystroke: &Keystroke) -> Option<Vec<u8>> {
    let Modifiers {
        control,
        alt,
        shift,
        platform,
        function: _,
    } = keystroke.modifiers;
    match (control, shift, alt || platform) {
        (_, _, true) | (true, true, _) => None,
        (true, false, false) => ctrl_letter(&keystroke.key).map(|byte| vec![byte]),
        (false, shift, false) => named_key(&keystroke.key, shift).map(|bytes| bytes.to_vec()),
    }
}

pub fn scroll_key(keystroke: &Keystroke) -> Option<ScrollKey> {
    let Modifiers {
        control,
        alt,
        shift,
        platform,
        function: _,
    } = keystroke.modifiers;
    if control || alt || shift || platform {
        return None;
    }
    match keystroke.key.as_str() {
        "pagedown" | "right" | "space" => Some(ScrollKey::PageDown),
        "pageup" => Some(ScrollKey::PageUp),
        "down" => Some(ScrollKey::LineDown),
        "up" => Some(ScrollKey::LineUp),
        _ => None,
    }
}

pub fn character_key(event: &KeyDownEvent) -> Option<CharacterKey> {
    let text = event.keystroke.key_char.as_deref()?;
    let Modifiers {
        control,
        alt,
        platform,
        shift: _,
        function: _,
    } = event.keystroke.modifiers;
    match (control, alt, platform) {
        (_, _, true) | (true, false, _) => Some(CharacterKey::Reserved),
        (false, true, false) => None,
        _ if event.prefer_character_input => Some(CharacterKey::LeftToTextInput),
        (true, true, false) => Some(CharacterKey::Reserved),
        (false, false, false) => Some(CharacterKey::Typed(text.to_owned())),
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct TextToSend {
    pub bytes: Vec<u8>,
    pub without_code: Vec<char>,
}

impl TextToSend {
    pub fn all(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            without_code: vec![],
        }
    }
}

pub fn text_to_send(text: &str, encoding: Encoding) -> TextToSend {
    let printable: String = text.chars().filter(|c| !c.is_control()).collect();
    encode_what_has_a_code(&printable, encoding)
}

pub(crate) fn encode_what_has_a_code(text: &str, encoding: Encoding) -> TextToSend {
    let encode = |text: &str| encode_in(encoding.into(), text);
    match encode(text) {
        Ok(bytes) => TextToSend::all(bytes),
        Err(error) => {
            let without_code = error.characters().to_vec();
            let rest = text.replace(&without_code[..], "");
            TextToSend {
                bytes: encode(&rest).expect("every character without a code was taken out"),
                without_code,
            }
        }
    }
}

fn ctrl_letter(key: &str) -> Option<u8> {
    match key.as_bytes() {
        [letter @ b'a'..=b'z'] => Some(letter - b'a' + 1),
        _ => None,
    }
}

fn named_key(key: &str, shift: bool) -> Option<&'static [u8]> {
    match (key, shift) {
        ("enter", _) => Some(ENTER),
        ("escape", _) => Some(b"\x1b"),
        ("backspace", _) => Some(b"\x08"),
        ("tab", false) => Some(b"\t"),
        ("tab", true) => Some(b"\x1b[Z"),
        ("up", false) => Some(UP),
        ("down", false) => Some(DOWN),
        ("right", false) => Some(RIGHT),
        ("left", false) => Some(LEFT),
        ("home", false) => Some(HOME),
        ("end", false) => Some(END),
        ("pageup", false) => Some(PAGE_UP),
        ("pagedown", false) => Some(PAGE_DOWN),
        _ => None,
    }
}
