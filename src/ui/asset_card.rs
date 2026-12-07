use super::menus::MenuAction;
use super::numbers::{compact_count, full_count};
use super::{AppEvent, Application, Card, CardButton, Control, MenuKind, Pick};
use crate::assets::{self, Found, Index};
use crate::game::Game;
use crate::tree::NodeKind;
use crate::ui::canvas::{self, Align, Weight};
use crate::ui::text_edit::TextEdit;
use crate::ui::theme::{self, Level};
use crate::ui::widgets::{self, Area, Canvas, FieldLook, Glyph, Look, MenuItem, Tween};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Instant;

const MEGABYTE: u64 = 1024 * 1024;
const DOT_STEP_MILLISECONDS: u128 = 500;
const DOT_CYCLE: [usize; 4] = [1, 2, 3, 2];

struct Looks {
    references: Look,
    pick: Look,
    open: Look,
    show: Look,
    close: Look,
    download: Look,
}

pub struct AssetCard {
    pub game: Game,
    pub edit: TextEdit,
    pub listing: Option<PathBuf>,
    pub found: Found,
    pub kind: Option<String>,
    pub more: Vec<usize>,
    pub selected: Option<usize>,
    pub scroll: Tween,
    pub list: Area,
    pub fault: Option<String>,
}

impl AssetCard {
    pub fn new(game: Game, listing: Option<PathBuf>) -> AssetCard {
        AssetCard {
            game,
            edit: TextEdit::default(),
            listing,
            found: Found::default(),
            kind: None,
            more: Vec::new(),
            selected: None,
            scroll: Tween::settled(0.0),
            list: Area::default(),
            fault: None,
        }
    }

    fn capped(&self) -> bool {
        self.found.total > self.found.hits.len()
    }

    fn content(&self, row: f32) -> f32 {
        (self.found.hits.len() + usize::from(self.capped())) as f32 * row
    }

    pub fn scroll_to(&mut self, goal: f32, row: f32, ease: bool) {
        let goal = goal
            .clamp(0.0, (self.content(row) - self.list.h).max(0.0))
            .round();
        if ease {
            self.scroll.toward(goal, theme::SCROLL_EASE);
        } else {
            self.scroll = Tween::settled(goal);
        }
    }

    pub fn reveal(&mut self, index: usize, row: f32) {
        let top = index as f32 * row;
        let current = self.scroll.target();
        let goal = if top < current {
            top
        } else if top + row > current + self.list.h {
            top + row - self.list.h
        } else {
            current
        };
        self.scroll_to(goal, row, true);
    }
}

impl Application {
    fn asset_card(&self) -> Option<&AssetCard> {
        match &self.overlay.card {
            Some(Card::Assets(card)) => Some(card),
            _ => None,
        }
    }

    fn asset_card_mut(&mut self) -> Option<&mut AssetCard> {
        match &mut self.overlay.card {
            Some(Card::Assets(card)) => Some(card),
            _ => None,
        }
    }

    pub(super) fn open_assets(&mut self) {
        let listing = assets::find_listing(&self.settings, &self.folder, self.tab);
        self.open_card(Card::Assets(Box::new(AssetCard::new(self.tab, listing))));
        self.input.focus = Some(Control::AssetField);
        self.search_assets();
    }

    fn listing_index(&self, listing: &PathBuf) -> Option<Arc<Index>> {
        self.asset_search
            .index
            .as_ref()
            .filter(|(path, _)| path == listing)
            .map(|(_, index)| index.clone())
    }

    pub(super) fn search_assets(&mut self) {
        let references = self.settings.asset_references;
        let generation = self.asset_search.generation.fetch_add(1, Ordering::Relaxed) + 1;
        let Some(card) = self.asset_card() else {
            return;
        };
        let Some(listing) = card.listing.clone() else {
            return self.request_redraw();
        };
        let Some(index) = self.listing_index(&listing) else {
            return self.index_listing(listing);
        };
        let query = card.edit.text.clone();
        let kind = card.kind.clone();
        self.worker(move || AppEvent::Assets {
            generation,
            found: index.search(&query, references, kind.as_deref()),
        });
    }

