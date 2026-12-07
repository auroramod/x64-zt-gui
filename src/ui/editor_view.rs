use super::editor::{Closing, FileEditor, TAB_WIDTH, display_column};
use super::keyboard::get_clipboard;
use super::menus::{EditorAction, MenuAction, MenuEntry};
use super::{AppEvent, Application, Card, Control, Drag, EditorButton, MenuKind, set_clipboard};
use crate::syntax::Token;
use crate::text_file;
use crate::tree::{NodeKind, Row};
use crate::ui::canvas::{self, Align, Weight};
use crate::ui::theme::{self, Level};
use crate::ui::widgets::{self, Area, Canvas, Look, MenuItem};
use std::path::PathBuf;
use winit::event::KeyEvent;
use winit::keyboard::{Key, NamedKey};

const UNEDITABLE: [&str; 2] = [crate::zone::FASTFILE_EXTENSION, crate::zone::PAK_EXTENSION];
const EDITOR_SIZE: (f32, f32) = (880.0, 620.0);
const EDITOR_SHARE: f32 = 0.86;
const GUTTER_PADDING: f32 = 28.0;
const SHORTEST_GUTTER: usize = 3;
const SIDEWAYS_TAIL: f32 = 40.0;

fn token_color(token: Token) -> tiny_skia::Color {
    match token {
        Token::Kind | Token::Keyword => theme::accent(),
        Token::String => theme::code_string(),
        Token::Number => theme::code_number(),
        Token::Comment | Token::Punctuation => theme::ink_secondary(),
        Token::Text => theme::ink(0.92),
    }
}

fn scroll_tracks(frame: Area, scale: f32) -> (Area, Area) {
    let px = |logical| widgets::px(scale, logical);
    let bar = px(theme::SCROLLBAR_WIDTH);
    let down = Area::new(
        frame.right() - bar - px(2.0),
        frame.y + px(4.0),
        bar,
        frame.h - px(8.0) - bar,
    );
    let across = Area::new(
        frame.x + px(4.0),
        frame.bottom() - bar - px(2.0),
        frame.w - px(8.0) - bar,
        bar,
    );
    (down, across)
}

fn editor_entry(action: EditorAction, item: MenuItem) -> MenuEntry {
    (MenuAction::Editor(action), item)
}

pub fn editable(row: &Row) -> bool {
    match row.kind {
        NodeKind::Source => true,
        NodeKind::File => !UNEDITABLE
            .iter()
            .any(|extension| crate::platform::has_extension(&row.path, extension)),
        _ => false,
    }
}

impl Application {
    fn file_editor(&self) -> Option<&FileEditor> {
        match &self.overlay.card {
            Some(Card::Editor(editor)) => Some(editor),
            _ => None,
        }
    }

    fn file_editor_mut(&mut self) -> Option<&mut FileEditor> {
        match &mut self.overlay.card {
            Some(Card::Editor(editor)) => Some(editor),
            _ => None,
        }
    }

    pub(super) fn editing_file(&self) -> bool {
        self.file_editor().is_some() && !self.overlay.card_closing
    }

    pub(super) fn editor_scrolling(&self) -> bool {
        self.file_editor()
            .is_some_and(|editor| editor.scroll.running())
    }

    pub(super) fn edit_file(&mut self, path: PathBuf) {
        self.worker(move || {
            let result = text_file::load(&path);
            AppEvent::Opened(path, result)
        });
    }

    pub(super) fn opened(&mut self, path: PathBuf, result: Result<text_file::TextFile, String>) {
        match result {
            Ok(file) => {
                self.open_card(Card::Editor(Box::new(FileEditor::new(path, file))));
                self.input.focus = Some(Control::EditorText);
            }
            Err(reason) => self.open_card(Card::Message {
                title: "Edit File".into(),
                text: reason,
            }),
        }
    }

    pub(super) fn save_file(&mut self, close: bool) {
        let Some(editor) = self.file_editor_mut() else {
            return;
        };
        if !editor.dirty() {
            if close {
                self.close_card();
            }
            return;
        }
        if editor.saving {
            return;
        }
        editor.saving = true;
        editor.fault = None;
        if close {
            editor.closing = Closing::AfterSave;
        }
        let (path, file, revision) = (editor.path.clone(), editor.file(), editor.revision());
        self.worker(move || {
            let result = text_file::save(&path, &file);
            AppEvent::Saved {
                path,
                revision,
                result,
            }
        });
        self.request_redraw();
    }

