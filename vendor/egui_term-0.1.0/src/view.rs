use alacritty_terminal::index::Point as TerminalGridPoint;
use alacritty_terminal::term::cell;
use alacritty_terminal::term::TermMode;
use alacritty_terminal::vte::ansi::{Color, NamedColor};
use egui::epaint::RectShape;
use egui::MouseWheelUnit;
use egui::Shape;
use egui::Widget;
use egui::{Align2, Painter, Pos2, Rect, Response, Stroke, Vec2};
use egui::{Color32, Modifiers};
use egui::{CornerRadius, Key};
use egui::{Id, PointerButton};

use crate::backend::BackendCommand;
use crate::backend::TerminalBackend;
use crate::backend::{LinkAction, MouseButton, SelectionType};
use crate::bindings::Binding;
use crate::bindings::{BindingAction, BindingsLayout, InputKind};
use crate::font::TerminalFont;
use crate::theme::TerminalTheme;
use crate::types::Size;

const EGUI_TERM_WIDGET_ID_PREFIX: &str = "egui_term::instance::";

#[derive(Debug, Clone)]
enum InputAction {
    BackendCall(BackendCommand),
    WriteToClipboard(String),
    /// Held back until the application confirms it.
    ConfirmPaste(String),
    Ignore,
}

#[derive(Clone, Default)]
pub struct TerminalViewState {
    sixel_textures: std::collections::HashMap<u64, egui::TextureHandle>,
    is_dragged: bool,
    trail: crate::effects::CursorTrail,
    afterglow: crate::effects::TextAfterglow,
    scroll_pixels: f32,
    current_mouse_position_on_grid: TerminalGridPoint,
    /// Text an input method (IME) is composing; shown at the cursor until committed.
    ime_preedit: String,
}

pub struct TerminalView<'a> {
    background_image: Option<crate::effects::BackgroundImage>,
    effects: crate::effects::VisualEffects,
    widget_id: Id,
    has_focus: bool,
    size: Vec2,
    backend: &'a mut TerminalBackend,
    font: TerminalFont,
    theme: TerminalTheme,
    bindings_layout: BindingsLayout,
}

impl Widget for TerminalView<'_> {
    fn ui(self, ui: &mut egui::Ui) -> Response {
        let (layout, painter) =
            ui.allocate_painter(self.size, egui::Sense::click());

        let widget_id = self.widget_id;
        let mut state = ui.memory(|m| {
            m.data
                .get_temp::<TerminalViewState>(widget_id)
                .unwrap_or_default()
        });

        self.focus(&layout)
            .resize(&layout)
            .process_input(&layout, &mut state)
            .show(&mut state, &layout, &painter);

        ui.memory_mut(|m| m.data.insert_temp(widget_id, state));
        layout
    }
}

impl<'a> TerminalView<'a> {
    pub fn new(ui: &mut egui::Ui, backend: &'a mut TerminalBackend) -> Self {
        let widget_id = ui.make_persistent_id(format!(
            "{}{}",
            EGUI_TERM_WIDGET_ID_PREFIX, backend.id
        ));

        Self {
            background_image: None,
            effects: crate::effects::VisualEffects::default(),
            widget_id,
            has_focus: false,
            size: ui.available_size(),
            backend,
            font: TerminalFont::default(),
            theme: TerminalTheme::default(),
            bindings_layout: BindingsLayout::new(),
        }
    }

    #[inline]
    pub fn set_background_image(
        mut self,
        image: Option<crate::effects::BackgroundImage>,
    ) -> Self {
        self.background_image = image;
        self
    }

    pub fn set_effects(
        mut self,
        effects: crate::effects::VisualEffects,
    ) -> Self {
        self.effects = effects;
        self
    }

    pub fn set_theme(mut self, theme: TerminalTheme) -> Self {
        self.theme = theme;
        self
    }