    fn index_listing(&mut self, listing: PathBuf) {
        if self.asset_search.indexing.as_ref() != Some(&listing) {
            self.asset_search.indexing = Some(listing.clone());
            self.asset_search.reading_since = Some(Instant::now());
            let progress = Arc::new(assets::Progress::default());
            self.asset_search.progress = progress.clone();
            self.worker(move || {
                let index = assets::Index::build(&listing, &progress).map(Arc::new);
                AppEvent::Indexed(listing, index)
            });
        }
        self.request_redraw();
    }

    pub(super) fn indexed(&mut self, path: PathBuf, result: Result<Arc<Index>, String>) {
        if self.asset_search.indexing.as_ref() == Some(&path) {
            self.asset_search.indexing = None;
        }
        match result {
            Ok(index) => {
                self.asset_search.index = Some((path, index));
                self.search_assets();
            }
            Err(reason) => {
                if let Some(card) = self
                    .asset_card_mut()
                    .filter(|card| card.listing.as_ref() == Some(&path))
                {
                    card.fault = Some(reason);
                }
            }
        }
        self.request_redraw();
    }

    pub(super) fn assets_found(&mut self, generation: u64, found: Found) {
        if generation != self.asset_search.generation.load(Ordering::Relaxed) {
            return;
        }
        let Some(card) = self.asset_card_mut() else {
            return;
        };
        card.selected = (!found.hits.is_empty()).then_some(0);
        card.scroll = Tween::settled(0.0);
        card.found = found;
        self.request_redraw();
    }

    pub(super) fn pick_kind(&mut self, index: Option<usize>) {
        let Some(card) = self.asset_card_mut() else {
            return;
        };
        let kind = index
            .and_then(|index| card.found.kinds.get(index))
            .map(|(kind, _)| kind.clone());
        card.kind = if kind == card.kind { None } else { kind };
        self.search_assets();
    }

    pub(super) fn more_kinds(&mut self) {
        let Some(card) = self.asset_card() else {
            return;
        };
        let fits = ((self.window.height as f32 - self.px(16.0)) / self.px(widgets::MENU_ROW))
            .floor()
            .max(1.0) as usize;
        let items = card
            .more
            .iter()
            .take(fits)
            .filter_map(|&index| {
                let (kind, count) = card.found.kinds.get(index)?;
                let item = MenuItem::new(format!("{kind}   {}", compact_count(*count)));
                Some((MenuAction::AssetKind(index), item))
            })
            .collect();
        let Some(anchor) = self.area_of(Control::MoreKinds) else {
            return;
        };
        self.open_menu(MenuKind::Kinds, items, anchor, true);
    }

    pub(super) fn copy_asset(&self) -> bool {
        let Some(card) = self.asset_card() else {
            return false;
        };
        if card.edit.has_selection() {
            return false;
        }
        let Some(hit) = card.selected.and_then(|index| card.found.hits.get(index)) else {
            return false;
        };
        super::set_clipboard(&hit.name);
        true
    }

    pub(super) fn flip_references(&mut self) {
        self.settings.asset_references = !self.settings.asset_references;
        self.toggled(Control::References, self.settings.asset_references);
        self.save();
        self.search_assets();
    }

    pub(super) fn download_listing(&mut self) {
        let Some(game) = self.asset_card().map(|card| card.game) else {
            return;
        };
        if self.downloads.listing.is_some() {
            return;
        }
        self.downloads.listing = Some(game);
        if let Some(card) = self.asset_card_mut() {
            card.fault = None;
        }
        let base = self.folder.clone();
        self.worker(move || AppEvent::Listing(game, assets::download_listing(&base, game)));
    }

    pub(super) fn listing_done(&mut self, game: Game, result: Result<PathBuf, String>) {
        self.downloads.listing = None;
        let Some(card) = self.asset_card_mut().filter(|card| card.game == game) else {
            return self.request_redraw();
        };
        match result {
            Ok(folder) => {
                card.listing = Some(folder.clone());
                if self
                    .asset_search
                    .index
                    .as_ref()
                    .is_some_and(|(path, _)| *path == folder)
                {
                    self.asset_search.index = None;
                }
                self.search_assets();
            }
            Err(reason) => card.fault = Some(reason),
        }
        self.request_redraw();
    }