    pub(super) fn saved(&mut self, path: PathBuf, revision: u64, result: Result<(), String>) {
        let Some(editor) = self.file_editor_mut().filter(|editor| editor.path == path) else {
            return;
        };
        editor.saving = false;
        match result {
            Ok(()) => {
                editor.mark_saved(revision);
                if editor.closing == Closing::AfterSave && !editor.dirty() {
                    self.close_card();
                }
            }
            Err(reason) => {
                editor.fault = Some(reason);
                editor.closing = Closing::Open;
            }
        }
        self.request_redraw();
    }

    pub(super) fn asks_before_closing(&mut self) -> bool {
        let Some(editor) = self.file_editor_mut() else {
            return false;
        };
        if !editor.dirty() {
            return false;
        }
        editor.closing = Closing::Asking;
        self.request_redraw();
        true
    }

    pub(super) fn editor_button(&mut self, button: EditorButton) {
        self.input.focus = Some(Control::EditorText);
        match button {
            EditorButton::Save => self.save_file(false),
            EditorButton::Close => self.close_card(),
            EditorButton::Keep => {
                if let Some(editor) = self.file_editor_mut() {
                    editor.closing = Closing::Open;
                }
            }
            EditorButton::SaveAndClose => self.save_file(true),
            EditorButton::Discard => {
                if let Some(editor) = self.file_editor_mut() {
                    editor.discard();
                }
                self.close_card();
            }
        }
    }

    pub(super) fn editor_entries(&self) -> Vec<MenuEntry> {
        let selected = self.file_editor().is_some_and(FileEditor::has_selection);
        vec![
            editor_entry(EditorAction::Cut, MenuItem::new("Cut").enabled(selected)),
            editor_entry(EditorAction::Copy, MenuItem::new("Copy").enabled(selected)),
            editor_entry(EditorAction::Paste, MenuItem::new("Paste")),
            editor_entry(
                EditorAction::SelectAll,
                MenuItem::new("Select all").separated(),
            ),
        ]
    }

    pub(super) fn editor_action(&mut self, action: EditorAction) {
        let pasted = (action == EditorAction::Paste)
            .then(get_clipboard)
            .flatten();
        let Some(editor) = self.file_editor_mut() else {
            return;
        };
        match action {
            EditorAction::Cut => {
                set_clipboard(&editor.selected_text());
                editor.erase(false, false);
            }
            EditorAction::Copy => set_clipboard(&editor.selected_text()),
            EditorAction::Paste => {
                if let Some(text) = pasted {
                    editor.insert(&text);
                }
            }
            EditorAction::SelectAll => editor.select_all(),
        }
        self.input.focus = Some(Control::EditorText);
        self.request_redraw();
    }

    pub(super) fn editor_key(&mut self, event: &KeyEvent, control: bool, shift: bool) {
        let asking = self
            .file_editor()
            .is_some_and(|editor| editor.closing == Closing::Asking);
        match &event.logical_key {
            Key::Named(NamedKey::Escape) if event.repeat => return,
            Key::Named(NamedKey::Escape) if asking => {
                return self.editor_button(EditorButton::Keep);
            }
            Key::Named(NamedKey::Escape) => return self.close_card(),
            Key::Character(c) if control && c.eq_ignore_ascii_case("s") => {
                return self.save_file(false);
            }
            Key::Character(c) if control => {
                let action = match c.to_lowercase().as_str() {
                    "a" => Some(EditorAction::SelectAll),
                    "c" => Some(EditorAction::Copy),
                    "x" => Some(EditorAction::Cut),
                    "v" => Some(EditorAction::Paste),
                    _ => None,
                };
                if let Some(action) = action {
                    return self.editor_action(action);
                }
            }
            _ => {}
        }
        let Some(editor) = self.file_editor_mut() else {
            return;
        };
        let page = editor.page_rows();
        match &event.logical_key {
            Key::Character(c) if control && c.eq_ignore_ascii_case("z") && shift => editor.redo(),
            Key::Character(c) if control && c.eq_ignore_ascii_case("z") => editor.undo(),
            Key::Character(c) if control && c.eq_ignore_ascii_case("y") => editor.redo(),
            Key::Character(_) if control => return,
            Key::Named(NamedKey::ArrowLeft) => editor.move_sideways(false, control, shift),
            Key::Named(NamedKey::ArrowRight) => editor.move_sideways(true, control, shift),
            Key::Named(NamedKey::ArrowUp) => editor.move_lines(-1, shift),
            Key::Named(NamedKey::ArrowDown) => editor.move_lines(1, shift),
            Key::Named(NamedKey::PageUp) => editor.move_lines(-page, shift),
            Key::Named(NamedKey::PageDown) => editor.move_lines(page, shift),
            Key::Named(NamedKey::Home) => editor.home(control, shift),
            Key::Named(NamedKey::End) => editor.end(control, shift),
            Key::Named(NamedKey::Backspace) => editor.erase(false, control),
            Key::Named(NamedKey::Delete) => editor.erase(true, control),
            Key::Named(NamedKey::Enter) => editor.newline(),
            Key::Named(NamedKey::Tab) => editor.indent(),
            _ => match event.text.as_ref() {
                Some(text) => editor.insert(text),
                None => return,
            },
        }
        self.request_redraw();
    }

