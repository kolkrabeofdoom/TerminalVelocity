//! Kitty keyboard protocol (https://sw.kovidgoyal.net/kitty/keyboard-protocol/).
//!
//! Programs opt in with `CSI > flags u`; alacritty_terminal keeps the flag stack and
//! answers `CSI ? u`. This module only turns egui key events into the bytes to send
//! while flags are active. Under Windows the request passes through ConPTY, which does
//! not handle it itself, and ConPTY 1.22+ forwards the resulting `CSI … u` input.
//!
//! Supported: disambiguate (1), event types (2), all keys as escape codes (8) and
//! associated text (16). Alternate keys (4) are not reported; the protocol allows
//! omitting them, egui does not expose the base-layout key reliably.

use alacritty_terminal::term::TermMode;
use egui::{Key, Modifiers};

/// What kind of key event is being encoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyEventKind {
    Press,
    Repeat,
    Release,
}

/// Result of encoding one key event.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Encoded {
    /// Send these bytes; any text egui reports for this key press is already covered.
    Bytes(Vec<u8>),
    /// Send nothing (e.g. a release without event-type reporting).
    Nothing,
    /// Not a kitty case; use the legacy encoding.
    Legacy,
}

pub(crate) fn active(mode: TermMode) -> bool {
    mode.intersects(TermMode::KITTY_KEYBOARD_PROTOCOL)
}

/// Kitty modifier field: 1 + shift(1) + alt(2) + ctrl(4). egui reports no Super,
/// Caps Lock or Num Lock state.
fn modifier_bits(modifiers: Modifiers) -> u32 {
    u32::from(modifiers.shift) | u32::from(modifiers.alt) << 1 | u32::from(modifiers.ctrl) << 2
}

/// Functional keys: (number, final byte). `u` keys use the number as code point.
fn functional(key: Key) -> Option<(u32, u8)> {
    Some(match key {
        Key::Escape => (27, b'u'),
        Key::Enter => (13, b'u'),
        Key::Tab => (9, b'u'),
        Key::Backspace => (127, b'u'),
        Key::Insert => (2, b'~'),
        Key::Delete => (3, b'~'),
        Key::ArrowLeft => (1, b'D'),
        Key::ArrowRight => (1, b'C'),
        Key::ArrowUp => (1, b'A'),
        Key::ArrowDown => (1, b'B'),
        Key::PageUp => (5, b'~'),
        Key::PageDown => (6, b'~'),
        Key::Home => (1, b'H'),
        Key::End => (1, b'F'),
        Key::F1 => (1, b'P'),
        Key::F2 => (1, b'Q'),
        Key::F3 => (13, b'~'),
        Key::F4 => (1, b'S'),
        Key::F5 => (15, b'~'),
        Key::F6 => (17, b'~'),
        Key::F7 => (18, b'~'),
        Key::F8 => (19, b'~'),
        Key::F9 => (20, b'~'),
        Key::F10 => (21, b'~'),
        Key::F11 => (23, b'~'),
        Key::F12 => (24, b'~'),
        Key::F13 => (57376, b'u'),
        Key::F14 => (57377, b'u'),
        Key::F15 => (57378, b'u'),
        Key::F16 => (57379, b'u'),
        Key::F17 => (57380, b'u'),
        Key::F18 => (57381, b'u'),
        Key::F19 => (57382, b'u'),
        Key::F20 => (57383, b'u'),
        Key::F21 => (57384, b'u'),
        Key::F22 => (57385, b'u'),
        Key::F23 => (57386, b'u'),
        Key::F24 => (57387, b'u'),
        Key::F25 => (57388, b'u'),
        _ => return None,
    })
}

/// Unshifted character of a text key, as the protocol's key code.
pub(crate) fn text_key(key: Key) -> Option<char> {
    let name = key.name();
    if name.len() == 1 {
        // Letters and digits: "A" … "Z", "0" … "9".
        return name.chars().next().map(|c| c.to_ascii_lowercase());
    }
    Some(match key {
        Key::Space => ' ',
        Key::Minus => '-',
        Key::Plus => '+',
        Key::Equals => '=',
        Key::Comma => ',',
        Key::Period => '.',
        Key::Semicolon => ';',
        Key::Colon => ':',
        Key::Slash => '/',
        Key::Backslash => '\\',
        Key::Pipe => '|',
        Key::Questionmark => '?',
        Key::Exclamationmark => '!',
        Key::OpenBracket => '[',
        Key::CloseBracket => ']',
        Key::OpenCurlyBracket => '{',
        Key::CloseCurlyBracket => '}',
        Key::Backtick => '`',
        Key::Quote => '\'',
        _ => return None,
    })
}