    pub(super) fn listing_picked(&mut self, game: Game, path: PathBuf) {
        self.settings
            .asset_listings
            .insert(game.name().into(), crate::platform::path_text(&path));
        self.save();
        let listing = assets::find_listing(&self.settings, &self.folder, game);
        if let Some(card) = self.asset_card_mut().filter(|card| card.game == game) {
            card.listing = listing;
            card.fault = None;
        }
        self.search_assets();
    }

    pub(super) fn pick_listing(&mut self) {
        if let Some(game) = self.asset_card().map(|card| card.game) {
            self.pick(Pick::AssetListing(game));
        }
    }

    pub(super) fn open_listing(&self) {
        if let Some(folder) = self.asset_card().and_then(|card| card.listing.as_ref()) {
            crate::platform::reveal(folder);
        }
    }

    pub(super) fn listing_allowed(&self, control: Control) -> Result<(), String> {
        let card = self.asset_card().ok_or_else(String::new)?;
        match control {
            Control::AssetDownload if self.downloads.listing.is_some() => Err("Downloading".into()),
            Control::AssetDownload if assets::listing_url(card.game).is_none() => Err(format!(
                "No {} asset listing to download",
                card.game.label()
            )),
            Control::AssetOpen if card.listing.is_none() => Err("No asset listing".into()),
            Control::CardButton(CardButton::Confirm) => self.asset_zone().map(|_| ()),
            _ => Ok(()),
        }
    }

    fn asset_zone(&self) -> Result<usize, String> {
        let card = self.asset_card().ok_or_else(String::new)?;
        let hit = card
            .selected
            .and_then(|index| card.found.hits.get(index))
            .ok_or_else(|| "Select an asset".to_string())?;
        let rows = self
            .tree
            .loaded
            .iter()
            .find(|(g, _)| *g == card.game)
            .map(|(_, rows)| rows.as_slice())
            .unwrap_or(&[]);
        rows.iter()
            .position(|row| {
                row.kind == NodeKind::Zone && row.zone().eq_ignore_ascii_case(&hit.zone)
            })
            .ok_or_else(|| format!("{} is not in the zone list", hit.zone))
    }

    pub(super) fn show_asset_zone(&mut self) {
        let Ok(index) = self.asset_zone() else { return };
        let Some(rows) = self
            .tree
            .loaded
            .iter()
            .find(|(g, _)| *g == self.tab)
            .map(|(_, rows)| rows.clone())
        else {
            return;
        };
        let target = rows[index].path.clone();
        let mut depth = rows[index].depth;
        for row in rows[..index].iter().rev() {
            if row.depth >= depth {
                continue;
            }
            depth = row.depth;
            if row.kind == NodeKind::Folder {
                if !self.tree.expanded.contains(&row.path) {
                    self.tree.expanded.push(row.path.clone());
                }
            } else {
                self.tree.collapsed.retain(|kept| *kept != row.path);
            }
            if depth == 0 {
                break;
            }
        }
        self.close_card();
        self.reshow();
        self.select_path(&target);
    }

    pub(super) fn step_asset(&mut self, by: isize) {
        let row = self.px(theme::ROW_HEIGHT);
        let Some(card) = self.asset_card_mut() else {
            return;
        };
        let n = card.found.hits.len();
        if n == 0 {
            return;
        }
        let next = match card.selected {
            None => 0,
            Some(i) => (i as isize + by).clamp(0, n as isize - 1) as usize,
        };
        card.selected = Some(next);
        card.reveal(next, row);
        self.request_redraw();
    }

    pub(super) fn page_rows(&self) -> isize {
        let rows = self
            .asset_card()
            .map_or(1.0, |card| card.list.h / self.px(theme::ROW_HEIGHT));
        (rows.floor() as isize - 1).max(1)
    }

