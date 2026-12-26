use super::editor_view::editable;
use super::widgets::Area;
use super::{
    Application, Card, CardButton, Control, DOUBLE_CLICK, Drag, MenuKind, Pick, Switch,
    TOOLTIP_DELAY, settings_card, theme,
};
use crate::actions;
use crate::log::{Filter, Kind, Line};
use crate::tree::NodeKind;
use std::time::Instant;
use winit::window::CursorIcon;

impl Application {
    pub(super) fn control_at(&self, point: (f32, f32)) -> Option<Control> {
        let overlay = self
            .regions
            .overlay
            .iter()
            .rev()
            .find(|(a, _)| a.contains(point))
            .map(|(_, c)| *c);
        if overlay.is_some() || self.overlay.card.is_some() {
            return overlay;
        }
        self.regions
            .log
            .iter()
            .rev()
            .find(|(a, _)| a.contains(point))
            .or_else(|| {
                self.regions
                    .main
                    .iter()
                    .rev()
                    .find(|(a, _)| a.contains(point))
            })
            .map(|(_, c)| *c)
    }

    pub fn area_of(&self, control: Control) -> Option<Area> {
        self.regions
            .overlay
            .iter()
            .chain(&self.regions.log)
            .chain(&self.regions.main)
            .find(|(_, c)| *c == control)
            .map(|(a, _)| *a)
    }

    pub(super) fn update_hover(&mut self) {
        let hover = if self.input.drag.is_some() {
            self.input.hover
        } else {
            self.control_at(self.input.pointer)
        };
        if hover != self.input.hover {
            if let Some(old) = self.input.hover {
                self.fade(old, 0.0, theme::HOVER_OUT);
            }
            if let Some(new) = hover {
                self.fade(new, 1.0, theme::HOVER_IN);
            }
            self.input.hover = hover;
            self.input.hover_since = Instant::now();
            if let Some(menu) = self.overlay.menu.as_mut() {
                menu.highlight = None;
            }
            self.request_redraw();
        }
        let icon = match hover {
            Some(Control::Splitter) => CursorIcon::RowResize,
            Some(c) if c.is_field() => CursorIcon::Text,
            Some(Control::LogArea | Control::EditorText) => CursorIcon::Text,
            _ => CursorIcon::Default,
        };
        let icon = if matches!(self.input.drag, Some(Drag::Splitter { .. })) {
            CursorIcon::RowResize
        } else {
            icon
        };
        if icon != self.window.cursor_icon {
            self.window.cursor_icon = icon;
            if let Some(window) = &self.window.handle {
                window.set_cursor(icon);
            }
        }
    }

