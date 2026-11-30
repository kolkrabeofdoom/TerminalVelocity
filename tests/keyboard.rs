//! Kitty keyboard protocol state in the vendored alacritty_terminal.

use alacritty_terminal::{
    event::{Event, EventListener},
    term::{test::TermSize, Config, TermMode},
    vte::ansi::Processor,
    Term,
};
use std::sync::{Arc, Mutex};

#[derive(Clone, Default)]
struct Events(Arc<Mutex<Vec<String>>>);
impl EventListener for Events {
    fn send_event(&self, event: Event) {
        if let Event::PtyWrite(text) = event {
            self.0.lock().unwrap().push(text);
        }
    }
}

fn terminal(kitty_keyboard: bool) -> (Term<Events>, Processor, Events) {
    let events = Events::default();
    let config = Config {
        kitty_keyboard,
        ..Config::default()
    };
    let term = Term::new(config, &TermSize::new(20, 5), events.clone());
    (term, Processor::new(), events)
}

#[test]
fn push_query_and_pop() {
    let (mut term, mut parser, events) = terminal(true);
    parser.advance(&mut term, b"\x1b[>11u\x1b[?u");
    assert!(term.mode().contains(TermMode::DISAMBIGUATE_ESC_CODES));
    assert!(term.mode().contains(TermMode::REPORT_ALL_KEYS_AS_ESC));
    assert_eq!(events.0.lock().unwrap().last().unwrap(), "\x1b[?11u");
    parser.advance(&mut term, b"\x1b[<u");
    assert!(!term.mode().intersects(TermMode::KITTY_KEYBOARD_PROTOCOL));
}

#[test]
fn disabled_protocol_ignores_requests() {
    let (mut term, mut parser, events) = terminal(false);
    parser.advance(&mut term, b"\x1b[>1u\x1b[?u");
    assert!(!term.mode().intersects(TermMode::KITTY_KEYBOARD_PROTOCOL));
    assert!(events.0.lock().unwrap().is_empty());
}

#[test]
fn overflowing_the_mode_stack_does_not_panic() {
    // Upstream removed the oldest entry from the (empty) title stack and panicked.
    let (mut term, mut parser, _) = terminal(true);
    let pushes = b"\x1b[>1u".repeat(5000);
    parser.advance(&mut term, &pushes);
    parser.advance(&mut term, b"\x1b[>8u");
    assert!(term.mode().contains(TermMode::REPORT_ALL_KEYS_AS_ESC));
    parser.advance(&mut term, b"\x1b[<1u");
    assert!(term.mode().contains(TermMode::DISAMBIGUATE_ESC_CODES));
}