    pub(super) fn select_asset(&mut self, index: usize) {
        if let Some(card) = self.asset_card_mut() {
            card.selected = Some(index);
        }
        self.input.focus = Some(Control::AssetField);
        self.request_redraw();
    }

    pub(super) fn scroll_assets(&mut self, pixels: f32) {
        let row = self.px(theme::ROW_HEIGHT);
        let point = self.input.pointer;
        let Some(card) = self.asset_card_mut() else {
            return;
        };
        if card.list.contains(point) {
            let goal = card.scroll.target() - pixels;
            card.scroll_to(goal, row, true);
            self.request_redraw();
        }
    }

    pub(super) fn drag_assets(&mut self, grab: f32) {
        let row = self.px(theme::ROW_HEIGHT);
        let minimum = self.px(24.0);
        let pointer = self.input.pointer.1;
        let Some(card) = self.asset_card_mut() else {
            return;
        };
        let track = card.list;
        let content = card.content(row);
        let handle = (track.h * track.h / content.max(1.0))
            .max(minimum)
            .min(track.h);
        let fraction = ((pointer - grab - track.y) / (track.h - handle).max(1.0)).clamp(0.0, 1.0);
        card.scroll_to(fraction * (content - track.h), row, false);
        self.request_redraw();
    }

    pub(super) fn asset_card_area(&self, c: &Canvas) -> Area {
        let w = c
            .px(640.0)
            .min(self.window.width as f32 - c.px(theme::CARD_WINDOW_MARGIN));
        let h = c
            .px(560.0)
            .min(self.window.height as f32 - c.px(theme::CARD_WINDOW_MARGIN));
        Area::new(
            ((self.window.width as f32 - w) / 2.0).round(),
            ((self.window.height as f32 - h) / 2.0).round(),
            w,
            h,
        )
    }

    fn asset_look(&self, control: Control) -> Look {
        Look {
            focused: self.ring(control),
            ..Look::new(self.hover_amount(control), self.enabled(control))
        }
    }

    fn listing_status(&self, card: &AssetCard) -> (String, bool) {
        if self.downloads.listing == Some(card.game) {
            let done = assets::listing_bytes(&self.folder, card.game);
            return (
                done.map_or("Downloading".to_string(), |bytes| {
                    format!("Downloading {} MB", bytes / MEGABYTE)
                }),
                false,
            );
        }
        if let Some(fault) = &card.fault {
            return (fault.clone(), true);
        }
        (format!("No {} asset listing", card.game.label()), false)
    }

    fn reading(&self, card: &AssetCard) -> bool {
        card.fault.is_none()
            && card
                .listing
                .as_ref()
                .is_some_and(|listing| self.listing_index(listing).is_none())
    }

    fn reading_dots(&self) -> usize {
        let elapsed = self
            .asset_search
            .reading_since
            .map_or(0, |since| since.elapsed().as_millis());
        DOT_CYCLE[(elapsed / DOT_STEP_MILLISECONDS) as usize % DOT_CYCLE.len()]
    }

    pub(super) fn draw_asset_card(&mut self, c: &mut Canvas, area: Area) {
        let looks = Looks {
            references: self.asset_look(Control::References),
            pick: self.asset_look(Control::AssetPick),
            open: self.asset_look(Control::AssetOpen),
            show: self.asset_look(Control::CardButton(CardButton::Confirm)),
            close: self.asset_look(Control::CardButton(CardButton::Cancel)),
            download: self.asset_look(Control::AssetDownload),
        };
        let Some(Card::Assets(mut card)) = self.overlay.card.take() else {
            return;
        };
        self.draw_assets(c, area, &mut card, &looks);
        self.overlay.card = Some(Card::Assets(card));
    }