    pub(super) fn press(&mut self) {
        self.input.focus_visible = false;
        let control = self.control_at(self.input.pointer);
        let double = matches!((self.input.last_click, control), (Some((at, last)), Some(now)) if last == now && at.elapsed() < DOUBLE_CLICK);
        self.input.last_click = control.map(|clicked| (Instant::now(), clicked));
        if self.overlay.menu.is_some()
            && !self.overlay.menu_closing
            && !matches!(control, Some(Control::MenuItem(_) | Control::MenuArea))
        {
            let owner = match self.overlay.menu.as_ref().map(|menu| menu.kind) {
                Some(MenuKind::Tools) => Some(Control::Tools),
                Some(MenuKind::Target) => Some(Control::Target),
                Some(MenuKind::Kinds) => Some(Control::MoreKinds),
                _ => None,
            };
            self.close_menu();
            if control == owner
                || !matches!(
                    control,
                    Some(
                        Control::Preferences
                            | Control::Tools
                            | Control::Target
                            | Control::AllKinds
                            | Control::AssetKind(_)
                    )
                )
            {
                return;
            }
        }
        let Some(control) = control else {
            self.input.focus = None;
            return self.request_redraw();
        };
        self.input.pressed = Some(control);
        if control.is_field() {
            if self.field_text(control).is_some() && self.field_enabled(control) {
                self.input.focus = Some(control);
                self.input.caret_since = Instant::now();
                self.place_caret(control, double);
                self.input.drag = Some(Drag::Field(control));
            }
            return self.request_redraw();
        }
        if control.focusable() {
            self.input.focus = Some(control);
        } else if !matches!(control, Control::MenuItem(_) | Control::MenuArea) {
            self.input.focus = None;
        }
        match control {
            Control::Splitter => {
                self.input.drag = Some(Drag::Splitter {
                    start_y: self.input.pointer.1,
                    start_split: self.settings.log_split,
                })
            }
            Control::TreeScroll => {
                let grab = self
                    .area_of(control)
                    .map_or(0.0, |area| self.input.pointer.1 - area.y);
                self.input.drag = Some(Drag::TreeScroll { grab });
            }
            Control::TabScroll => {
                let grab = self
                    .area_of(control)
                    .map_or(0.0, |area| self.input.pointer.0 - area.x);
                self.input.drag = Some(Drag::TabScroll { grab });
            }
            Control::LogScroll => {
                let grab = self
                    .area_of(control)
                    .map_or(0.0, |area| self.input.pointer.1 - area.y);
                self.input.drag = Some(Drag::LogScroll { grab });
            }
            Control::LogHorizontal => {
                let grab = self
                    .area_of(control)
                    .map_or(0.0, |area| self.input.pointer.0 - area.x);
                self.input.drag = Some(Drag::LogHorizontal { grab });
            }
            Control::AssetScroll => {
                let grab = self
                    .area_of(control)
                    .map_or(0.0, |area| self.input.pointer.1 - area.y);
                self.input.drag = Some(Drag::AssetScroll { grab });
            }
            Control::EditorText => self.editor_press(double),
            Control::EditorScroll => {
                let grab = self
                    .area_of(control)
                    .map_or(0.0, |area| self.input.pointer.1 - area.y);
                self.input.drag = Some(Drag::EditorScroll { grab });
            }
            Control::EditorSideways => {
                let grab = self
                    .area_of(control)
                    .map_or(0.0, |area| self.input.pointer.0 - area.x);
                self.input.drag = Some(Drag::EditorSideways { grab });
            }
            Control::EditorButton(_) => self.input.focus = Some(Control::EditorText),
            Control::AssetHit(index) => {
                self.select_asset(index);
                if double {
                    self.card_button(CardButton::Confirm);
                }
            }
            Control::Slider(slider) if self.enabled(control) => {
                self.input.drag = Some(Drag::Slider(slider));
                self.slide(slider);
            }
            Control::LogArea => {
                self.input.focus = Some(Control::LogArea);
                self.log_press(double);
                self.input.drag = Some(Drag::LogSelect);
            }
            Control::TreeRow(index) => {
                self.input.focus = Some(Control::TreeArea);
                if self
                    .rows()
                    .get(index)
                    .is_some_and(|row| row.kind == NodeKind::ListZones)
                {
                    self.list_casc(self.tab);
                    self.request_redraw();
                    return;
                }
                let modifiers = self.input.modifiers;
                if modifiers.control_key() || modifiers.shift_key() {
                    return self.mark_row(index, modifiers.shift_key());
                }
                self.tree.marked.clear();
                let row = self.rows().get(index).cloned();
                let root = row.as_ref().is_some_and(|row| row.kind == NodeKind::Root);
                self.select_row(Some(index));
                match row {
                    Some(row) if double && editable(&row) => self.edit_file(row.path),
                    _ if root || double => self.toggle_row(index, None),
                    _ => {}
                }
            }
            Control::TreeToggle(index) => {
                self.input.focus = Some(Control::TreeArea);
                self.toggle_row(index, None);
            }
            _ => {}
        }
        self.request_redraw();
    }

    pub(super) fn release(&mut self) {
        let control = self.control_at(self.input.pointer);
        let pressed = self.input.pressed.take();
        let drag = self.input.drag.take();
        if matches!(drag, Some(Drag::Splitter { .. })) {
            self.save();
        }
        if let (Some(control), Some(pressed)) = (control, pressed) {
            if control == pressed && drag.is_none() {
                self.activate(control);
            }
        }
        self.update_hover();
        self.request_redraw();
    }

    pub(super) fn place_caret(&mut self, control: Control, double: bool) {
        let Some(area) = self.area_of(control) else {
            return;
        };
        let Some(canvas) = self.window.canvas.as_ref() else {
            return;
        };
        let focused = self.input.focus == Some(control);
        let Some(edit) = self.field_text(control) else {
            return;
        };
        let offset =
            crate::ui::widgets::field_offset(canvas, area, edit, focused, self.input.pointer.0);
        let extend = self.input.modifiers.shift_key();
        if let Some(edit) = self.field_mut(control) {
            if double {
                edit.select_word_at(offset);
            } else {
                edit.place(offset, extend);
            }
        }
    }

