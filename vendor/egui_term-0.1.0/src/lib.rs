mod backend;
mod bindings;
mod font;
mod kitty;
mod theme;
mod types;
mod view;

pub use backend::settings::BackendSettings;
pub use backend::{
    encode_paste, is_safe_http_url, paste_strips_controls, prepare_paste, BackendCommand, PtyEvent, SelectionType, TerminalBackend,
    TerminalMode,
};
pub use bindings::{Binding, BindingAction, InputKind, KeyboardBinding};
pub use font::{FontSettings, TerminalFont};
pub use theme::{ColorPalette, TerminalTheme};
pub use view::TerminalView;

mod effects;
pub use effects::{VisualEffects, BackgroundImage};