    #[inline]
    pub fn set_font(mut self, font: TerminalFont) -> Self {
        self.font = font;
        self
    }

    #[inline]
    pub fn set_focus(mut self, has_focus: bool) -> Self {
        self.has_focus = has_focus;
        self
    }

    #[inline]
    pub fn set_size(mut self, size: Vec2) -> Self {
        self.size = size;
        self
    }

    #[inline]
    pub fn add_bindings(
        mut self,
        bindings: Vec<(Binding<InputKind>, BindingAction)>,
    ) -> Self {
        self.bindings_layout.add_bindings(bindings);
        self
    }

    fn focus(self, layout: &Response) -> Self {
        if self.has_focus {
            layout.request_focus();
        } else {
            layout.surrender_focus();
        }

        self
    }

    fn resize(self, layout: &Response) -> Self {
        self.backend.process_command(BackendCommand::Resize(
            Size::from(layout.rect.size()),
            self.font.font_measure(&layout.ctx),
        ));

        self
    }

    fn process_input(
        self,
        layout: &Response,
        state: &mut TerminalViewState,
    ) -> Self {
        if !layout.has_focus() {
            state.ime_preedit.clear();
            return self;
        }

        let modifiers = layout.ctx.input(|i| i.modifiers);
        let events = layout.ctx.input(|i| i.events.clone());
        // Set when a kitty-encoded key press already carried the text egui reports next.
        let mut skip_text = false;
        for (index, event) in events.iter().cloned().enumerate() {
            if !layout.contains_pointer()
                && matches!(
                    event,
                    egui::Event::MouseWheel { .. }
                        | egui::Event::PointerButton { .. }
                        | egui::Event::PointerMoved(_)
                )
            {
                continue;
            }
            // While an IME composes, these keys belong to the IME (cf. egui's TextEdit).
            if !state.ime_preedit.is_empty() && is_ime_composition_key(&event) {
                continue;
            }
            let mode = self.backend.last_content().terminal_mode;
            if crate::kitty::active(mode) {
                let next_text = match events.get(index + 1) {
                    Some(egui::Event::Text(text)) => Some(text.as_str()),
                    _ => None,
                };
                if let Some(bytes) =
                    kitty_keyboard_event(&event, mode, modifiers, next_text, &mut skip_text)
                {
                    if !bytes.is_empty() {
                        self.backend.process_command(BackendCommand::Write(bytes));
                    }
                    continue;
                }
            } else {
                skip_text = false;
            }
            let mut input_actions = vec![];

            match event {
                egui::Event::Ime(egui::ImeEvent::Preedit(text)) => {
                    state.ime_preedit = text;
                },
                egui::Event::Ime(egui::ImeEvent::Commit(text)) => {
                    state.ime_preedit.clear();
                    if !text.is_empty() {
                        input_actions.push(InputAction::BackendCall(
                            BackendCommand::Write(text.into_bytes()),
                        ));
                    }
                },
                egui::Event::Ime(egui::ImeEvent::Disabled) => {
                    state.ime_preedit.clear();
                },
                egui::Event::Text(_)
                | egui::Event::Key { .. }
                | egui::Event::Copy
                | egui::Event::Cut
                | egui::Event::Paste(_) => {
                    input_actions.push(process_keyboard_event(
                        event,
                        self.backend,
                        &self.bindings_layout,
                        modifiers,
                    ))
                },
                egui::Event::MouseWheel { unit, delta, .. } => input_actions
                    .push(process_mouse_wheel(
                        state,
                        self.font.font_type().size,
                        unit,
                        delta,
                    )),
                egui::Event::PointerButton {
                    button,
                    pressed,
                    modifiers,
                    pos,
                    ..
                } => input_actions.push(process_button_click(
                    state,
                    layout,
                    self.backend,
                    &self.bindings_layout,
                    button,
                    pos,
                    &modifiers,
                    pressed,
                )),
                egui::Event::PointerMoved(pos) => {
                    input_actions = process_mouse_move(
                        state,
                        layout,
                        self.backend,
                        pos,
                        &modifiers,
                    )
                },
                _ => {},
            };

            for action in input_actions {
                match action {
                    InputAction::BackendCall(cmd) => {
                        self.backend.process_command(cmd);
                    },
                    InputAction::WriteToClipboard(data) => {
                        layout.ctx.copy_text(data);
                    },
                    InputAction::ConfirmPaste(text) => {
                        self.backend.pending_paste = Some(text);
                    },
                    InputAction::Ignore => {},
                }
            }
        }

        self
    }

