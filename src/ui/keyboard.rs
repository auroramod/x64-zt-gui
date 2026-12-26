use super::text_edit::{EditKey, TextEdit};
use super::widgets::Area;
use super::{Application, Card, CardButton, Control, PICK_ECHO, theme};
use crate::log::Kind;
use std::time::Instant;
use winit::event::{ElementState, KeyEvent};
use winit::keyboard::{Key, NamedKey};

pub fn set_clipboard(text: &str) {
    if text.is_empty() {
        return;
    }
    if let Ok(mut clipboard) = arboard::Clipboard::new() {
        let _ = clipboard.set_text(text.to_string());
    }
}

pub(super) fn get_clipboard() -> Option<String> {
    arboard::Clipboard::new().ok()?.get_text().ok()
}

impl Application {
    pub fn focused(&self, control: Control) -> bool {
        self.input.focus == Some(control)
    }

    pub fn ring(&self, control: Control) -> bool {
        self.input.focus_visible && self.input.focus == Some(control)
    }

    pub fn field_text(&self, control: Control) -> Option<&TextEdit> {
        match control {
            Control::RunArguments => Some(&self.run_arguments),
            Control::FindField => self.log_pane.find.as_ref(),
            Control::PromptField => match &self.overlay.card {
                Some(Card::Prompt { edit, .. }) => Some(edit),
                _ => None,
            },
            Control::AssetField => match &self.overlay.card {
                Some(Card::Assets(card)) => Some(&card.edit),
                _ => None,
            },
            _ => match &self.overlay.card {
                Some(Card::Settings(card)) => card.edit(control),
                _ => None,
            },
        }
    }

    pub(super) fn field_mut(&mut self, control: Control) -> Option<&mut TextEdit> {
        match control {
            Control::RunArguments => Some(&mut self.run_arguments),
            Control::FindField => self.log_pane.find.as_mut(),
            Control::PromptField => match &mut self.overlay.card {
                Some(Card::Prompt { edit, .. }) => Some(edit),
                _ => None,
            },
            Control::AssetField => match &mut self.overlay.card {
                Some(Card::Assets(card)) => Some(&mut card.edit),
                _ => None,
            },
            _ => match &mut self.overlay.card {
                Some(Card::Settings(card)) => card.edit_mut(control),
                _ => None,
            },
        }
    }

    pub(super) fn focus_order(&self) -> Vec<Control> {
        let list: Box<dyn Iterator<Item = &(Area, Control)>> = if self.overlay.card.is_some() {
            Box::new(self.regions.overlay.iter())
        } else {
            Box::new(self.regions.main.iter().chain(&self.regions.log))
        };
        list.map(|(_, c)| *c)
            .filter(|control| {
                control.focusable()
                    && self.enabled(*control)
                    && (!control.is_field() || self.field_text(*control).is_some())
            })
            .collect()
    }

    pub(super) fn move_focus(&mut self, backwards: bool) {
        let order = self.focus_order();
        if order.is_empty() {
            return;
        }
        let current = self
            .input
            .focus
            .and_then(|focused| order.iter().position(|candidate| *candidate == focused));
        let next = match (current, backwards) {
            (None, false) => 0,
            (None, true) => order.len() - 1,
            (Some(i), false) => (i + 1) % order.len(),
            (Some(i), true) => (i + order.len() - 1) % order.len(),
        };
        self.input.focus = Some(order[next]);
        if let Some(Control::Tab(game)) = self.input.focus {
            self.motion.reveal_tab = Some(game);
        }
        self.input.focus_visible = true;
        self.input.caret_since = Instant::now();
        if let Some(edit) = self.input.focus.and_then(|focused| self.field_mut(focused)) {
            edit.select_all();
        }
        self.request_redraw();
    }