    fn draw_assets(&mut self, c: &mut Canvas, area: Area, card: &mut AssetCard, looks: &Looks) {
        let content = widgets::card(c, area, "Find Asset");
        let gap = c.px(theme::SPACING);
        let field_h = c.px(theme::FIELD_HEIGHT);
        let row_h = c.px(theme::ROW_HEIGHT);
        let button_h = c.px(theme::BUTTON_HEIGHT);
        let secondary = theme::ink_secondary();
        let small = c.text_size(theme::SMALL_TEXT_SIZE);
        let mut y = content.y;

        let switch_w = c.measure("References", theme::TEXT_SIZE, Weight::Regular) + c.px(44.0);
        let switch = Area::new(content.right() - switch_w, y, switch_w, field_h);
        widgets::switch(
            c,
            switch,
            "References",
            self.toggle_amount(Control::References, self.settings.asset_references),
            looks.references,
        );
        self.regions.overlay.push((switch, Control::References));
        let field = Area::new(content.x, y, switch.x - c.px(16.0) - content.x, field_h);
        widgets::field(
            c,
            field,
            FieldLook {
                edit: &card.edit,
                focused: self.focused(Control::AssetField),
                hover: self.hover_amount(Control::AssetField),
                enabled: true,
                invalid: false,
                placeholder: "Asset name, or type,name",
                caret_on: self.caret_on(),
            },
        );
        self.regions.overlay.push((field, Control::AssetField));
        y += field_h + gap;

        if card.listing.is_some() && card.fault.is_none() && !self.reading(card) {
            let strip_h = c.px(28.0);
            self.draw_kinds(c, Area::new(content.x, y, content.w, strip_h), card);
            y += strip_h + c.px(6.0);
        }

        let bottom = area.bottom() - c.px(theme::CARD_PADDING) - button_h;
        let frame = Area::new(content.x, y, content.w, bottom - c.px(12.0) - y);
        let radius = c.px(theme::RADIUS);
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            frame.x,
            frame.y,
            frame.w,
            frame.h,
            radius,
            theme::surface(Level::Tree),
        );
        let inner = Area::new(
            frame.x + c.px(4.0),
            frame.y + c.px(4.0),
            frame.w - c.px(8.0),
            frame.h - c.px(8.0),
        );
        card.list = inner;

        if card.listing.is_none() {
            self.draw_no_listing(c, inner, card, looks.download);
        } else if self.reading(card) {
            self.draw_reading(c, inner);
        } else if card.found.hits.is_empty() {
            self.draw_quiet(c, inner, card.fault.as_deref().unwrap_or("No assets match"));
        } else {
            self.draw_hits(c, frame, inner, card, row_h, small);
        }

        let side = c.px(theme::FIELD_HEIGHT);
        let pick = Area::new(content.x, bottom, side + c.px(4.0), side);
        let open = Area::new(pick.right() + gap, bottom, side + c.px(4.0), side);
        widgets::icon_button(c, pick, Glyph::Folder, looks.pick);
        widgets::icon_button(c, open, Glyph::Open, looks.open);
        self.regions.overlay.push((pick, Control::AssetPick));
        self.regions.overlay.push((open, Control::AssetOpen));

        let close_w = widgets::button_width(c, "Close").max(c.px(theme::CARD_BUTTON_WIDTH));
        let close = Area::new(content.right() - close_w, bottom, close_w, button_h);
        let show_w = widgets::button_width(c, "Show zone").max(c.px(theme::CARD_BUTTON_WIDTH));
        let show = Area::new(close.x - gap - show_w, bottom, show_w, button_h);
        widgets::button(c, show, "Show zone", looks.show);
        widgets::button(c, close, "Close", looks.close);
        self.regions
            .overlay
            .push((show, Control::CardButton(CardButton::Confirm)));
        self.regions
            .overlay
            .push((close, Control::CardButton(CardButton::Cancel)));