    fn show(
        self,
        state: &mut TerminalViewState,
        layout: &Response,
        painter: &Painter,
    ) {
        self.backend.sync();
        let content = self.backend.last_content();
        let layout_min = layout.rect.min;
        let layout_max = layout.rect.max;
        let cell_height = content.terminal_size.cell_height as f32;
        let cell_width = content.terminal_size.cell_width as f32;
        let global_bg =
            self.theme.get_color(Color::Named(NamedColor::Background));

        let time = layout.ctx.input(|i| i.time);
        let window_focused = layout.ctx.input(|i| i.focused);
        let active = self.has_focus && window_focused;
        let mut effects = self.effects;
        effects.animations &= active;
        if let Some(image) = self.background_image {
            image.paint(painter, layout.rect);
        }
        effects.paint_background(painter, layout.rect, time);
        let mut visible_images = std::collections::HashSet::new();
        let image_painter = painter.with_clip_rect(layout.rect.intersect(painter.clip_rect()));
        for tile in &content.sixel {
            let y = (tile.line + content.grid.display_offset() as i32) as f32 * cell_height;
            let destination = Rect::from_min_size(layout_min + Vec2::new(tile.x as f32, y), Vec2::new(tile.width as f32, tile.height as f32));
            if !destination.intersects(layout.rect) { continue; }
            visible_images.insert(tile.image.id);
            let texture = state.sixel_textures.entry(tile.image.id).or_insert_with(|| {
                painter.ctx().load_texture(format!("sixel-{}", tile.image.id),
                    egui::ColorImage::from_rgba_unmultiplied([tile.image.width, tile.image.height], &tile.image.rgba), egui::TextureOptions::NEAREST)
            });
            let uv = Rect::from_min_max(
                Pos2::new(tile.source_x as f32 / tile.image.width as f32, tile.source_y as f32 / tile.image.height as f32),
                Pos2::new((tile.source_x + tile.width) as f32 / tile.image.width as f32, (tile.source_y + tile.height) as f32 / tile.image.height as f32));
            image_painter.image(texture.id(), destination, uv, Color32::WHITE);
        }
        state.sixel_textures.retain(|id, _| visible_images.contains(id));
        if effects.animated() && matches!(effects.preset, 1 | 3) {
            layout
                .ctx
                .request_repaint_after(std::time::Duration::from_millis(50));
        }
        let point = content.grid.cursor.point;
        let line = point.line.0 + content.grid.display_offset() as i32;
        let cursor_rect = Rect::from_min_size(
            Pos2::new(
                layout_min.x + point.column.0 as f32 * cell_width,
                layout_min.y + line as f32 * cell_height,
            ),
            Vec2::new(cell_width, cell_height),
        );
        let cursor_visible =
            content.terminal_mode.contains(TermMode::SHOW_CURSOR)
                && layout.rect.contains_rect(cursor_rect);
        if active {
            // Lets Windows place the IME candidate window at the terminal cursor.
            let to_global = layout
                .ctx
                .layer_transform_to_global(layout.layer_id)
                .unwrap_or_default();
            let ime_rect = to_global * cursor_rect.intersect(layout.rect);
            layout.ctx.output_mut(|o| {
                o.ime = Some(egui::output::IMEOutput {
                    rect: ime_rect,
                    cursor_rect: ime_rect,
                });
            });
        }
        // Runs only while a screen reader is attached.
        #[cfg(feature = "accesskit")]
        layout.ctx.accesskit_node_builder(layout.id, |node| {
            node.set_role(egui::accesskit::Role::Terminal);
            node.set_label("Terminal");
            node.set_value(visible_text(&content.grid));
        });
        state.trail.paint(
            painter,
            cursor_visible.then_some(cursor_rect),
            layout.rect,
            content.grid.display_offset(),
            time,
            effects,
            active,
        );

        let enabled = active
            && effects.preset == 2
            && effects.animated()
            && effects.text_afterglow
            && effects.afterglow_strength.is_finite()
            && effects.afterglow_strength > 0.0
            && effects.afterglow_duration.is_finite()
            && effects.afterglow_duration >= 0.1
            && content.selectable_range.is_none()
            && self.backend.search_status().1 == 0;
        let mut glow_glyphs = Vec::new();
        let mut shapes = vec![Shape::Rect(RectShape::filled(
            Rect::from_min_max(layout_min, layout_max),
            CornerRadius::ZERO,
            Color32::TRANSPARENT,
        ))];

        for indexed in content.grid.display_iter() {
            let flags = indexed.cell.flags;
            let is_wide_char_spacer =
                flags.contains(cell::Flags::WIDE_CHAR_SPACER);
            if is_wide_char_spacer {
                continue;
            }

            let is_app_cursor_mode =
                content.terminal_mode.contains(TermMode::APP_CURSOR);
            let is_wide_char = flags.contains(cell::Flags::WIDE_CHAR);
            let is_inverse = flags.contains(cell::Flags::INVERSE);
            let is_dim =
                flags.intersects(cell::Flags::DIM | cell::Flags::DIM_BOLD);
            let is_selected = content
                .selectable_range
                .is_some_and(|r| r.contains(indexed.point));
            let is_hovered_hyperling =
                content.hovered_hyperlink.as_ref().is_some_and(|r| {
                    r.contains(&indexed.point)
                        && r.contains(&state.current_mouse_position_on_grid)
                });

            let x = layout_min.x + (cell_width * indexed.point.column.0 as f32);
            let line_num =
                indexed.point.line.0 + content.grid.display_offset() as i32;
            let y = layout_min.y + (cell_height * line_num as f32);

            let mut fg = self.theme.get_color(indexed.fg);
            let mut bg = self.theme.get_color(indexed.bg);
            let cell_width = if is_wide_char {
                cell_width * 2.0
            } else {
                cell_width
            };

            if is_dim {
                fg = fg.linear_multiply(0.7);
            }

            if is_inverse || is_selected {
                std::mem::swap(&mut fg, &mut bg);
            }

            if !is_selected {
                if let Some(active) =
                    self.backend.search_highlight(indexed.point)
                {
                    bg = if active {
                        Color32::from_rgb(245, 155, 45)
                    } else {
                        Color32::from_rgb(215, 200, 85)
                    };
                    fg = Color32::BLACK;
                }
            }

            if global_bg != bg {
                shapes.push(Shape::Rect(RectShape::filled(
                    Rect::from_min_size(
                        Pos2::new(x, y),
                        // + 1.0 is to fill grid border
                        Vec2::new(cell_width + 1., cell_height + 1.),
                    ),
                    CornerRadius::ZERO,
                    bg,
                )));
            }

            // Handle hovered hyperlink underline
            if is_hovered_hyperling {
                let underline_height = y + cell_height;
                shapes.push(Shape::LineSegment {
                    points: [
                        Pos2::new(x, underline_height),
                        Pos2::new(x + cell_width, underline_height),
                    ],
                    stroke: Stroke::new(cell_height * 0.15, fg).into(),
                });
            }

            // Handle cursor rendering
            if cursor_visible && content.grid.cursor.point == indexed.point {
                let cursor_color = if effects.strength() > 0.0 {
                    effects.accent()
                } else {
                    self.theme.get_color(content.cursor.fg)
                };
                shapes.push(Shape::Rect(RectShape::filled(
                    Rect::from_min_size(
                        Pos2::new(x, y),
                        Vec2::new(cell_width, cell_height),
                    ),
                    CornerRadius::default(),
                    cursor_color,
                )));
            }

            // Draw text content
            if indexed.c != ' ' && indexed.c != '\t' {
                if enabled
                    && glow_glyphs.len() < 8193
                    && !flags.intersects(cell::Flags::HIDDEN)
                    && !(cursor_visible
                        && content.grid.cursor.point == indexed.point)
                {
                    glow_glyphs.push(crate::effects::GlowGlyph {
                        key: (line_num, indexed.point.column.0),
                        character: indexed.c,
                        position: Pos2::new(x + cell_width / 2.0, y),
                    });
                }
                if cursor_visible
                    && content.grid.cursor.point == indexed.point
                    && (is_app_cursor_mode || effects.strength() > 0.0)
                {
                    std::mem::swap(&mut fg, &mut bg);
                }

                shapes.push(Shape::text(
                    &painter.fonts(|c| c.clone()),
                    Pos2 {
                        x: x + (cell_width / 2.0),
                        y,
                    },
                    Align2::CENTER_TOP,
                    indexed.c,
                    self.font.font_type(),
                    fg,
                ));
            }
        }

        state.afterglow.update(
            &glow_glyphs,
            (
                layout.rect,
                self.font.font_type(),
                content.grid.display_offset(),
                alacritty_terminal::grid::Dimensions::history_size(
                    &content.grid,
                ),
                content.terminal_mode.contains(TermMode::ALT_SCREEN),
            ),
            time,
            enabled,
            effects.afterglow_duration,
        );
        state.afterglow.paint(painter, &glow_glyphs, time, effects);
        painter.extend(shapes);
        if active && !state.ime_preedit.is_empty() {
            paint_ime_preedit(
                painter,
                &state.ime_preedit,
                cursor_rect.min,
                self.font.font_type(),
                global_bg,
                self.theme.get_color(Color::Named(NamedColor::Foreground)),
            );
        }
    }
}