    pub(super) fn editor_press(&mut self, double: bool) {
        let point = self.input.pointer;
        let extend = self.input.modifiers.shift_key();
        self.input.focus = Some(Control::EditorText);
        self.input.drag = Some(Drag::EditorSelect);
        let Some(editor) = self.file_editor_mut() else {
            return;
        };
        let place = editor.place_at(point);
        if double {
            editor.select_word_at(place);
        } else {
            editor.place(place, extend);
        }
        editor.follow = false;
    }

    pub(super) fn editor_drag(&mut self) {
        let point = self.input.pointer;
        let Some(editor) = self.file_editor_mut() else {
            return;
        };
        let place = editor.place_at(point);
        editor.place(place, true);
        editor.follow = !editor.view.contains(point);
        self.request_redraw();
    }

    pub(super) fn scroll_editor(&mut self, pixels: f32) {
        let sideways = self.input.modifiers.shift_key();
        let Some(editor) = self.file_editor_mut() else {
            return;
        };
        if sideways {
            editor.sideways = (editor.sideways - pixels).max(0.0);
        } else {
            let goal = editor.scroll.target() - pixels;
            editor.scroll_to(goal, true, theme::SCROLL_EASE);
        }
        self.request_redraw();
    }

    pub(super) fn drag_editor_scroll(&mut self, grab: f32, horizontal: bool) {
        let minimum = self.px(24.0);
        let pointer = self.input.pointer;
        let scale = self.window.scale;
        let Some(editor) = self.file_editor_mut() else {
            return;
        };
        let (down, across) = scroll_tracks(editor.frame, scale);
        let track = if horizontal { across } else { down };
        if horizontal {
            let content = editor.widest() as f32 * editor.advance + SIDEWAYS_TAIL;
            let handle = (track.w * editor.view.w / content.max(1.0))
                .max(minimum)
                .min(track.w);
            let fraction =
                ((pointer.0 - grab - track.x) / (track.w - handle).max(1.0)).clamp(0.0, 1.0);
            editor.sideways = (fraction * (content - editor.view.w)).max(0.0).round();
        } else {
            let content = editor.content_height();
            let handle = (track.h * editor.view.h / content.max(1.0))
                .max(minimum)
                .min(track.h);
            let fraction =
                ((pointer.1 - grab - track.y) / (track.h - handle).max(1.0)).clamp(0.0, 1.0);
            let goal = fraction * editor.max_scroll();
            editor.scroll_to(goal, false, 0);
        }
        self.request_redraw();
    }

    pub(super) fn editor_card_area(&self, c: &Canvas) -> Area {
        let (width, height) = EDITOR_SIZE;
        let w = c.px(width).min(self.window.width as f32 * EDITOR_SHARE);
        let h = c.px(height).min(self.window.height as f32 * EDITOR_SHARE);
        Area::new(
            ((self.window.width as f32 - w) / 2.0).round(),
            ((self.window.height as f32 - h) / 2.0).round(),
            w,
            h,
        )
    }

    pub(super) fn draw_editor_card(&mut self, c: &mut Canvas, area: Area) {
        let Some(Card::Editor(mut editor)) = self.overlay.card.take() else {
            return;
        };
        self.draw_editor(c, area, &mut editor);
        self.overlay.card = Some(Card::Editor(editor));
    }

    fn draw_editor(&mut self, c: &mut Canvas, area: Area, editor: &mut FileEditor) {
        let content = widgets::card(c, area, &editor.name);
        if editor.dirty() {
            let pad = c.px(theme::CARD_PADDING);
            let title = c.measure(&editor.name, theme::TITLE_TEXT_SIZE, Weight::Bold);
            let x = area.x + pad + title + c.px(10.0);
            c.label(
                "Edited",
                Area::new(x, area.y + c.px(10.0), content.right() - x, c.px(30.0)),
                theme::SMALL_TEXT_SIZE,
                Weight::Regular,
                theme::ink_secondary(),
                Align::Left,
            );
        }
        let button_h = c.px(theme::BUTTON_HEIGHT);
        let bottom = area.bottom() - c.px(theme::CARD_PADDING) - button_h;
        let frame = Area::new(
            content.x,
            content.y,
            content.w,
            bottom - c.px(12.0) - content.y,
        );
        self.draw_code(c, frame, editor);
        self.draw_editor_foot(c, Area::new(content.x, bottom, content.w, button_h), editor);
    }