fn sequence(
    number: u32,
    final_byte: u8,
    modifiers: u32,
    kind: KeyEventKind,
    event_types: bool,
    text: Option<&str>,
) -> Vec<u8> {
    let event = match kind {
        KeyEventKind::Press => 1,
        KeyEventKind::Repeat => 2,
        KeyEventKind::Release => 3,
    };
    let show_event = event_types && event != 1;
    let mut out = String::from("\x1b[");
    let text: Option<String> = text
        .filter(|t| !t.is_empty())
        .map(|t| t.chars().map(|c| (c as u32).to_string()).collect::<Vec<_>>().join(":"));
    // CSI 1 X for unmodified cursor/function keys collapses to CSI X.
    if !(final_byte != b'u' && final_byte != b'~' && number == 1 && modifiers == 0 && !show_event)
    {
        out.push_str(&number.to_string());
    }
    if modifiers != 0 || show_event || text.is_some() {
        out.push(';');
        if modifiers != 0 || show_event {
            out.push_str(&(modifiers + 1).to_string());
        }
        if show_event {
            out.push(':');
            out.push_str(&event.to_string());
        }
    }
    if let Some(text) = text {
        out.push(';');
        out.push_str(&text);
    }
    out.push(final_byte as char);
    out.into_bytes()
}

/// Encodes a key event under the active flags. `text` is what the key types, if anything.
pub(crate) fn encode(
    mode: TermMode,
    key: Key,
    modifiers: Modifiers,
    kind: KeyEventKind,
    text: Option<&str>,
) -> Encoded {
    let all = mode.contains(TermMode::REPORT_ALL_KEYS_AS_ESC);
    let disambiguate = all || mode.contains(TermMode::DISAMBIGUATE_ESC_CODES);
    let event_types = mode.contains(TermMode::REPORT_EVENT_TYPES);
    let with_text = all && mode.contains(TermMode::REPORT_ASSOCIATED_TEXT);
    if !disambiguate && !event_types {
        return Encoded::Legacy;
    }
    let bits = modifier_bits(modifiers);
    if let Some((number, final_byte)) = functional(key) {
        let enter_tab_backspace = matches!(key, Key::Enter | Key::Tab | Key::Backspace);
        if kind == KeyEventKind::Release {
            // Releases of Enter/Tab/Backspace only with "all keys as escape codes".
            if !event_types || (enter_tab_backspace && !all) {
                return Encoded::Nothing;
            }
        } else if !all {
            // Kept in legacy form so a shell stays usable if a program leaves the mode on.
            if enter_tab_backspace && bits == 0 {
                return Encoded::Legacy;
            }
            // Unmodified cursor and function keys: legacy form honours DECCKM. Escape and
            // F13+ (`u` keys) have no unambiguous legacy form and are always escaped.
            if final_byte != b'u' && bits == 0 && !(event_types && kind == KeyEventKind::Repeat)
            {
                return Encoded::Legacy;
            }
            if !disambiguate && key == Key::Escape && bits == 0 {
                return Encoded::Legacy;
            }
        }
        return Encoded::Bytes(sequence(number, final_byte, bits, kind, event_types, None));
    }
    let Some(base) = text_key(key) else {
        return Encoded::Legacy;
    };
    // Text keys stay plain text unless Ctrl/Alt is involved or everything is escaped.
    let escaped = all || (disambiguate && bits & 0b110 != 0);
    if kind == KeyEventKind::Release {
        if event_types && escaped {
            return Encoded::Bytes(sequence(base as u32, b'u', bits, kind, true, None));
        }
        return Encoded::Nothing;
    }
    if !escaped {
        return Encoded::Legacy;
    }
    let text = if with_text && !modifiers.ctrl { text } else { None };
    Encoded::Bytes(sequence(base as u32, b'u', bits, kind, event_types, text))
}