/// Keyboard input while a program has the kitty keyboard protocol on. `None` hands the
/// event to the legacy path; `Some(bytes)` (possibly empty) means it is handled.
fn kitty_keyboard_event(
    event: &egui::Event,
    mode: TermMode,
    modifiers: Modifiers,
    next_text: Option<&str>,
    skip_text: &mut bool,
) -> Option<Vec<u8>> {
    use crate::kitty::{encode, encode_text, Encoded, KeyEventKind};
    let skip = std::mem::take(skip_text);
    let ctrl = Modifiers { ctrl: true, ..Modifiers::NONE };
    let key_bytes = |key, mods| match encode(mode, key, mods, KeyEventKind::Press, None) {
        Encoded::Bytes(bytes) => Some(bytes),
        Encoded::Nothing => Some(Vec::new()),
        Encoded::Legacy => None,
    };
    match event {
        egui::Event::Key { key, pressed, repeat, modifiers: key_mods, .. } => {
            let text = next_text.filter(|_| *pressed);
            // AltGr (reported as Alt) types a different character than the key's own:
            // that is text, not Alt+key.
            let altgr = text.is_some_and(|t| {
                key_mods.alt
                    && t.chars().next().map(|c| c.to_lowercase().next())
                        != Some(crate::kitty::text_key(*key))
            });
            if altgr {
                return None;
            }
            let kind = match (*pressed, *repeat) {
                (false, _) => KeyEventKind::Release,
                (true, true) => KeyEventKind::Repeat,
                (true, false) => KeyEventKind::Press,
            };
            match encode(mode, *key, *key_mods, kind, text) {
                Encoded::Bytes(bytes) => {
                    *skip_text = text.is_some();
                    Some(bytes)
                },
                Encoded::Nothing => Some(Vec::new()),
                Encoded::Legacy => None,
            }
        },
        egui::Event::Text(text) => {
            if skip {
                Some(Vec::new())
            } else {
                encode_text(mode, text)
            }
        },
        // egui sends no key events for these shortcuts; rebuild the key the user pressed.
        egui::Event::Copy if !modifiers.shift => key_bytes(Key::C, ctrl),
        egui::Event::Cut if modifiers.ctrl => key_bytes(Key::X, ctrl),
        egui::Event::Cut => {
            key_bytes(Key::Delete, Modifiers { shift: true, ..Modifiers::NONE })
        },
        egui::Event::Paste(_) if !modifiers.shift => key_bytes(Key::V, ctrl),
        _ => None,
    }
}