        let path = card
            .listing
            .as_ref()
            .map(|folder| crate::platform::path_text(folder))
            .unwrap_or_default();
        let path_area = Area::new(
            open.right() + c.px(12.0),
            bottom,
            show.x - c.px(12.0) - open.right() - c.px(12.0),
            button_h,
        );
        let fitted = c
            .text
            .fit(&path, small, Weight::Regular, path_area.w.max(0.0))
            .into_owned();
        c.label(
            &fitted,
            path_area,
            theme::SMALL_TEXT_SIZE,
            Weight::Regular,
            secondary,
            Align::Left,
        );
    }

    fn draw_kinds(&mut self, c: &mut Canvas, area: Area, card: &mut AssetCard) {
        let found = &card.found;
        let mut pills: Vec<(Control, String, String, bool)> = vec![(
            Control::AllKinds,
            "All".into(),
            compact_count(found.all),
            card.kind.is_none(),
        )];
        if let Some(kind) = card
            .kind
            .as_ref()
            .filter(|kind| !found.kinds.iter().any(|(k, _)| k == *kind))
        {
            pills.push((
                Control::AssetKind(usize::MAX),
                kind.clone(),
                "0".into(),
                true,
            ));
        }
        let kinds_from = pills.len();
        pills.extend(found.kinds.iter().enumerate().map(|(i, (kind, count))| {
            (
                Control::AssetKind(i),
                kind.clone(),
                compact_count(*count),
                card.kind.as_ref() == Some(kind),
            )
        }));
        let widths: Vec<f32> = pills
            .iter()
            .map(|(_, name, count, _)| widgets::filter_segment_width(c, name, count))
            .collect();
        let edge = c.px(2.0);
        let room = area.w - edge * 2.0;
        let mut shown: Vec<usize> = Vec::new();
        let mut used = 0.0;
        for (i, w) in widths.iter().enumerate() {
            let rest = pills.len() - i - 1;
            let more_w = if rest > 0 {
                widgets::filter_segment_width(c, "More", &compact_count(rest))
            } else {
                0.0
            };
            if used + w + more_w > room {
                break;
            }
            used += w;
            shown.push(i);
        }
        if let Some(selected) = pills
            .iter()
            .position(|part| part.3)
            .filter(|index| !shown.contains(index))
        {
            while shown.len() > 1 {
                let hidden = pills.len() - shown.len();
                let more_w = widgets::filter_segment_width(c, "More", &compact_count(hidden));
                if used + widths[selected] + more_w <= room {
                    break;
                }
                let last = shown.pop().unwrap_or(0);
                used -= widths[last];
            }
            shown.push(selected);
            used += widths[selected];
        }
        card.more = (kinds_from..pills.len())
            .filter(|index| !shown.contains(index))
            .map(|index| index - kinds_from)
            .collect();
        let more =
            (!card.more.is_empty()).then(|| ("More".to_string(), compact_count(card.more.len())));
        let more_w = more.as_ref().map_or(0.0, |(name, count)| {
            widgets::filter_segment_width(c, name, count)
        });
        let strip = Area::new(area.x, area.y, used + more_w + edge * 2.0, area.h);
        widgets::filter_strip(c, strip);
        let mut x = strip.x + edge;
        let mut place = |c: &mut Canvas,
                         app: &mut Application,
                         control: Control,
                         name: &str,
                         count: &str,
                         lit: bool,
                         w: f32| {
            let segment = Area::new(x, area.y, w, area.h);
            let look = Look {
                pressed: app.input.pressed == Some(control) && app.input.hover == Some(control),
                focused: app.ring(control),
                ..Look::new(app.hover_amount(control), true)
            };
            widgets::filter_segment(c, segment, name, count, look, theme::ink(1.0), lit);
            app.regions.overlay.push((segment, control));
            x += w;
        };
        for i in shown {
            let (control, name, count, lit) = &pills[i];
            place(c, self, *control, name, count, *lit, widths[i]);
        }
        if let Some((name, count)) = more {
            let open = self
                .overlay
                .menu
                .as_ref()
                .is_some_and(|menu| menu.kind == MenuKind::Kinds && !self.overlay.menu_closing);
            place(c, self, Control::MoreKinds, &name, &count, open, more_w);
        }
    }

    fn draw_quiet(&mut self, c: &mut Canvas, inner: Area, text: &str) {
        let line = Area::new(
            inner.x + c.px(12.0),
            inner.y + inner.h * 0.42 - c.px(10.0),
            inner.w - c.px(24.0),
            c.px(20.0),
        );
        let fitted = c
            .text
            .fit(text, c.text_size(theme::TEXT_SIZE), Weight::Regular, line.w)
            .into_owned();
        c.label(
            &fitted,
            line,
            theme::TEXT_SIZE,
            Weight::Regular,
            theme::ink_secondary(),
            Align::Center,
        );
    }

    fn draw_reading(&mut self, c: &mut Canvas, inner: Area) {
        let lead = "Reading asset listing";
        let dots = ".".repeat(self.reading_dots());
        let count = match self.asset_search.progress.zones() {
            (_, 0) => String::new(),
            (read, total) => format!(" ({}/{} zones)", full_count(read), full_count(total)),
        };
        let size = theme::TEXT_SIZE;
        let lead_w = c.measure(lead, size, Weight::Regular);
        let dots_w = c.measure("...", size, Weight::Regular);
        let count_w = c.measure(&count, size, Weight::Regular);
        let line_h = c.px(20.0);
        let y = inner.y + inner.h * 0.42 - line_h / 2.0;
        let x = (inner.x + (inner.w - lead_w - dots_w - count_w) / 2.0).round();
        let ink = theme::ink_secondary();
        c.label(
            lead,
            Area::new(x, y, lead_w, line_h),
            size,
            Weight::Regular,
            ink,
            Align::Left,
        );
        c.label(
            &dots,
            Area::new(x + lead_w, y, dots_w, line_h),
            size,
            Weight::Regular,
            ink,
            Align::Left,
        );
        c.label(
            &count,
            Area::new(x + lead_w + dots_w, y, count_w + c.px(2.0), line_h),
            size,
            Weight::Regular,
            ink,
            Align::Left,
        );
    }

    fn draw_no_listing(&mut self, c: &mut Canvas, inner: Area, card: &AssetCard, look: Look) {
        let (text, fault) = self.listing_status(card);
        let middle = inner.y + inner.h * 0.42;
        let line = Area::new(
            inner.x + c.px(12.0),
            middle - c.px(26.0),
            inner.w - c.px(24.0),
            c.px(20.0),
        );
        let fitted = c
            .text
            .fit(
                &text,
                c.text_size(theme::TEXT_SIZE),
                Weight::Regular,
                line.w,
            )
            .into_owned();
        c.label(
            &fitted,
            line,
            theme::TEXT_SIZE,
            Weight::Regular,
            if fault {
                theme::error()
            } else {
                theme::ink_secondary()
            },
            Align::Center,
        );
        if assets::listing_url(card.game).is_none() {
            return;
        }
        let w = widgets::button_width(c, "Download").max(c.px(100.0));
        let button = Area::new(
            (inner.x + inner.w / 2.0 - w / 2.0).round(),
            middle + c.px(4.0),
            w,
            c.px(theme::BUTTON_HEIGHT),
        );
        widgets::button(c, button, "Download", look);
        self.regions.overlay.push((button, Control::AssetDownload));
    }

    fn draw_hits(
        &mut self,
        c: &mut Canvas,
        frame: Area,
        inner: Area,
        card: &AssetCard,
        row_h: f32,
        small: f32,
    ) {
        let hits = &card.found.hits;
        let offset = card.scroll.value().round();
        let first = (offset / row_h).floor().max(0.0) as usize;
        let count = (inner.h / row_h).ceil() as usize + 2;
        let bar_w = inner.w - c.px(theme::SCROLLBAR_WIDTH);
        let zone_w = (bar_w * 0.3).round();
        let kind_w = c.px(96.0);
        let query = card.edit.text.trim().to_ascii_lowercase();
        let needle = query
            .split_once(',')
            .map_or(query.as_str(), |(_, name)| name)
            .to_string();
        let hovered = match self.input.hover {
            Some(Control::AssetHit(i)) => Some(i),
            _ => None,
        };
        c.text.set_clip(Some(inner.clip()));
        for (index, hit) in hits.iter().enumerate().skip(first).take(count) {
            let y = inner.y + index as f32 * row_h - offset;
            let bar = Area::new(inner.x, y, bar_w, row_h).intersect(&inner);
            if bar.h <= 0.0 {
                continue;
            }
            let selected = card.selected == Some(index);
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
                let amount = self.hover_amount(Control::AssetHit(index));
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
            let strength = if hit.reference { 0.6 } else { 1.0 };
            let (main, quiet) = if selected {
                (theme::paper(), theme::paper())
            } else {
                (
                    theme::with_alpha(theme::ink(1.0), strength),
                    theme::with_alpha(theme::ink_secondary(), strength),
                )
            };
            let pad = c.px(8.0);
            let name_area = Area::new(bar.x + pad, y, bar_w - zone_w - kind_w - pad * 3.0, row_h);
            let kind_area = Area::new(name_area.right() + pad, y, kind_w, row_h);
            let zone_area = Area::new(kind_area.right() + pad, y, zone_w - pad, row_h);
            draw_name(c, name_area, &hit.name, &needle, main);
            let kind = c
                .text
                .fit(&hit.kind, small, Weight::Regular, kind_area.w)
                .into_owned();
            c.label(
                &kind,
                kind_area,
                theme::SMALL_TEXT_SIZE,
                Weight::Regular,
                quiet,
                Align::Left,
            );
            let zone = c
                .text
                .fit(&hit.zone, small, Weight::Regular, zone_area.w)
                .into_owned();
            c.label(
                &zone,
                zone_area,
                theme::SMALL_TEXT_SIZE,
                Weight::Regular,
                quiet,
                Align::Right,
            );
            self.regions.overlay.push((bar, Control::AssetHit(index)));
        }
        if card.capped() {
            let y = inner.y + hits.len() as f32 * row_h - offset;
            let note = Area::new(inner.x, y, bar_w, row_h);
            if note.intersect(&inner).h > 0.0 {
                let text = format!(
                    "First {} of {}. Type to narrow the list.",
                    full_count(hits.len()),
                    full_count(card.found.total)
                );
                c.label(
                    &text,
                    note,
                    theme::SMALL_TEXT_SIZE,
                    Weight::Regular,
                    theme::ink_secondary(),
                    Align::Center,
                );
            }
        }
        c.text.set_clip(None);
        let track = Area::new(
            frame.right() - c.px(theme::SCROLLBAR_WIDTH) - c.px(2.0),
            inner.y,
            c.px(theme::SCROLLBAR_WIDTH),
            inner.h,
        );
        let hover = self.hover_amount(Control::AssetScroll).max(
            if matches!(self.input.drag, Some(super::Drag::AssetScroll { .. })) {
                1.0
            } else {
                0.0
            },
        );
        if let Some(handle) =
            widgets::scrollbar(c, track, card.content(row_h), inner.h, offset, hover, false)
        {
            self.regions.overlay.push((handle, Control::AssetScroll));
        }
    }
}

fn draw_name(c: &mut Canvas, area: Area, name: &str, needle: &str, color: tiny_skia::Color) {
    let size = c.text_size(theme::TEXT_SIZE);
    let at = if needle.is_empty() {
        None
    } else {
        name.to_ascii_lowercase().find(needle)
    };
    let Some(at) = at.filter(|_| c.text.measure(name, size, Weight::Bold) <= area.w) else {
        let fitted = c.text.fit(name, size, Weight::Regular, area.w).into_owned();
        c.label(
            &fitted,
            area,
            theme::TEXT_SIZE,
            Weight::Regular,
            color,
            Align::Left,
        );
        return;
    };
    let parts = [
        (&name[..at], Weight::Regular),
        (&name[at..at + needle.len()], Weight::Bold),
        (&name[at + needle.len()..], Weight::Regular),
    ];
    let mut x = area.x;
    for (part, weight) in parts {
        if part.is_empty() {
            continue;
        }
        let w = c.text.measure(part, size, weight);
        c.label(
            part,
            Area::new(x, area.y, (area.right() - x).max(1.0), area.h),
            theme::TEXT_SIZE,
            weight,
            color,
            Align::Left,
        );
        x += w;
    }
}