    pub(super) fn activate(&mut self, control: Control) {
        if let Control::MenuItem(index) = control {
            return self.choose_menu(index);
        }
        if !self.enabled(control) {
            return;
        }
        match control {
            Control::Preferences => self.open_settings(),
            Control::Tools => {
                if let Some(anchor) = self.area_of(Control::Tools) {
                    let items = self.tool_entries();
                    self.open_menu(MenuKind::Tools, items, anchor, true);
                }
            }
            Control::Tab(game) => self.switch_tab(game),
            Control::SetFolder => self.pick(Pick::GameFolder(self.tab)),
            Control::Locate => self.pick(Pick::Zonetool),
            Control::Export => self.export(None),
            Control::Target => {
                if let Some(anchor) = self.area_of(Control::Target) {
                    let items = self.target_entries();
                    self.open_menu(MenuKind::Target, items, anchor, true);
                }
            }
            Control::GenerateCsv => {
                self.settings.generate_csv = !self.settings.generate_csv;
                self.toggled(control, self.settings.generate_csv);
                self.save();
            }
            Control::RebuildAfterReflections => {
                self.settings.rebuild_after_reflections = !self.settings.rebuild_after_reflections;
                self.toggled(control, self.settings.rebuild_after_reflections);
                self.save();
            }
            Control::MoveToUsermaps => {
                self.settings.move_to_usermaps = !self.settings.move_to_usermaps;
                self.toggled(control, self.settings.move_to_usermaps);
                self.save();
            }
            Control::UsermapPreview => {
                self.settings.usermap_preview = !self.settings.usermap_preview;
                self.toggled(control, self.settings.usermap_preview);
                self.save();
            }
            Control::AutoConvert => {
                self.settings.auto_convert = !self.settings.auto_convert;
                self.toggled(control, self.settings.auto_convert);
                self.save();
            }
            Control::Cheats => {
                self.settings.cheats = !self.settings.cheats;
                self.toggled(control, self.settings.cheats);
                self.save();
            }
            Control::Developer => {
                self.settings.developer = !self.settings.developer;
                self.toggled(control, self.settings.developer);
                self.save();
            }
            Control::BuildZone => {
                if let Some(environment) = self.environment() {
                    let job = actions::build_zone(
                        &self.settings,
                        &environment,
                        self.tab,
                        &self.tree.info.zone,
                    );
                    self.start_job(job);
                }
            }
            Control::Reflections => {
                let client = actions::client::for_game(self.tab);
                if let (Some(client), Some(environment)) = (client, self.environment()) {
                    let job = client.compile_reflections(
                        &self.settings,
                        &environment,
                        &self.tree.info.zone,
                    );
                    self.start_job(job);
                }
            }
            Control::RunMap => {
                self.save();
                let Some(client) = actions::client::for_game(self.tab) else {
                    return;
                };
                match client.run_map(&self.settings, &self.tree.info.zone) {
                    Ok(line) => {
                        self.log.push(Line::new(Kind::Plain, line));
                        self.request_log_redraw();
                    }
                    Err(message) => self.open_card(Card::Message {
                        title: "Error".into(),
                        text: message,
                    }),
                }
            }
            Control::Stop => self.stop(),
            Control::ClearLog => self.clear_log(),
            Control::Infos => self.toggle_filter(Filter::Info),
            Control::Warnings => self.toggle_filter(Filter::Warning),
            Control::Errors => self.toggle_filter(Filter::Error),
            Control::FindClose => {
                self.log_pane.find = None;
                self.log_pane.find_hit = None;
                self.input.focus = None;
            }
            Control::NewLines => self.follow_bottom(),
            Control::CardButton(button) => self.card_button(button),
            Control::EditorButton(button) => self.editor_button(button),
            Control::Scrim => {
                let guided = matches!(
                    self.overlay.card,
                    Some(Card::Install | Card::Setup | Card::Tour { .. })
                );
                if !guided {
                    self.close_card();
                }
            }
            Control::Section(section) => {
                let changed = matches!(&self.overlay.card, Some(Card::Settings(card)) if card.section != section);
                if changed {
                    self.cross_fade(self.section_area);
                }
                if let Some(Card::Settings(card)) = self.overlay.card.as_mut() {
                    card.section = section;
                    card.invalid = None;
                }
            }
            Control::SetupDownload => self.choose_download(),
            Control::ZonetoolUpdate => self.choose_download(),
            Control::NeverInstall => self.never_install(),
            Control::InstallApp => self.show_card(Card::Install),
            Control::StartTour => self.start_tour(),
            Control::TourBack => self.step_tour(true),
            Control::Link(index) => {
                if let Some((_, url)) = settings_card::LINKS.get(index as usize) {
                    crate::platform::open(std::path::Path::new(url));
                }
            }
            Control::OpenLogs => self.open_logs(),
            Control::References => self.flip_references(),
            Control::AllKinds => self.pick_kind(None),
            Control::AssetKind(index) => self.pick_kind(Some(index)),
            Control::MoreKinds => self.more_kinds(),
            Control::AssetDownload => self.download_listing(),
            Control::AssetPick => self.pick_listing(),
            Control::AssetOpen => self.open_listing(),
            Control::SetupZonetool => self.pick(Pick::Zonetool),
            Control::SetupFolder(game) => self.pick(Pick::GameFolder(game)),
            Control::Browse(game) => self.pick(Pick::SettingsFolder(game)),
            Control::ZonetoolBrowse => self.pick(Pick::SettingsZonetool),
            Control::OpenPath(_) | Control::ZonetoolOpen => {
                if let Some(Card::Settings(card)) = &self.overlay.card {
                    if let Ok(path) = card.open_target(control) {
                        crate::platform::reveal(&path);
                    }
                }
            }
            Control::Threads(threads) => {
                if let Some(Card::Settings(card)) = self.overlay.card.as_mut() {
                    card.draft.threads = threads;
                }
            }
            Control::ImageSize(size) => {
                if let Some(Card::Settings(card)) = self.overlay.card.as_mut() {
                    card.draft.max_image_size = size;
                }
            }
            Control::Scheme(mode) => self.edit_appearance(|draft| draft.set_mode(mode)),
            Control::Backdrop(style) => {
                self.edit_appearance(|draft| draft.backdrop = style.name().into())
            }
            Control::BackdropColors(colors) => {
                self.edit_appearance(|draft| draft.backdrop_colors = colors.name().into())
            }
            Control::Accent(accent) => {
                self.edit_appearance(|draft| draft.accent = accent.name().into())
            }
            Control::TextSize(size) => {
                self.edit_appearance(|draft| draft.text_size = size.name().into())
            }
            Control::Switch(switch) => {
                let on = match self.overlay.card.as_mut() {
                    Some(Card::Settings(card)) => card.flip(switch),
                    _ => return,
                };
                if switch == Switch::Animations {
                    self.edit_appearance(|_| {});
                }
                self.toggled(control, on);
            }
            _ => {}
        }
        self.request_redraw();
    }