fn is_ime_composition_key(event: &egui::Event) -> bool {
    matches!(
        event,
        egui::Event::Key { repeat: true, .. }
            | egui::Event::Key {
                key: Key::Backspace
                    | Key::Enter
                    | Key::Escape
                    | Key::ArrowUp
                    | Key::ArrowDown
                    | Key::ArrowLeft
                    | Key::ArrowRight,
                ..
            }
    )
}

/// Draws the text still being composed, underlined on an opaque box at the cursor.
fn paint_ime_preedit(
    painter: &Painter,
    text: &str,
    at: Pos2,
    font: egui::FontId,
    background: Color32,
    foreground: Color32,
) {
    let galley = painter.layout_no_wrap(text.to_owned(), font, foreground);
    let rect = Rect::from_min_size(at, galley.size());
    painter.rect_filled(rect.expand(1.0), CornerRadius::ZERO, background.to_opaque());
    painter.galley(rect.min, galley, foreground);
    painter.line_segment(
        [rect.left_bottom(), rect.right_bottom()],
        Stroke::new(1.0_f32, foreground),
    );
}

/// Visible screen lines as plain text, trailing blanks trimmed.
#[cfg(feature = "accesskit")]
fn visible_text(
    grid: &alacritty_terminal::grid::Grid<alacritty_terminal::term::cell::Cell>,
) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut current_line = None;
    for indexed in grid.display_iter() {
        if indexed.cell.flags.contains(cell::Flags::WIDE_CHAR_SPACER) {
            continue;
        }
        if current_line != Some(indexed.point.line) {
            current_line = Some(indexed.point.line);
            lines.push(String::new());
        }
        if let Some(line) = lines.last_mut() {
            line.push(indexed.c);
            if let Some(zerowidth) = indexed.cell.zerowidth() {
                line.extend(zerowidth);
            }
        }
    }
    let mut text = lines
        .iter()
        .map(|line| line.trim_end())
        .collect::<Vec<_>>()
        .join("\n");
    text.truncate(text.trim_end().len());
    text
}