    pub(super) fn handle_key(&mut self, event: KeyEvent) {
        if event.state != ElementState::Pressed {
            return;
        }
        let control = self.input.modifiers.control_key();
        let shift = self.input.modifiers.shift_key();
        self.input.caret_since = Instant::now();
        if self.overlay.menu.is_some() && !self.overlay.menu_closing {
            match &event.logical_key {
                Key::Named(NamedKey::Escape) => self.close_menu(),
                Key::Named(NamedKey::ArrowDown | NamedKey::ArrowUp) => {
                    let down = event.logical_key == Key::Named(NamedKey::ArrowDown);
                    if let Some(menu) = self.overlay.menu.as_mut() {
                        let n = menu.items.len();
                        let mut at = menu.highlight.unwrap_or(if down { n - 1 } else { 0 });
                        for _ in 0..n {
                            at = if down { (at + 1) % n } else { (at + n - 1) % n };
                            if menu.items[at].enabled {
                                break;
                            }
                        }
                        menu.highlight = Some(at);
                    }
                    self.request_redraw();
                }
                Key::Named(NamedKey::Enter | NamedKey::Space) => {
                    if let Some(index) = self.overlay.menu.as_ref().and_then(|menu| menu.highlight)
                    {
                        self.choose_menu(index);
                    }
                }
                _ => {}
            }
            return;
        }
        if self.editing_file() {
            self.input.focus = Some(Control::EditorText);
            return self.editor_key(&event, control, shift);
        }
        if let Key::Named(NamedKey::Tab) = event.logical_key {
            return self.move_focus(shift);
        }
        if matches!(self.overlay.card, Some(Card::Tour { .. })) && !self.overlay.card_closing {
            match &event.logical_key {
                Key::Named(NamedKey::ArrowRight) => return self.step_tour(false),
                Key::Named(NamedKey::ArrowLeft) => return self.step_tour(true),
                Key::Named(NamedKey::Enter) if self.input.focus.is_none() => {
                    return self.step_tour(false);
                }
                _ => {}
            }
        }
        if let Key::Named(NamedKey::Escape) = event.logical_key {
            if event.repeat
                || self.picking
                || self.picked_at.is_some_and(|at| at.elapsed() < PICK_ECHO)
            {
                return;
            }
            if self.overlay.card.is_some() {
                self.close_card();
            } else if self.log_pane.find.is_some() {
                self.log_pane.find = None;
                self.log_pane.find_hit = None;
                self.input.focus = None;
            } else {
                self.input.focus = None;
                self.log_pane.selection = None;
            }
            return self.request_redraw();
        }
        if control
            && matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("l"))
            && self.overlay.card.is_none()
        {
            return self.open_logs();
        }
        if control && event.logical_key == Key::Character("f".into()) && self.overlay.card.is_none()
        {
            if self.log_pane.find.is_none() {
                self.log_pane.find = Some(TextEdit::default());
            }
            if let Some(find) = self.log_pane.find.as_mut() {
                find.select_all();
            }
            self.input.focus = Some(Control::FindField);
            return self.request_redraw();
        }
        if self.input.focus == Some(Control::AssetField) {
            let page = self.page_rows();
            let step = match &event.logical_key {
                Key::Named(NamedKey::ArrowDown) => Some(1),
                Key::Named(NamedKey::ArrowUp) => Some(-1),
                Key::Named(NamedKey::PageDown) => Some(page),
                Key::Named(NamedKey::PageUp) => Some(-page),
                _ => None,
            };
            if let Some(step) = step {
                return self.step_asset(step);
            }
            if control
                && matches!(&event.logical_key, Key::Character(c) if c.eq_ignore_ascii_case("c"))
                && self.copy_asset()
            {
                return;
            }
        }
        if let Some(field) = self.input.focus.filter(|focused| focused.is_field()) {
            return self.field_key(field, &event, control, shift);
        }
        match (&event.logical_key, self.input.focus) {
            (Key::Named(NamedKey::Enter | NamedKey::Space), Some(focused))
                if !matches!(focused, Control::TreeArea | Control::LogArea) =>
            {
                self.activate(focused);
            }
            (Key::Named(NamedKey::ArrowDown | NamedKey::ArrowUp), Some(Control::TreeArea)) => {
                let down = event.logical_key == Key::Named(NamedKey::ArrowDown);
                let n = self.rows().len();
                if n > 0 {
                    let next = match self.tree.selected {
                        None => 0,
                        Some(i) if down => (i + 1).min(n - 1),
                        Some(i) => i.saturating_sub(1),
                    };
                    self.select_row(Some(next));
                    self.scroll_tree_to(next);
                }
            }
            (
                Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight),
                Some(Control::Slider(slider)),
            ) if self.enabled(Control::Slider(slider)) => {
                let (_, _, step) = slider.range();
                let step = if event.logical_key == Key::Named(NamedKey::ArrowRight) {
                    step
                } else {
                    -step
                };
                if let Some(Card::Settings(card)) = &self.overlay.card {
                    let value = slider.value(&card.draft) + step;
                    self.set_slider(slider, value);
                }
            }
            (Key::Named(NamedKey::ArrowRight), Some(Control::TreeArea)) => {
                if let Some(index) = self.tree.selected {
                    self.toggle_row(index, Some(true));
                }
            }
            (Key::Named(NamedKey::ArrowLeft), Some(Control::TreeArea)) => {
                if let Some(index) = self.tree.selected {
                    if self.tree.is_parent.get(index).copied().unwrap_or(false)
                        && !self.is_collapsed(index)
                    {
                        self.toggle_row(index, Some(false));
                    } else if let Some(depth) = self
                        .rows()
                        .get(index)
                        .map(|row| row.depth)
                        .filter(|depth| *depth > 0)
                    {
                        if let Some(parent) = self.rows()[..index]
                            .iter()
                            .rposition(|row| row.depth < depth)
                        {
                            self.select_row(Some(parent));
                            self.scroll_tree_to(parent);
                        }
                    }
                }
            }
            (Key::Named(NamedKey::Enter | NamedKey::Space), Some(Control::TreeArea)) => {
                if let Some(index) = self.tree.selected {
                    self.toggle_row(index, None);
                }
            }
            (Key::Character(c), _) if control && c.as_str() == "c" => self.copy_log_selection(),
            (Key::Character(c), Some(Control::LogArea)) if control && c.as_str() == "a" => {
                self.select_all_log()
            }
            (Key::Named(NamedKey::End), _) if self.overlay.card.is_none() => self.follow_bottom(),
            (Key::Named(NamedKey::F8), _) if self.overlay.card.is_none() => {
                self.jump_to_mark(if shift { Kind::Warning } else { Kind::Error });
            }
            (Key::Named(NamedKey::Home), Some(Control::LogArea)) => {
                self.log_pane.follow = false;
                self.log_pane.scroll.toward(0.0, theme::SCROLL_EASE);
                self.request_redraw();
            }
            (Key::Named(NamedKey::PageDown | NamedKey::PageUp), _)
                if self.overlay.card.is_none() =>
            {
                let page = self.layout.log_text.h * 0.9;
                self.scroll_log_by(if event.logical_key == Key::Named(NamedKey::PageDown) {
                    page
                } else {
                    -page
                });
            }
            _ => {}
        }
    }

    pub(super) fn field_key(
        &mut self,
        field: Control,
        event: &KeyEvent,
        control: bool,
        shift: bool,
    ) {
        let Some(edit) = self.field_mut(field) else {
            return;
        };
        let mut changed = false;
        match &event.logical_key {
            Key::Named(NamedKey::ArrowLeft) => edit.key(EditKey::Left, control, shift),
            Key::Named(NamedKey::ArrowRight) => edit.key(EditKey::Right, control, shift),
            Key::Named(NamedKey::Home) => edit.key(EditKey::Home, control, shift),
            Key::Named(NamedKey::End) => edit.key(EditKey::End, control, shift),
            Key::Named(NamedKey::Backspace) => {
                edit.key(EditKey::Backspace, control, shift);
                changed = true;
            }
            Key::Named(NamedKey::Delete) => {
                edit.key(EditKey::Delete, control, shift);
                changed = true;
            }
            Key::Named(NamedKey::Enter) => return self.field_enter(field, shift),
            Key::Character(c) if control => match c.as_str() {
                "a" => edit.select_all(),
                "c" => set_clipboard(edit.selected_text()),
                "x" => {
                    set_clipboard(edit.selected_text());
                    edit.delete_selection();
                    changed = true;
                }
                "v" => {
                    if let Some(text) = get_clipboard() {
                        let line: String = text.lines().next().unwrap_or("").to_string();
                        edit.insert(&line);
                        changed = true;
                    }
                }
                _ => {}
            },
            _ => {
                if let Some(text) = event.text.as_ref() {
                    let text: String = text
                        .chars()
                        .filter(|character| !character.is_control())
                        .collect();
                    if !text.is_empty() {
                        edit.insert(&text);
                        changed = true;
                    }
                }
            }
        }
        if changed {
            self.field_changed(field);
        }
        self.request_redraw();
    }

    pub(super) fn field_changed(&mut self, field: Control) {
        match field {
            Control::RunArguments => self.save(),
            Control::FindField => {
                self.log_pane.find_hit = None;
                self.find_next(false);
            }
            Control::AssetField => self.search_assets(),
            _ => {
                if let Some(Card::Settings(card)) = self.overlay.card.as_mut() {
                    card.invalid = None;
                }
            }
        }
    }

    pub(super) fn field_enter(&mut self, field: Control, shift: bool) {
        match field {
            Control::FindField => self.find_next(shift),
            Control::PromptField | Control::AssetField => self.card_button(CardButton::Confirm),
            Control::PathField(_) | Control::ZonetoolField => self.card_button(CardButton::Confirm),
            _ => {}
        }
        self.request_redraw();
    }
}