    pub(super) fn context_press(&mut self) {
        if self.overlay.card.is_some() {
            if self.editing_file()
                && self.control_at(self.input.pointer) == Some(Control::EditorText)
            {
                self.editor_menu();
            }
            return;
        }
        if self.overlay.menu.is_some() {
            self.close_menu();
        }
        match self.control_at(self.input.pointer) {
            Some(Control::TreeRow(index)) => {
                self.select_row(Some(index));
                let Some(row) = self.rows().get(index).cloned() else {
                    return;
                };
                let items = self.tree_entries(&row);
                let anchor = Area::new(self.input.pointer.0, self.input.pointer.1, 0.0, 0.0);
                self.open_menu(MenuKind::Tree(index), items, anchor, false);
            }
            Some(Control::LogArea) => {
                let items = self.log_entries();
                let anchor = Area::new(self.input.pointer.0, self.input.pointer.1, 0.0, 0.0);
                self.open_menu(MenuKind::Log, items, anchor, false);
            }
            _ => {}
        }
    }

    pub(super) fn pointer_moved(&mut self) {
        match self.input.drag {
            Some(Drag::Splitter {
                start_y,
                start_split,
            }) => {
                let span = (self.layout.content_bottom - self.layout.content_top).max(1.0);
                let split =
                    (start_split - (self.input.pointer.1 - start_y) / span).clamp(0.12, 0.85);
                if (split - self.settings.log_split).abs() > f32::EPSILON {
                    self.settings.log_split = split;
                    self.request_redraw();
                }
            }
            Some(Drag::TreeScroll { grab }) => {
                let track = self.layout.tree;
                let row = self.px(theme::ROW_HEIGHT);
                let content = self.rows().len() as f32 * row;
                let view = track.h - self.px(8.0);
                let handle = (track.h * view / content.max(1.0))
                    .max(self.px(24.0))
                    .min(track.h);
                let fraction = ((self.input.pointer.1 - grab - track.y)
                    / (track.h - handle).max(1.0))
                .clamp(0.0, 1.0);
                self.set_tree_scroll(fraction * (content - view), false);
            }
            Some(Drag::TabScroll { grab }) => self.drag_tab_scroll(grab),
            Some(Drag::LogScroll { grab }) => self.drag_log_scroll(grab),
            Some(Drag::LogHorizontal { grab }) => self.drag_log_horizontal(grab),
            Some(Drag::LogSelect) => self.log_drag(),
            Some(Drag::AssetScroll { grab }) => self.drag_assets(grab),
            Some(Drag::EditorSelect) => self.editor_drag(),
            Some(Drag::EditorScroll { grab }) => self.drag_editor_scroll(grab, false),
            Some(Drag::EditorSideways { grab }) => self.drag_editor_scroll(grab, true),
            Some(Drag::Slider(slider)) => self.slide(slider),
            Some(Drag::Field(control)) => {
                let Some(area) = self.area_of(control) else {
                    return;
                };
                let Some(canvas) = self.window.canvas.as_ref() else {
                    return;
                };
                let Some(edit) = self.field_text(control) else {
                    return;
                };
                let offset = crate::ui::widgets::field_offset(
                    canvas,
                    area,
                    edit,
                    true,
                    self.input.pointer.0,
                );
                if let Some(edit) = self.field_mut(control) {
                    edit.place(offset, true);
                }
                self.request_redraw();
            }
            None => self.update_hover(),
        }
    }