fn process_keyboard_event(
    event: egui::Event,
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
    modifiers: Modifiers,
) -> InputAction {
    match event {
        egui::Event::Text(text) => {
            process_text_event(&text, modifiers, backend, bindings_layout)
        },
        egui::Event::Paste(text) => {
            // Ctrl+V alone is a key for the program (^V); Ctrl+Shift+V and Shift+Insert paste.
            #[cfg(not(any(target_os = "ios", target_os = "macos")))]
            if !modifiers.shift {
                return InputAction::BackendCall(BackendCommand::Write([0x16].to_vec()));
            }
            let bracketed = backend
                .last_content()
                .terminal_mode
                .contains(TermMode::BRACKETED_PASTE);
            let (text, confirm) = crate::backend::prepare_paste(&text, bracketed);
            if confirm {
                InputAction::ConfirmPaste(text)
            } else {
                InputAction::BackendCall(BackendCommand::Write(
                    crate::backend::encode_paste(&text, bracketed),
                ))
            }
        },
        // egui turns Ctrl+X and Shift+Delete into Cut and sends no key event for them.
        egui::Event::Cut => InputAction::BackendCall(BackendCommand::Write(
            if modifiers.ctrl {
                vec![0x18]
            } else {
                b"\x1b[3;2~".to_vec()
            },
        )),
        egui::Event::Copy => {
            #[cfg(not(any(target_os = "ios", target_os = "macos")))]
            if modifiers.contains(Modifiers::COMMAND | Modifiers::SHIFT) {
                let content = backend.selectable_content();
                InputAction::WriteToClipboard(content)
            } else {
                // Hotfix - Send ^C when there's not selection on view.
                InputAction::BackendCall(BackendCommand::Write([0x3].to_vec()))
            }
            #[cfg(any(target_os = "ios", target_os = "macos"))]
            {
                let content = backend.selectable_content();
                InputAction::WriteToClipboard(content)
            }
        },
        egui::Event::Key {
            key,
            pressed,
            modifiers,
            ..
        } => process_keyboard_key(
            backend,
            bindings_layout,
            key,
            modifiers,
            pressed,
        ),
        _ => InputAction::Ignore,
    }
}

