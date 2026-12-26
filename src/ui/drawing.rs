use super::{Application, Card, CardButton, Control, MenuKind, Purpose};
use crate::actions;
use crate::actions::CacheItem;
use crate::game::Game;
use crate::tree::NodeKind;
use crate::ui::canvas::{self, Align, Weight};
use crate::ui::theme::{self, Level};
use crate::ui::widgets::{self, Area, Canvas, FieldLook, Look, TabLook, Tween};
use tiny_skia::Pixmap;

const TAB_SCROLL_GAP: f32 = 4.0;

impl Application {
    fn look(&self, control: Control) -> Look {
        Look {
            hover: self.hover_amount(control),
            pressed: self.input.pressed == Some(control) && self.input.hover == Some(control),
            enabled: self.enabled(control),
            focused: self.ring(control),
            ..Look::default()
        }
    }

    fn panel_height(&self, c: &Canvas) -> f32 {
        let b = c.px(theme::BUTTON_HEIGHT);
        let s = c.px(theme::SPACING);
        let check = c.px(22.0);
        let gap = c.px(18.0);
        let mut h = b + s + b + s + check;
        if self.tab.info().builds_zones {
            h += gap + b;
        }
        if actions::client::for_game(self.tab).is_some() {
            h += s + b + s + b + s + c.px(theme::FIELD_HEIGHT) + s + check;
            h += check + s;
            if self.tab.uses_usermaps() && !self.tab.builds_only_into_usermaps() {
                h += check + s;
            }
        }
        h
    }

    pub(super) fn draw_main(&mut self, c: &mut Canvas) {
        let (w, h) = (self.window.width as f32, self.window.height as f32);
        canvas::replace_rect(&mut c.pixmap, 0.0, 0.0, w, h, theme::surface(Level::Window));
        let m = c.px(theme::MARGIN);
        let s = c.px(theme::SPACING);
        let b = c.px(theme::BUTTON_HEIGHT);

        let mut x = m;
        for (label, control) in [
            ("Settings", Control::Preferences),
            ("Tools", Control::Tools),
        ] {
            let width = widgets::button_width(c, label).max(c.px(90.0));
            let area = Area::new(x, m, width, b);
            let open =
                control == Control::Tools
                    && self.overlay.menu.as_ref().is_some_and(|menu| {
                        menu.kind == MenuKind::Tools && !self.overlay.menu_closing
                    });
            let mut look = self.look(control);
            if open {
                look.hover = 1.0;
            }
            widgets::button(c, area, label, look);
            self.regions.main.push((area, control));
            x += width + s;
        }

        let panel_w = c.px(theme::RIGHT_PANEL_WIDTH);
        let content_top = m + b + s;
        let content_bottom = h - m;
        let splitter_h = c.px(theme::SPLITTER_HEIGHT);
        let status_h = c.px(theme::STATUS_HEIGHT);
        let left_w = w - m * 2.0 - panel_w - s;
        let tabs_h = self.tabs_height(c, left_w);
        let upper_min = self
            .panel_height(c)
            .max(tabs_h + c.px(theme::ROW_HEIGHT) * 4.0);
        let span = content_bottom - content_top;
        let lower_min = status_h + c.px(theme::LOG_ROW_HEIGHT) * 4.0 + c.px(16.0);
        let lower = (span * self.settings.log_split)
            .round()
            .clamp(lower_min, (span - upper_min - splitter_h).max(lower_min));
        let upper_bottom = content_bottom - lower - splitter_h;
        self.layout.content_top = content_top;
        self.layout.content_bottom = content_bottom;
        self.layout.upper_min = upper_min;

        self.draw_tabs(c, Area::new(m, content_top, left_w, tabs_h));
        let tree = Area::new(
            m,
            content_top + tabs_h,
            left_w,
            upper_bottom - content_top - tabs_h,
        );
        self.draw_tree(c, tree);
        self.draw_panel(
            c,
            Area::new(
                w - m - panel_w,
                content_top,
                panel_w,
                upper_bottom - content_top,
            ),
        );

        let splitter = Area::new(m, upper_bottom, w - m * 2.0, splitter_h);
        let hover = self.hover_amount(Control::Splitter).max(
            if matches!(self.input.drag, Some(super::Drag::Splitter { .. })) {
                1.0
            } else {
                0.0
            },
        );
        let grip_w = c.px(36.0);
        let color = theme::mix(theme::ink(0.16), theme::accent(), hover);
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            (splitter.x + splitter.w / 2.0 - grip_w / 2.0).round(),
            (splitter.middle_y() - widgets::px(c.scale, 1.5)).round(),
            grip_w,
            widgets::px(c.scale, 3.0),
            widgets::px(c.scale, 1.5),
            color,
        );
        self.regions.main.push((splitter, Control::Splitter));