/// Text that arrives without a key egui can name (e.g. "ö", dead-key results) while all
/// keys are escape codes: each character becomes its own key event.
pub(crate) fn encode_text(mode: TermMode, text: &str) -> Option<Vec<u8>> {
    if !mode.contains(TermMode::REPORT_ALL_KEYS_AS_ESC) {
        return None;
    }
    let with_text = mode.contains(TermMode::REPORT_ASSOCIATED_TEXT);
    let mut out = Vec::new();
    for c in text.chars() {
        let mut buf = [0; 4];
        let typed = c.encode_utf8(&mut buf);
        let lower = c.to_lowercase().next().unwrap_or(c);
        let shift = Modifiers { shift: lower != c, ..Modifiers::NONE };
        out.extend(sequence(
            lower as u32,
            b'u',
            modifier_bits(shift),
            KeyEventKind::Press,
            false,
            with_text.then_some(typed),
        ));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const D: TermMode = TermMode::DISAMBIGUATE_ESC_CODES;
    fn m(shift: bool, alt: bool, ctrl: bool) -> Modifiers {
        Modifiers { shift, alt, ctrl, ..Modifiers::NONE }
    }
    fn bytes(mode: TermMode, key: Key, mods: Modifiers, kind: KeyEventKind) -> String {
        match encode(mode, key, mods, kind, None) {
            Encoded::Bytes(b) => String::from_utf8(b).unwrap(),
            other => format!("{other:?}"),
        }
    }

    #[test]
    fn disambiguate_reports_modified_keys_and_escape() {
        let p = KeyEventKind::Press;
        assert_eq!(bytes(D, Key::Escape, Modifiers::NONE, p), "\x1b[27u");
        assert_eq!(bytes(D, Key::Enter, m(true, false, false), p), "\x1b[13;2u");
        assert_eq!(bytes(D, Key::Tab, m(true, false, false), p), "\x1b[9;2u");
        assert_eq!(bytes(D, Key::Backspace, m(false, false, true), p), "\x1b[127;5u");
        assert_eq!(bytes(D, Key::C, m(false, false, true), p), "\x1b[99;5u");
        assert_eq!(bytes(D, Key::OpenBracket, m(false, false, true), p), "\x1b[91;5u");
        assert_eq!(bytes(D, Key::Q, m(false, true, false), p), "\x1b[113;3u");
        assert_eq!(bytes(D, Key::A, m(true, true, true), p), "\x1b[97;8u");
        assert_eq!(bytes(D, Key::ArrowUp, m(false, false, true), p), "\x1b[1;5A");
        assert_eq!(bytes(D, Key::F5, m(true, false, false), p), "\x1b[15;2~");
        assert_eq!(bytes(D, Key::F13, Modifiers::NONE, p), "\x1b[57376u");
    }

    #[test]
    fn disambiguate_keeps_plain_typing_and_shell_recovery_keys_legacy() {
        let p = KeyEventKind::Press;
        for key in [Key::Enter, Key::Tab, Key::Backspace, Key::ArrowLeft, Key::F1, Key::Home] {
            assert_eq!(bytes(D, key, Modifiers::NONE, p), "Legacy", "{key:?}");
        }
        assert_eq!(bytes(D, Key::A, Modifiers::NONE, p), "Legacy");
        assert_eq!(bytes(D, Key::A, m(true, false, false), p), "Legacy");
        assert_eq!(bytes(D, Key::Enter, Modifiers::NONE, KeyEventKind::Release), "Nothing");
        assert_eq!(bytes(TermMode::NONE, Key::Escape, Modifiers::NONE, p), "Legacy");
    }

    #[test]
    fn event_types_mark_repeat_and_release() {
        let mode = D | TermMode::REPORT_EVENT_TYPES;
        assert_eq!(bytes(mode, Key::Escape, Modifiers::NONE, KeyEventKind::Repeat), "\x1b[27;1:2u");
        assert_eq!(bytes(mode, Key::Escape, Modifiers::NONE, KeyEventKind::Release), "\x1b[27;1:3u");
        assert_eq!(bytes(mode, Key::ArrowUp, Modifiers::NONE, KeyEventKind::Release), "\x1b[1;1:3A");
        assert_eq!(bytes(mode, Key::C, m(false, false, true), KeyEventKind::Release), "\x1b[99;5:3u");
        assert_eq!(bytes(mode, Key::Enter, Modifiers::NONE, KeyEventKind::Release), "Nothing");
        assert_eq!(bytes(mode, Key::A, Modifiers::NONE, KeyEventKind::Release), "Nothing");
    }

    #[test]
    fn all_keys_as_escape_codes_with_associated_text() {
        let mode = TermMode::REPORT_ALL_KEYS_AS_ESC | TermMode::REPORT_ASSOCIATED_TEXT;
        let p = KeyEventKind::Press;
        assert_eq!(bytes(mode, Key::Enter, Modifiers::NONE, p), "\x1b[13u");
        assert_eq!(
            encode(mode, Key::A, m(true, false, false), p, Some("A")),
            Encoded::Bytes(b"\x1b[97;2;65u".to_vec())
        );
        assert_eq!(
            encode(mode, Key::A, Modifiers::NONE, p, Some("a")),
            Encoded::Bytes(b"\x1b[97;;97u".to_vec())
        );
        assert_eq!(encode_text(mode, "ö"), Some(b"\x1b[246;;246u".to_vec()));
        assert_eq!(encode_text(mode, "Ä"), Some(b"\x1b[228;2;196u".to_vec()));
        assert_eq!(encode_text(D, "ö"), None);
    }
}