fn process_text_event(
    text: &str,
    modifiers: Modifiers,
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
) -> InputAction {
    if let Some(key) = Key::from_name(text) {
        if bindings_layout.get_action(
            InputKind::KeyCode(key),
            modifiers,
            backend.last_content().terminal_mode,
        ) == BindingAction::Ignore
        {
            InputAction::BackendCall(BackendCommand::Write(
                text.as_bytes().to_vec(),
            ))
        } else {
            InputAction::Ignore
        }
    } else {
        InputAction::BackendCall(BackendCommand::Write(
            text.as_bytes().to_vec(),
        ))
    }
}

fn process_keyboard_key(
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
    key: Key,
    modifiers: Modifiers,
    pressed: bool,
) -> InputAction {
    if !pressed {
        return InputAction::Ignore;
    }

    let terminal_mode = backend.last_content().terminal_mode;
    let binding_action = bindings_layout.get_action(
        InputKind::KeyCode(key),
        modifiers,
        terminal_mode,
    );

    match binding_action {
        BindingAction::Char(c) => {
            let mut buf = [0, 0, 0, 0];
            let str = c.encode_utf8(&mut buf);
            InputAction::BackendCall(BackendCommand::Write(
                str.as_bytes().to_vec(),
            ))
        },
        BindingAction::Esc(seq) => InputAction::BackendCall(
            BackendCommand::Write(seq.as_bytes().to_vec()),
        ),
        _ => InputAction::Ignore,
    }
}

fn process_mouse_wheel(
    state: &mut TerminalViewState,
    font_size: f32,
    unit: MouseWheelUnit,
    delta: Vec2,
) -> InputAction {
    match unit {
        MouseWheelUnit::Line => {
            let lines = delta.y.signum() * delta.y.abs().ceil();
            InputAction::BackendCall(BackendCommand::Scroll(lines as i32))
        },
        MouseWheelUnit::Point => {
            state.scroll_pixels -= delta.y;
            let lines = (state.scroll_pixels / font_size).trunc();
            state.scroll_pixels %= font_size;
            if lines != 0.0 {
                InputAction::BackendCall(BackendCommand::Scroll(-lines as i32))
            } else {
                InputAction::Ignore
            }
        },
        MouseWheelUnit::Page => InputAction::Ignore,
    }
}

fn process_button_click(
    state: &mut TerminalViewState,
    layout: &Response,
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
    button: PointerButton,
    position: Pos2,
    modifiers: &Modifiers,
    pressed: bool,
) -> InputAction {
    match button {
        PointerButton::Primary => process_left_button(
            state,
            layout,
            backend,
            bindings_layout,
            position,
            modifiers,
            pressed,
        ),
        _ => InputAction::Ignore,
    }
}