        self.layout.status = Area::new(m, splitter.bottom(), w - m * 2.0, status_h);
        self.layout.log = Area::new(
            m,
            self.layout.status.bottom(),
            w - m * 2.0,
            content_bottom - self.layout.status.bottom(),
        );
        self.layout.log_region = Area::new(0.0, splitter.bottom(), w, h - splitter.bottom());
    }

    fn tabs_height(&self, c: &Canvas, width: f32) -> f32 {
        let count = self.settings.shown_games(self.tab).count() as f32;
        let mut h = c.px(theme::TAB_HEIGHT);
        if count * c.px(widgets::TAB_WIDTH) > width + 0.5 {
            h += c.px(theme::SCROLLBAR_WIDTH) + c.px(TAB_SCROLL_GAP);
        }
        h
    }

    fn draw_tabs(&mut self, c: &mut Canvas, strip: Area) {
        let tabs: Vec<Game> = self.settings.shown_games(self.tab).collect();
        let width = c.px(widgets::TAB_WIDTH);
        let size = c
            .px(widgets::TAB_ICON)
            .min(width - c.px(4.0))
            .round()
            .max(1.0) as u32;
        let content = width * tabs.len() as f32;
        let row = Area::new(strip.x, strip.y, strip.w, c.px(theme::TAB_HEIGHT));
        let first_layout = self.layout.tabs.w <= 0.0;
        self.layout.tabs = strip;
        self.layout.tabs_content = content;
        let most = (content - strip.w).max(0.0);
        if self.motion.tab_scroll.target() > most {
            self.motion.tab_scroll = Tween::settled(most);
        }
        if let Some(game) = self.motion.reveal_tab.take() {
            if let Some(index) = tabs.iter().position(|shown| *shown == game) {
                let left = index as f32 * width;
                let right = left + width;
                let margin = (width / 2.0).min(((strip.w - width) / 2.0).max(0.0));
                let current = self.motion.tab_scroll.target();
                let goal = if left - margin < current {
                    left - margin
                } else if right + margin > current + strip.w {
                    right + margin - strip.w
                } else {
                    current
                };
                self.set_tab_scroll(goal, !first_layout);
            }
        }
        let offset = self.motion.tab_scroll.value().round();
        let overflow = most > 0.0;
        let sides = if overflow {
            let pad = size as f32;
            let (top, tall) = (row.y - pad, row.h + pad * 2.0);
            let right = strip.right();
            [
                c.snapshot(Area::new(0.0, top, strip.x, tall)),
                c.snapshot(Area::new(right, top, c.pixmap.width() as f32 - right, tall)),
            ]
        } else {
            [None, None]
        };
        let mut x = strip.x - offset;
        for game in tabs {
            let control = Control::Tab(game);
            let tab = Area::new(x, row.y, width, row.h);
            x += width;
            let visible = tab.intersect(&row);
            if visible.w <= 0.0 {
                self.regions.main.push((visible, control));
                continue;
            }
            let icon = self.tab_icon(game, size);
            let glow = self.tab_glow(game, size);
            let selected = self.eased(control, if game == self.tab { 1.0 } else { 0.0 });
            let dimmed = self.folder_set(game).is_err();
            let look = TabLook {
                label: game.label(),
                icon: icon.as_deref(),
                glow: glow.as_deref(),
                selected,
                hover: self.hover_amount(control),
                dimmed,
                focused: self.ring(control),
            };
            c.text.set_clip(Some(row.clip()));
            widgets::tab(c, tab, look);
            c.text.set_clip(None);
            self.regions.main.push((visible, control));
        }
        for side in sides.iter().flatten() {
            c.restore(side);
        }
        if !overflow {
            return;
        }
        let bar = c.px(theme::SCROLLBAR_WIDTH);
        let track = Area::new(strip.x, row.bottom() + c.px(1.0), strip.w, bar);
        let hover = self.hover_amount(Control::TabScroll).max(
            if matches!(self.input.drag, Some(super::Drag::TabScroll { .. })) {
                1.0
            } else {
                0.0
            },
        );
        if let Some(handle) = widgets::scrollbar(c, track, content, strip.w, offset, hover, true) {
            self.regions.main.push((handle, Control::TabScroll));
        }
    }

    pub(super) fn tab_icon(&mut self, game: Game, size: u32) -> Option<std::rc::Rc<Pixmap>> {
        let light = theme::plain();
        let inverted = super::game_icon::is_white(game) && light;
        if let Some((.., icon)) = self
            .tab_icons
            .iter()
            .find(|(g, s, i, _)| *g == game && *s == size && *i == light)
        {
            return Some(icon.clone());
        }
        let image = canvas::pixmap_from_png(super::game_icon::png(game))?;
        let mut icon = canvas::resized(&image, size)?;
        if inverted {
            for pixel in icon.data_mut().chunks_exact_mut(4) {
                let alpha = pixel[3];
                pixel[0] = alpha - pixel[0].min(alpha);
                pixel[1] = alpha - pixel[1].min(alpha);
                pixel[2] = alpha - pixel[2].min(alpha);
            }
        } else if theme::plain() && light_icon(&icon) {
            for pixel in icon.data_mut().chunks_exact_mut(4) {
                for channel in &mut pixel[..3] {
                    *channel = (*channel as u32 * 3 / 5) as u8;
                }
            }
        }

        self.tab_icons
            .retain(|(g, _, i, _)| *g != game || *i == light);
        if self.tab_icons.iter().filter(|(g, ..)| *g == game).count() >= 4 {
            if let Some(oldest) = self.tab_icons.iter().position(|(g, ..)| *g == game) {
                self.tab_icons.remove(oldest);
            }
        }

        let icon = std::rc::Rc::new(icon);
        self.tab_icons.push((game, size, light, icon.clone()));
        Some(icon)
    }

    fn tab_glow(&mut self, game: Game, size: u32) -> Option<std::rc::Rc<Pixmap>> {
        let light = theme::plain();
        if let Some((.., glow)) = self
            .tab_glows
            .iter()
            .find(|(g, s, i, _)| *g == game && *s == size && *i == light)
        {
            return Some(glow.clone());
        }
        let icon = self.tab_icon(game, size)?;
        let glow = std::rc::Rc::new(blurred(&icon, (size / 7).max(2))?);
        self.tab_glows
            .retain(|(g, s, i, _)| *g != game || (*s == size && *i == light));
        self.tab_glows.push((game, size, light, glow.clone()));
        Some(glow)
    }

    fn draw_tree(&mut self, c: &mut Canvas, area: Area) {
        self.layout.tree = area;
        let radius = c.px(theme::RADIUS);
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            area.x,
            area.y,
            area.w,
            area.h,
            radius,
            theme::surface(Level::Tree),
        );
        let focused = self.ring(Control::TreeArea);
        let border = if focused {
            theme::accent()
        } else {
            theme::surface(Level::Border)
        };
        canvas::stroke_rounded_rect(
            &mut c.pixmap,
            area.x,
            area.y,
            area.w,
            area.h,
            radius,
            widgets::px(c.scale, 1.0).max(1.0),
            border,
        );
        self.regions.main.push((area, Control::TreeArea));

        let fade = self.tab_amount();
        if self.folder_set(self.tab).is_err() {
            let line = format!("{} folder not set", self.tab.label());
            let middle = area.y + area.h * 0.42;
            c.label(
                &line,
                Area::new(area.x, middle - c.px(26.0), area.w, c.px(20.0)),
                theme::TEXT_SIZE,
                Weight::Regular,
                theme::ink_secondary(),
                Align::Center,
            );
            let bw = widgets::button_width(c, "Set folder").max(c.px(100.0));
            let button = Area::new(
                (area.x + area.w / 2.0 - bw / 2.0).round(),
                middle + c.px(4.0),
                bw,
                c.px(theme::BUTTON_HEIGHT),
            );
            widgets::button(c, button, "Set folder", self.look(Control::SetFolder));
            self.regions.main.push((button, Control::SetFolder));
            return;
        }
        let rows_len = self.rows().len();
        if rows_len == 0 {
            if self.tree_loaded(self.tab) {
                c.label(
                    "No zones",
                    Area::new(area.x, area.y, area.w, area.h * 0.8),
                    theme::TEXT_SIZE,
                    Weight::Regular,
                    theme::ink_secondary(),
                    Align::Center,
                );
            }
            return;
        }

        let row_h = c.px(theme::ROW_HEIGHT);
        let inner = Area::new(
            area.x + c.px(4.0),
            area.y + c.px(4.0),
            area.w - c.px(8.0),
            area.h - c.px(8.0),
        );
        let offset = self.tree_offset();
        let first = (offset / row_h).floor().max(0.0) as usize;
        let count = (inner.h / row_h).ceil() as usize + 2;
        self.layout.tree_content = rows_len as f32 * row_h;
        c.text.set_clip(Some(inner.clip()));
        let hovered = match self.input.hover {
            Some(Control::TreeRow(i) | Control::TreeToggle(i)) => Some(i),
            _ => None,
        };
        for index in first..(first + count).min(rows_len) {
            let row = self.rows()[index].clone();
            let y = inner.y + index as f32 * row_h - offset;
            let bar = Area::new(inner.x, y, inner.w - c.px(theme::SCROLLBAR_WIDTH), row_h)
                .intersect(&inner);
            if bar.h <= 0.0 {
                continue;
            }
            let selected = self.tree.selected == Some(index) || self.is_marked(&row);
            if selected {
                canvas::fill_rounded_gradient(
                    &mut c.pixmap,
                    bar.x,
                    bar.y,
                    bar.w,
                    bar.h,
                    widgets::px(c.scale, 4.0),
                    theme::accent(),
                    theme::accent_deep(),
                );
            } else if hovered == Some(index) {
                let amount = self
                    .hover_amount(Control::TreeRow(index))
                    .max(self.hover_amount(Control::TreeToggle(index)));
                canvas::fill_rounded_rect(
                    &mut c.pixmap,
                    bar.x,
                    bar.y,
                    bar.w,
                    bar.h,
                    widgets::px(c.scale, 4.0),
                    theme::with_alpha(theme::surface(Level::RowHover), amount),
                );
            }
            let indent = c.px(24.0) + c.px(16.0) * row.depth as f32;
            let weight = if row.kind == NodeKind::Root {
                Weight::Bold
            } else {
                Weight::Regular
            };
            let color = if selected {
                theme::paper()
            } else if matches!(row.kind, NodeKind::Note | NodeKind::File) {
                theme::ink_secondary()
            } else {
                theme::ink(1.0)
            };
            let color = theme::with_alpha(color, 0.4 + 0.6 * fade);
            let text = Area::new(bar.x + indent, y, bar.w - indent - c.px(6.0), row_h);
            c.label(
                &row.label,
                text,
                theme::TEXT_SIZE,
                weight,
                color,
                Align::Left,
            );
            if !matches!(row.kind, NodeKind::Note) {
                self.regions.main.push((bar, Control::TreeRow(index)));
            }
            if self.tree.is_parent.get(index).copied().unwrap_or(false) {
                let open = !self.is_collapsed(index);
                let size = c.px(8.0);
                let cx = bar.x + indent - c.px(12.0);
                let cy = y + row_h / 2.0;
                let hot = self.hover_amount(Control::TreeToggle(index));
                let base = if selected {
                    theme::paper()
                } else {
                    theme::ink_secondary()
                };
                let arrow = theme::with_alpha(
                    theme::mix(
                        base,
                        if selected {
                            theme::paper()
                        } else {
                            theme::ink(1.0)
                        },
                        hot,
                    ),
                    0.4 + 0.6 * fade,
                );
                let half = size / 2.0;
                let points = if open {
                    [
                        (cx - half, cy - half / 2.0),
                        (cx, cy + half / 2.0),
                        (cx + half, cy - half / 2.0),
                    ]
                } else {
                    [
                        (cx - half / 2.0, cy - half),
                        (cx + half / 2.0, cy),
                        (cx - half / 2.0, cy + half),
                    ]
                };
                canvas::stroke_polyline(&mut c.pixmap, &points, widgets::px(c.scale, 1.5), arrow);
                let hit = Area::new(cx - c.px(10.0), y, c.px(20.0), row_h).intersect(&inner);
                self.regions.main.push((hit, Control::TreeToggle(index)));
            }
        }
        c.text.set_clip(None);
        let track = Area::new(
            area.right() - c.px(theme::SCROLLBAR_WIDTH) - c.px(2.0),
            area.y + c.px(4.0),
            c.px(theme::SCROLLBAR_WIDTH),
            area.h - c.px(8.0),
        );
        let hover = self.hover_amount(Control::TreeScroll).max(
            if matches!(self.input.drag, Some(super::Drag::TreeScroll { .. })) {
                1.0
            } else {
                0.0
            },
        );
        if let Some(handle) = widgets::scrollbar(
            c,
            track,
            self.layout.tree_content,
            inner.h,
            offset,
            hover,
            false,
        ) {
            self.regions.main.push((handle, Control::TreeScroll));
        }
    }

    fn draw_panel(&mut self, c: &mut Canvas, area: Area) {
        let b = c.px(theme::BUTTON_HEIGHT);
        let s = c.px(theme::SPACING);
        let check = c.px(22.0);
        let gap = c.px(18.0);
        let mut y = area.y;
        let full = |y: f32, h: f32| Area::new(area.x, y, area.w, h);

        let export = full(y, b);
        widgets::button(c, export, "Export", self.look(Control::Export));
        self.regions.main.push((export, Control::Export));
        y += b + s;

        let combo = full(y, b);
        let open = self
            .overlay
            .menu
            .as_ref()
            .is_some_and(|menu| menu.kind == MenuKind::Target && !self.overlay.menu_closing);
        widgets::combo(
            c,
            combo,
            &super::target_label(self.tab, self.target, self.settings.auto_convert),
            self.look(Control::Target),
            open,
        );
        self.regions.main.push((combo, Control::Target));
        y += b + s;

        let generate = self.settings.generate_csv;
        self.check(
            c,
            full(y, check),
            "Generate CSV",
            Control::GenerateCsv,
            generate,
        );
        y += check;
        let auto_convert = self.settings.auto_convert && self.target != self.tab;
        self.check(
            c,
            full(y, check),
            "Auto Convert",
            Control::AutoConvert,
            auto_convert,
        );
        y += check;

        if self.tab.info().builds_zones {
            y += gap;
            let build = full(y, b);
            widgets::button(c, build, "1. Build Zone", self.look(Control::BuildZone));
            self.regions.main.push((build, Control::BuildZone));
            y += b;
        }
        if self.tab.uses_usermaps() && !self.tab.builds_only_into_usermaps() {
            y += s;
            let usermaps = self.settings.move_to_usermaps;
            self.check(
                c,
                full(y, check),
                "Move to Usermaps",
                Control::MoveToUsermaps,
                usermaps,
            );
            y += check;
            if self.tab == Game::S2 {
                let preview = self.settings.usermap_preview;
                self.check(
                    c,
                    full(y, check),
                    "Load zone & preview",
                    Control::UsermapPreview,
                    preview,
                );
                y += check;
            }
        }
        if actions::client::for_game(self.tab).is_none() {
            return;
        }
        y += s;
        let rebuild = self.settings.rebuild_after_reflections;
        self.check(
            c,
            full(y, check),
            "Rebuild after reflections",
            Control::RebuildAfterReflections,
            rebuild,
        );
        y += check + s;
        let reflections = if rebuild {
            "2. Compile Reflections & Build"
        } else {
            "2. Compile Reflections"
        };
        for (label, control) in [
            (reflections, Control::Reflections),
            ("3. Run Selected Map", Control::RunMap),
        ] {
            let button = full(y, b);
            widgets::button(c, button, label, self.look(control));
            self.regions.main.push((button, control));
            y += b + s;
        }
        let field = full(y, c.px(theme::FIELD_HEIGHT));
        let enabled = self.enabled(Control::RunArguments);
        widgets::field(
            c,
            field,
            FieldLook {
                edit: &self.run_arguments,
                focused: self.focused(Control::RunArguments),
                hover: self.hover_amount(Control::RunArguments),
                enabled,
                invalid: false,
                placeholder: "",
                caret_on: self.caret_on(),
            },
        );
        self.regions.main.push((field, Control::RunArguments));
        y += field.h + s;
        let half = (area.w - s) / 2.0;
        let (cheats, developer) = (self.settings.cheats, self.settings.developer);
        self.check(
            c,
            Area::new(area.x, y, half, check),
            "Cheats",
            Control::Cheats,
            cheats,
        );
        self.check(
            c,
            Area::new(area.x + half + s, y, half, check),
            "Developer",
            Control::Developer,
            developer,
        );
    }

    fn check(&mut self, c: &mut Canvas, area: Area, label: &str, control: Control, on: bool) {
        let width = widgets::checkbox_width(c, label).min(area.w);
        let hit = Area::new(area.x, area.y, width, area.h);
        widgets::checkbox(
            c,
            hit,
            label,
            self.toggle_amount(control, on),
            self.look(control),
        );
        self.regions.main.push((hit, control));
    }

    pub(super) fn draw_overlays(&mut self, c: &mut Canvas) {
        let bounds = Area::new(
            0.0,
            0.0,
            self.window.width as f32,
            self.window.height as f32,
        );

        if self.overlay.menu.is_some() && self.overlay.card.is_none() {
            self.draw_menu(c);
        }

        if self.overlay.card.is_some() {
            let snapshot = if self.card_opacity() < 0.999 {
                c.snapshot(bounds)
            } else {
                None
            };
            if matches!(self.overlay.card, Some(Card::Tour { .. })) {
                self.draw_tour(c);
            } else {
                self.draw_card(c, bounds);
            }
            if let Some(snapshot) = snapshot {
                c.fade_over(&snapshot, self.card_opacity());
            }
        }
        if self.overlay.menu.is_some() && self.overlay.card.is_some() {
            self.draw_menu(c);
        }
        if let Some((anchor, text)) = self.tooltip() {
            widgets::tooltip(c, anchor, &text, bounds);
        }
    }

    fn draw_card(&mut self, c: &mut Canvas, bounds: Area) {
        canvas::darken(&mut c.pixmap, theme::scrim());
        self.regions.overlay.push((bounds, Control::Scrim));
        let mut area = self.card_area(c);
        area.y += ((1.0 - self.card_opacity()) * c.px(10.0)).round();
        self.regions.overlay.push((area, Control::CardArea));
        match self.overlay.card {
            Some(Card::Settings(_)) => self.draw_settings_card(c, area),
            Some(Card::Setup) => self.draw_setup_card(c, area),
            Some(Card::Install) => self.draw_install_card(c, area),
            Some(Card::Assets(_)) => self.draw_asset_card(c, area),
            Some(Card::Editor(_)) => self.draw_editor_card(c, area),
            _ => self.draw_small_card(c, area),
        }
    }

    fn draw_menu(&mut self, c: &mut Canvas) {
        let Some(menu) = self.overlay.menu.as_ref() else {
            return;
        };
        let mut area = menu.area;
        area.y -= ((1.0 - self.menu_opacity()) * c.px(6.0)).round();
        let items = menu.items.clone();
        let highlight = menu.highlight;
        let kind = menu.kind;
        let margin = c.px(14.0);
        let snapshot = c.snapshot(Area::new(
            area.x - margin,
            area.y - margin,
            area.w + margin * 2.0,
            area.h + margin * 2.0,
        ));
        let hovers: Vec<f32> = (0..items.len())
            .map(|index| {
                if highlight == Some(index) {
                    1.0
                } else {
                    self.hover_amount(Control::MenuItem(index))
                }
            })
            .collect();
        let selected = (kind == MenuKind::Target)
            .then(|| {
                self.tab
                    .export_targets()
                    .position(|target| target == self.target)
            })
            .flatten();
        let rows = widgets::menu(c, area, &items, &hovers, selected);
        self.regions.overlay.push((area, Control::MenuArea));
        for (i, row) in rows.into_iter().enumerate() {
            self.regions.overlay.push((row, Control::MenuItem(i)));
        }
        if let Some(snapshot) = snapshot {
            c.fade_over(&snapshot, self.menu_opacity());
        }
    }

    fn card_area(&mut self, c: &Canvas) -> Area {
        if matches!(self.overlay.card, Some(Card::Settings(_))) {
            return self.settings_card_area(c);
        }
        if matches!(self.overlay.card, Some(Card::Setup)) {
            return self.setup_card_area(c);
        }
        if matches!(self.overlay.card, Some(Card::Install)) {
            return self.install_card_area(c);
        }
        if matches!(self.overlay.card, Some(Card::Assets(_))) {
            return self.asset_card_area(c);
        }
        if matches!(self.overlay.card, Some(Card::Editor(_))) {
            return self.editor_card_area(c);
        }
        let lines = match &self.overlay.card {
            Some(Card::Message { text, .. }) => text.lines().count().max(1),
            Some(Card::Prompt { .. }) => 2,
            Some(Card::Delete { .. }) => 1,
            Some(Card::Cache { items, .. }) => items.len().clamp(1, 8) + 2,
            Some(Card::Transient(plan)) => plan.weapons.len().clamp(1, 9) + 2,
            _ => 1,
        };
        let w = c
            .px(400.0)
            .min(self.window.width as f32 - c.px(theme::CARD_WINDOW_MARGIN));
        let h = c.px(theme::CARD_HEADER)
            + c.px(22.0) * lines as f32
            + c.px(24.0)
            + c.px(theme::BUTTON_HEIGHT)
            + c.px(theme::CARD_PADDING)
            + if matches!(self.overlay.card, Some(Card::Prompt { .. })) {
                c.px(12.0)
            } else {
                0.0
            };
        Area::new(
            ((self.window.width as f32 - w) / 2.0).round(),
            ((self.window.height as f32 - h) / 2.0 - c.px(20.0)).round(),
            w,
            h,
        )
    }

    fn draw_small_card(&mut self, c: &mut Canvas, area: Area) {
        let line_h = c.px(22.0);
        let (title, buttons): (String, Vec<(&str, bool)>) = match &self.overlay.card {
            Some(Card::Message { title, .. }) => (title.clone(), vec![("OK", true)]),
            Some(Card::Prompt { title, edit, .. }) => (
                title.clone(),
                vec![("OK", !edit.text.trim().is_empty()), ("Cancel", true)],
            ),
            Some(Card::Delete { .. }) => ("Delete".into(), vec![("Yes", true), ("No", true)]),
            Some(Card::Cache { items, .. }) => (
                "Clear Build Cache".into(),
                vec![("Clear", !items.is_empty()), ("Cancel", true)],
            ),
            Some(Card::Transient(plan)) => (
                "Build Transient Zones".into(),
                vec![("Build", plan.is_ready()), ("Cancel", true)],
            ),
            _ => return,
        };
        let content = widgets::card(c, area, &title);
        let mut y = content.y;
        let secondary = theme::ink_secondary();
        match &self.overlay.card {
            Some(Card::Message { text, .. }) => {
                for line in text.lines() {
                    c.label(
                        line,
                        Area::new(content.x, y, content.w, line_h),
                        theme::TEXT_SIZE,
                        Weight::Regular,
                        theme::ink(1.0),
                        Align::Left,
                    );
                    y += line_h;
                }
            }
            Some(Card::Prompt {
                label,
                edit,
                purpose,
                ..
            }) => {
                c.label(
                    label,
                    Area::new(content.x, y, content.w, line_h),
                    theme::TEXT_SIZE,
                    Weight::Regular,
                    secondary,
                    Align::Left,
                );
                y += line_h + c.px(4.0);
                let field = Area::new(content.x, y, content.w, c.px(theme::FIELD_HEIGHT));
                let edit = edit.clone();
                widgets::field(
                    c,
                    field,
                    FieldLook {
                        edit: &edit,
                        focused: self.focused(Control::PromptField),
                        hover: self.hover_amount(Control::PromptField),
                        enabled: true,
                        invalid: false,
                        placeholder: match purpose {
                            Purpose::PortWeapon => "iw7_emc_mp",
                            Purpose::Transient => "mod",
                            _ => "mp_crash",
                        },
                        caret_on: self.caret_on(),
                    },
                );
                self.regions.overlay.push((field, Control::PromptField));
            }
            Some(Card::Delete { name, .. }) => {
                let text = format!("Are you sure you want to delete '{name}'?");
                c.label(
                    &text,
                    Area::new(content.x, y, content.w, line_h),
                    theme::TEXT_SIZE,
                    Weight::Regular,
                    theme::ink(1.0),
                    Align::Left,
                );
            }
            Some(Card::Transient(plan)) => {
                let lead = if plan.weapons.is_empty() {
                    format!("{} has no weapon rows", crate::zone::csv(&plan.zone))
                } else {
                    "These models load only when a player has the weapon:".into()
                };
                c.label(
                    &lead,
                    Area::new(content.x, y, content.w, line_h),
                    theme::TEXT_SIZE,
                    Weight::Regular,
                    secondary,
                    Align::Left,
                );
                y += line_h + c.px(4.0);
                let status_w = c.px(160.0);
                let shown = if plan.weapons.len() > 9 { 8 } else { 9 };
                for weapon in plan.weapons.iter().take(shown) {
                    let name = Area::new(content.x, y, content.w - status_w, line_h);
                    let size = c.text_size(theme::TEXT_SIZE);
                    let fitted = c
                        .text
                        .fit(&weapon.name, size, Weight::Regular, name.w)
                        .into_owned();
                    c.label(
                        &fitted,
                        name,
                        theme::TEXT_SIZE,
                        Weight::Regular,
                        theme::ink(1.0),
                        Align::Left,
                    );
                    c.label(
                        weapon.summary(),
                        Area::new(name.right(), y, status_w, line_h),
                        theme::TEXT_SIZE,
                        Weight::Regular,
                        if plan.is_missing(weapon) {
                            theme::error()
                        } else {
                            secondary
                        },
                        Align::Right,
                    );
                    y += line_h;
                }
                if plan.weapons.len() > shown {
                    c.label(
                        &format!("{} more", plan.weapons.len() - shown),
                        Area::new(content.x, y, content.w, line_h),
                        theme::TEXT_SIZE,
                        Weight::Regular,
                        secondary,
                        Align::Left,
                    );
                }
            }
            Some(Card::Cache { items, .. }) => {
                if items.is_empty() {
                    c.label(
                        "Nothing to clear",
                        Area::new(content.x, y, content.w, line_h),
                        theme::TEXT_SIZE,
                        Weight::Regular,
                        secondary,
                        Align::Left,
                    );
                }
                let size_w = c.px(80.0);
                for CacheItem { path, bytes: size } in items.iter().take(8) {
                    let text = path.to_string_lossy();
                    let name = Area::new(content.x, y, content.w - size_w, line_h);
                    let fitted = c
                        .text
                        .fit(
                            &text,
                            c.text_size(theme::SMALL_TEXT_SIZE),
                            Weight::Regular,
                            name.w,
                        )
                        .into_owned();
                    c.label(
                        &fitted,
                        name,
                        theme::SMALL_TEXT_SIZE,
                        Weight::Regular,
                        theme::ink(1.0),
                        Align::Left,
                    );
                    c.label(
                        &crate::disk::size_text(*size),
                        Area::new(name.right(), y, size_w, line_h),
                        theme::SMALL_TEXT_SIZE,
                        Weight::Regular,
                        secondary,
                        Align::Right,
                    );
                    y += line_h;
                }
                if items.len() > 8 {
                    let more = format!("{} more", items.len() - 8);
                    c.label(
                        &more,
                        Area::new(content.x, y, content.w, line_h),
                        theme::SMALL_TEXT_SIZE,
                        Weight::Regular,
                        secondary,
                        Align::Left,
                    );
                    y += line_h;
                }
                if !items.is_empty() {
                    let total: u64 = items.iter().map(|item| item.bytes).sum();
                    let text = format!("{} in all", crate::disk::size_text(total));
                    c.label(
                        &text,
                        Area::new(content.x, y + c.px(4.0), content.w, line_h),
                        theme::TEXT_SIZE,
                        Weight::Bold,
                        theme::ink(1.0),
                        Align::Right,
                    );
                }
            }
            _ => {}
        }
        let button_h = c.px(theme::BUTTON_HEIGHT);
        let bottom = area.bottom() - c.px(theme::CARD_PADDING) - button_h;
        let mut right = content.right();
        for ((label, enabled), role) in buttons.iter().zip(CardButton::ALL).rev() {
            let width = widgets::button_width(c, label).max(c.px(theme::CARD_BUTTON_WIDTH));
            let button = Area::new(right - width, bottom, width, button_h);
            let control = Control::CardButton(role);
            widgets::button(
                c,
                button,
                label,
                Look {
                    enabled: *enabled,
                    focused: self.ring(control),
                    ..Look::new(self.hover_amount(control), *enabled)
                },
            );
            right = button.x - c.px(theme::SPACING);
            self.regions.overlay.push((button, control));
        }
        let start = self.regions.overlay.len() - buttons.len();
        self.regions.overlay[start..].reverse();
    }
}