    fn draw_code(&mut self, c: &mut Canvas, frame: Area, editor: &mut FileEditor) {
        let radius = c.px(theme::RADIUS);
        let line = widgets::px(c.scale, 1.0).max(1.0);
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            frame.x,
            frame.y,
            frame.w,
            frame.h,
            radius,
            theme::surface(Level::Log),
        );
        canvas::stroke_rounded_rect(
            &mut c.pixmap,
            frame.x,
            frame.y,
            frame.w,
            frame.h,
            radius,
            line,
            theme::surface(Level::Border),
        );
        self.regions.overlay.push((frame, Control::EditorText));

        let size = c.text_size(theme::EDITOR_TEXT_SIZE);
        let advance = c.text.mono_advance(size);
        let row = c.px(theme::EDITOR_ROW_HEIGHT);
        let bar = c.px(theme::SCROLLBAR_WIDTH);
        let digits = editor.lines.len().to_string().len().max(SHORTEST_GUTTER);
        let gutter = (digits as f32 * advance + c.px(GUTTER_PADDING)).round();
        let view = Area::new(
            frame.x + gutter,
            frame.y + c.px(6.0),
            frame.w - gutter - bar - c.px(8.0),
            frame.h - c.px(12.0) - bar,
        );
        editor.frame = frame;
        editor.view = view;
        editor.row = row;
        editor.advance = advance;
        if editor.scroll.target() > editor.max_scroll() {
            let max = editor.max_scroll();
            editor.scroll_to(max, false, 0);
        }
        if editor.follow {
            editor.reveal_caret();
            editor.follow = false;
        }

        let offset = editor.scroll.value().clamp(0.0, editor.max_scroll());
        let first = (offset / row).floor() as usize;
        let shown = (view.h / row).ceil() as usize + 1;
        let last = (first + shown).min(editor.lines.len());
        let origin = view.x - editor.sideways;
        let (start, end) = editor.selection();
        let selecting = editor.has_selection();
        let focused = self.focused(Control::EditorText);
        let inside = Area::new(frame.x + line, view.y, frame.w - line * 2.0, view.h);
        let code_clip = Area::new(view.x, view.y, view.w + c.px(2.0), view.h);
        let numbers = Area::new(frame.x, view.y, gutter - c.px(14.0), view.h);

        for index in first..last {
            let y = (view.y + index as f32 * row - offset).round();
            if index == editor.caret.line && !selecting {
                let band = Area::new(inside.x, y, inside.w, row).intersect(&inside);
                canvas::fill_rect(
                    &mut c.pixmap,
                    band.x,
                    band.y,
                    band.w,
                    band.h,
                    theme::ink(0.045),
                );
            }
            let text = &editor.lines[index];
            if selecting && (start.line..=end.line).contains(&index) {
                let from = if index == start.line {
                    display_column(text, start.column)
                } else {
                    0
                };
                let to = if index == end.line {
                    display_column(text, end.column)
                } else {
                    display_column(text, text.len()) + 1
                };
                let band = Area::new(
                    origin + from as f32 * advance,
                    y,
                    (to - from) as f32 * advance,
                    row,
                )
                .intersect(&code_clip);
                canvas::fill_rect(
                    &mut c.pixmap,
                    band.x,
                    band.y,
                    band.w,
                    band.h,
                    theme::accent_alpha(0.28),
                );
            }
            let top = c
                .text
                .top_for_middle(y + row / 2.0, size, Weight::Mono)
                .round();
            let current = index == editor.caret.line;
            c.text.set_clip(Some(numbers.clip()));
            let number = (index + 1).to_string();
            c.text.draw(
                &mut c.pixmap,
                &number,
                numbers.x,
                top,
                size,
                if current {
                    Weight::MonoBold
                } else {
                    Weight::Mono
                },
                if current {
                    theme::ink(1.0)
                } else {
                    theme::ink_secondary()
                },
                numbers.w,
                Align::Right,
            );
            let spans = editor.spans(index);
            let text = &editor.lines[index];
            c.text.set_clip(Some(code_clip.clip()));
            let mut column = 0;
            for span in spans {
                let color = token_color(span.token);
                for (piece_index, piece) in text[span.start..span.end].split('\t').enumerate() {
                    if piece_index > 0 {
                        column = (column / TAB_WIDTH + 1) * TAB_WIDTH;
                    }
                    if piece.is_empty() {
                        continue;
                    }
                    c.text.draw_run(
                        &mut c.pixmap,
                        piece,
                        origin + column as f32 * advance,
                        top,
                        size,
                        Weight::Mono,
                        color,
                    );
                    column += piece.chars().count();
                }
            }
        }
        c.text.set_clip(None);