fn process_left_button(
    state: &mut TerminalViewState,
    layout: &Response,
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
    position: Pos2,
    modifiers: &Modifiers,
    pressed: bool,
) -> InputAction {
    let terminal_mode = backend.last_content().terminal_mode;
    if terminal_mode.intersects(TermMode::MOUSE_MODE) && !modifiers.shift {
        InputAction::BackendCall(BackendCommand::MouseReport(
            MouseButton::LeftButton,
            *modifiers,
            state.current_mouse_position_on_grid,
            pressed,
        ))
    } else if pressed {
        process_left_button_pressed(state, layout, position)
    } else {
        process_left_button_released(
            state,
            layout,
            backend,
            bindings_layout,
            position,
            modifiers,
        )
    }
}

fn process_left_button_pressed(
    state: &mut TerminalViewState,
    layout: &Response,
    position: Pos2,
) -> InputAction {
    state.is_dragged = true;
    InputAction::BackendCall(build_start_select_command(layout, position))
}

fn process_left_button_released(
    state: &mut TerminalViewState,
    layout: &Response,
    backend: &TerminalBackend,
    bindings_layout: &BindingsLayout,
    position: Pos2,
    modifiers: &Modifiers,
) -> InputAction {
    state.is_dragged = false;
    if layout.double_clicked() || layout.triple_clicked() {
        InputAction::BackendCall(build_start_select_command(layout, position))
    } else {
        let terminal_content = backend.last_content();
        let binding_action = bindings_layout.get_action(
            InputKind::Mouse(PointerButton::Primary),
            *modifiers,
            terminal_content.terminal_mode,
        );

        if binding_action == BindingAction::LinkOpen {
            InputAction::BackendCall(BackendCommand::ProcessLink(
                LinkAction::Open,
                state.current_mouse_position_on_grid,
            ))
        } else {
            InputAction::Ignore
        }
    }
}

fn build_start_select_command(
    layout: &Response,
    cursor_position: Pos2,
) -> BackendCommand {
    let selection_type = if layout.double_clicked() {
        SelectionType::Semantic
    } else if layout.triple_clicked() {
        SelectionType::Lines
    } else {
        SelectionType::Simple
    };

    BackendCommand::SelectStart(
        selection_type,
        cursor_position.x - layout.rect.min.x,
        cursor_position.y - layout.rect.min.y,
    )
}

fn process_mouse_move(
    state: &mut TerminalViewState,
    layout: &Response,
    backend: &TerminalBackend,
    position: Pos2,
    modifiers: &Modifiers,
) -> Vec<InputAction> {
    let terminal_content = backend.last_content();
    let cursor_x = position.x - layout.rect.min.x;
    let cursor_y = position.y - layout.rect.min.y;
    state.current_mouse_position_on_grid = TerminalBackend::selection_point(
        cursor_x,
        cursor_y,
        &terminal_content.terminal_size,
        terminal_content.grid.display_offset(),
    );

    let mut actions = vec![];
    // Handle command or selection update based on terminal mode and modifiers
    if state.is_dragged {
        let terminal_mode = terminal_content.terminal_mode;
        let cmd = if terminal_mode.contains(TermMode::MOUSE_MOTION)
            && modifiers.is_none()
        {
            InputAction::BackendCall(BackendCommand::MouseReport(
                MouseButton::LeftMove,
                *modifiers,
                state.current_mouse_position_on_grid,
                true,
            ))
        } else {
            InputAction::BackendCall(BackendCommand::SelectUpdate(
                cursor_x, cursor_y,
            ))
        };

        actions.push(cmd);
    }

    // Handle link hover if applicable
    if modifiers.command_only() {
        actions.push(InputAction::BackendCall(BackendCommand::ProcessLink(
            LinkAction::Hover,
            state.current_mouse_position_on_grid,
        )));
    }

    actions
}