    pub(super) fn wheel(&mut self, pixels: f32, sideways: f32) {
        if matches!(self.overlay.card, Some(Card::Assets(_))) && !self.overlay.card_closing {
            return self.scroll_assets(pixels);
        }
        if self.editing_file() && self.overlay.menu.is_none() {
            return self.scroll_editor(pixels);
        }
        if self.overlay.card.is_some() || self.overlay.menu.is_some() {
            return;
        }
        let point = self.input.pointer;
        if self.layout.tabs.contains(point) && self.layout.tabs_content > self.layout.tabs.w {
            let amount = if pixels.abs() >= sideways.abs() {
                pixels
            } else {
                sideways
            };
            let goal = self.motion.tab_scroll.target() - amount;
            self.set_tab_scroll(goal, true);
        } else if self.layout.log.contains(point) {
            self.scroll_log_by(-pixels);
        } else if self.layout.tree.contains(point) {
            let goal = self.tree.scroll.target() - pixels;
            self.set_tree_scroll(goal, true);
        }
    }

    pub fn tooltip_due(&self) -> bool {
        self.tooltip().is_some()
    }

    pub fn tooltip(&self) -> Option<(Area, String)> {
        let control = self.input.hover?;
        if self.input.drag.is_some()
            || self.overlay.menu.is_some()
            || self.input.hover_since.elapsed() < TOOLTIP_DELAY
        {
            return None;
        }
        Some((self.area_of(control)?, self.tooltip_text(control)?))
    }

    pub(super) fn tooltip_text(&self, control: Control) -> Option<String> {
        let text = match control {
            Control::Tab(game) if self.folder_set(game).is_err() => {
                format!("{} folder not set", game.label())
            }
            Control::Tab(game) => game.label().to_string(),
            Control::Accent(accent) => accent.label().to_string(),
            _ => match (self.allowed(control), control.hint()) {
                (Err(reason), Some(hint)) if control.explains() => format!("{hint} ({reason})"),
                (Err(reason), _) => reason,
                (Ok(()), hint) => hint?.to_string(),
            },
        };
        Some(text)
    }
}