        if focused && self.caret_on() && editor.closing == Closing::Open {
            let caret = editor.caret;
            let x = (origin
                + display_column(&editor.lines[caret.line], caret.column) as f32 * advance)
                .round();
            let y = (view.y + caret.line as f32 * row - offset).round();
            let mark =
                Area::new(x, y + c.px(2.0), c.px(2.0), row - c.px(4.0)).intersect(&code_clip);
            canvas::fill_rect(
                &mut c.pixmap,
                mark.x,
                mark.y,
                mark.w,
                mark.h,
                theme::ink(0.9),
            );
        }

        let (down, across) = scroll_tracks(frame, c.scale);
        let hover = match self.input.drag {
            Some(Drag::EditorScroll { .. }) => 1.0,
            _ => self.hover_amount(Control::EditorScroll),
        };
        if let Some(handle) = widgets::scrollbar(
            c,
            down,
            editor.content_height(),
            view.h,
            offset,
            hover,
            false,
        ) {
            self.regions.overlay.push((handle, Control::EditorScroll));
        }
        let wide = editor.widest() as f32 * advance + SIDEWAYS_TAIL;
        let hover = match self.input.drag {
            Some(Drag::EditorSideways { .. }) => 1.0,
            _ => self.hover_amount(Control::EditorSideways),
        };
        if let Some(handle) = widgets::scrollbar(
            c,
            across,
            wide.max(editor.sideways + view.w),
            view.w,
            editor.sideways,
            hover,
            true,
        ) {
            self.regions.overlay.push((handle, Control::EditorSideways));
        }
    }

    fn draw_editor_foot(&mut self, c: &mut Canvas, foot: Area, editor: &FileEditor) {
        let gap = c.px(theme::SPACING);
        let buttons: &[(&str, EditorButton, bool)] = match editor.closing {
            Closing::Asking => &[
                ("Discard", EditorButton::Discard, true),
                ("Save", EditorButton::SaveAndClose, !editor.saving),
                ("Cancel", EditorButton::Keep, true),
            ],
            _ => &[
                ("Save", EditorButton::Save, editor.dirty() && !editor.saving),
                ("Close", EditorButton::Close, true),
            ],
        };
        let mut right = foot.right();
        for (label, button, enabled) in buttons.iter().rev() {
            let width = widgets::button_width(c, label).max(c.px(theme::CARD_BUTTON_WIDTH));
            let area = Area::new(right - width, foot.y, width, foot.h);
            let control = Control::EditorButton(*button);
            widgets::button(
                c,
                area,
                label,
                Look {
                    focused: self.ring(control),
                    ..Look::new(self.hover_amount(control), *enabled)
                },
            );
            self.regions.overlay.push((area, control));
            right = area.x - gap;
        }
        let status = Area::new(foot.x, foot.y, right - foot.x - gap, foot.h);
        let (text, color) = if let Some(fault) = &editor.fault {
            (fault.clone(), theme::error())
        } else if editor.closing == Closing::Asking {
            ("Unsaved changes".to_string(), theme::warning())
        } else {
            let caret = editor.caret;
            let column = display_column(&editor.lines[caret.line], caret.column) + 1;
            let mut text = format!("Ln {}, Col {}", caret.line + 1, column);
            let selected = editor.selected_count();
            if selected > 0 {
                text.push_str(&format!(" ({selected} selected)"));
            }
            (text, theme::ink_secondary())
        };
        let width = c.label(
            &text,
            status,
            theme::SMALL_TEXT_SIZE,
            Weight::Regular,
            color,
            Align::Left,
        );
        let language = Area::new(
            status.x + width + c.px(18.0),
            status.y,
            (status.w - width - c.px(18.0)).max(0.0),
            status.h,
        );
        c.label(
            editor.language.label(),
            language,
            theme::SMALL_TEXT_SIZE,
            Weight::Regular,
            theme::ink_secondary(),
            Align::Left,
        );
    }

    pub(super) fn editor_menu(&mut self) {
        let items = self.editor_entries();
        let anchor = Area::new(self.input.pointer.0, self.input.pointer.1, 0.0, 0.0);
        self.open_menu(MenuKind::Editor, items, anchor, false);
    }
}