fn blurred(icon: &Pixmap, radius: u32) -> Option<Pixmap> {
    let pad = radius * 2;
    let (w, h) = (icon.width() + pad * 2, icon.height() + pad * 2);
    let mut glow = Pixmap::new(w, h)?;
    let (w, h, r) = (w as usize, h as usize, radius as usize);
    let mut a: Vec<u32> = vec![0; w * h * 4];
    for (row, line) in icon
        .data()
        .chunks_exact(icon.width() as usize * 4)
        .enumerate()
    {
        let start = ((row + pad as usize) * w + pad as usize) * 4;
        for (i, value) in line.iter().enumerate() {
            a[start + i] = *value as u32;
        }
    }
    let mut b = vec![0u32; a.len()];
    let span = (r * 2 + 1) as u32;
    for _ in 0..2 {
        for y in 0..h {
            for ch in 0..4 {
                let mut sum = 0u32;
                for x in 0..=r.min(w - 1) {
                    sum += a[(y * w + x) * 4 + ch];
                }
                for x in 0..w {
                    b[(y * w + x) * 4 + ch] = sum / span;
                    if x + r + 1 < w {
                        sum += a[(y * w + x + r + 1) * 4 + ch];
                    }
                    if x >= r {
                        sum -= a[(y * w + x - r) * 4 + ch];
                    }
                }
            }
        }
        for x in 0..w {
            for ch in 0..4 {
                let mut sum = 0u32;
                for y in 0..=r.min(h - 1) {
                    sum += b[(y * w + x) * 4 + ch];
                }
                for y in 0..h {
                    a[(y * w + x) * 4 + ch] = sum / span;
                    if y + r + 1 < h {
                        sum += b[((y + r + 1) * w + x) * 4 + ch];
                    }
                    if y >= r {
                        sum -= b[((y - r) * w + x) * 4 + ch];
                    }
                }
            }
        }
    }
    for (out, value) in glow.data_mut().iter_mut().zip(&a) {
        *out = (*value).min(255) as u8;
    }
    Some(glow)
}

fn light_icon(icon: &Pixmap) -> bool {
    let (mut sum, mut count) = (0u64, 0u64);
    for pixel in icon.data().chunks_exact(4).filter(|pixel| pixel[3] > 128) {
        let alpha = pixel[3] as u64;
        sum += (pixel[0] as u64 * 2 + pixel[1] as u64 * 5 + pixel[2] as u64) * 255 / (alpha * 8);
        count += 1;
    }
    count > 0 && sum / count > 120
}
