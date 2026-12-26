use super::{Application, CardButton, Control};
use crate::game::Game;
use crate::ui::canvas::{self, Align, Weight};
use crate::ui::theme::{self, Level};
use crate::ui::widgets::{self, Area, Canvas, Glyph, Look};

const WIDTH: f32 = 520.0;
const ZONETOOL_ROW: f32 = 46.0;
const ROW: f32 = 40.0;
const ICON: f32 = 26.0;
const COLUMNS: usize = 2;
const COLUMN_GAP: f32 = 20.0;
const LINE: f32 = 17.0;
const BAR: f32 = 3.0;

impl Application {
    pub(super) fn setup_card_area(&self, c: &Canvas) -> Area {
        let rows = Game::available().count().div_ceil(COLUMNS);
        let w = c
            .px(WIDTH)
            .min(self.window.width as f32 - c.px(theme::CARD_WINDOW_MARGIN));
        let h = (c.px(theme::CARD_HEADER)
            + c.px(ZONETOOL_ROW)
            + c.px(ROW) * rows as f32
            + c.px(26.0)
            + c.px(theme::BUTTON_HEIGHT)
            + c.px(theme::CARD_PADDING))
        .min(self.window.height as f32 - c.px(theme::CARD_WINDOW_MARGIN));
        Area::new(
            ((self.window.width as f32 - w) / 2.0).round(),
            ((self.window.height as f32 - h) / 2.0).round(),
            w,
            h,
        )
    }

    fn setup_look(&self, control: Control) -> Look {
        Look {
            focused: self.ring(control),
            ..Look::new(self.hover_amount(control), self.enabled(control))
        }
    }

    pub(super) fn zonetool_status(&self) -> (String, bool) {
        if let Some(progress) = &self.downloads.zonetool {
            let text = match progress.bytes() {
                None => "Checking".to_string(),
                Some((done, total)) if done >= total => "Unpacking".to_string(),
                Some((done, total)) => format!(
                    "Downloading {} of {}",
                    crate::disk::size_text(done),
                    crate::disk::size_text(total)
                ),
            };
            return (text, false);
        }
        if let Some(fault) = &self.downloads.zonetool_fault {
            return (fault.clone(), true);
        }
        match (&self.exe, self.managed_build()) {
            (_, Some(build)) if self.downloads.up_to_date => {
                (format!("Up to date, built {}", build.label()), false)
            }
            (_, Some(build)) => (format!("Built {}", build.label()), false),
            (Some(path), None) => (crate::platform::path_text(path), false),
            (None, None) => ("Not found".into(), false),
        }
    }

    pub(super) fn managed_build(&self) -> Option<&crate::release::Build> {
        self.build
            .as_ref()
            .filter(|_| self.settings.zonetool_path.trim().is_empty())
    }

    pub(super) fn draw_progress(&self, c: &mut Canvas, x: f32, bottom: f32, w: f32) {
        let Some((done, total)) = self
            .downloads
            .zonetool
            .as_ref()
            .and_then(|progress| progress.bytes())
        else {
            return;
        };
        let h = c.px(BAR);
        let y = (bottom - h).round();
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            x,
            y,
            w,
            h,
            h / 2.0,
            theme::surface(Level::Border),
        );
        let filled = (w * (done as f64 / total as f64) as f32).round();
        if filled >= h {
            canvas::fill_rounded_rect(&mut c.pixmap, x, y, filled, h, h / 2.0, theme::accent());
        }
    }

    fn two_lines(
        &self,
        c: &mut Canvas,
        area: Area,
        title: &str,
        detail: &str,
        color: tiny_skia::Color,
        detail_color: tiny_skia::Color,
    ) {
        let line_h = c.px(LINE);
        let top = (area.y + (area.h - line_h * 2.0) / 2.0).round();
        c.label(
            title,
            Area::new(area.x, top, area.w, line_h),
            theme::TEXT_SIZE,
            Weight::Bold,
            color,
            Align::Left,
        );
        let size = c.text_size(theme::SMALL_TEXT_SIZE);
        let fitted = c
            .text
            .fit(detail, size, Weight::Regular, area.w)
            .into_owned();
        c.label(
            &fitted,
            Area::new(area.x, top + line_h, area.w, line_h),
            theme::SMALL_TEXT_SIZE,
            Weight::Regular,
            detail_color,
            Align::Left,
        );
    }

    pub(super) fn draw_setup_card(&mut self, c: &mut Canvas, area: Area) {
        let content = widgets::card(c, area, "Setup");
        let side = c.px(theme::FIELD_HEIGHT);
        let gap = c.px(theme::SPACING);
        let pick_w = side + c.px(4.0);
        let row_h = c.px(ZONETOOL_ROW);
        let y = content.y;

        let top = y + ((row_h - side) / 2.0).round() - c.px(4.0);
        let pick = Area::new(content.right() - pick_w, top, pick_w, side);
        let label = if self.managed_build().is_some() {
            "Update"
        } else {
            "Download"
        };
        let download_w = widgets::button_width(c, "Download").max(c.px(96.0));
        let download = Area::new(pick.x - gap - download_w, top, download_w, side);
        widgets::button(c, download, label, self.setup_look(Control::SetupDownload));
        widgets::icon_button(
            c,
            pick,
            Glyph::Folder,
            self.setup_look(Control::SetupZonetool),
        );
        self.regions
            .overlay
            .push((download, Control::SetupDownload));
        self.regions.overlay.push((pick, Control::SetupZonetool));
        let (status, fault) = self.zonetool_status();
        let detail_color = if fault {
            theme::error()
        } else {
            theme::ink_secondary()
        };
        let text = Area::new(
            content.x,
            y - c.px(4.0),
            download.x - gap * 2.0 - content.x,
            row_h,
        );
        self.two_lines(c, text, "x64-zt", &status, theme::ink(1.0), detail_color);
        self.draw_progress(c, content.x, y + row_h - c.px(2.0), content.w);

        let games = Area::new(content.x, y + row_h + c.px(4.0), content.w, 0.0);
        self.draw_setup_games(c, games, pick_w, side);

        let next = CardButton::Confirm;
        if self.welcomed() {
            let done = [("Done", Control::CardButton(next))];
            self.card_buttons(c, area, content, &done, None);
        } else {
            let skip = ("Skip tutorial", Control::CardButton(CardButton::Cancel));
            let next = [("Next", Control::CardButton(next))];
            self.card_buttons(c, area, content, &next, Some(skip));
        }
    }

    fn draw_setup_games(&mut self, c: &mut Canvas, area: Area, pick_w: f32, side: f32) {
        let row_h = c.px(ROW);
        let icon = c.px(ICON).round();
        let gap = c.px(COLUMN_GAP);
        let column_w = ((area.w - gap * (COLUMNS - 1) as f32) / COLUMNS as f32).floor();
        let rows = Game::available().count().div_ceil(COLUMNS);
        for (index, game) in Game::available().enumerate() {
            let x = area.x + (column_w + gap) * (index / rows) as f32;
            let y = area.y + row_h * (index % rows) as f32;
            let path = self.settings.path(game).trim().to_string();
            let set = !path.is_empty();
            if let Some(image) = self.tab_icon(game, icon as u32) {
                canvas::draw_image(
                    &mut c.pixmap,
                    &image,
                    x,
                    (y + (row_h - icon) / 2.0).round(),
                    icon,
                    icon,
                    if set { 1.0 } else { 0.5 },
                );
            }
            let control = Control::SetupFolder(game);
            let button = Area::new(
                x + column_w - pick_w,
                y + ((row_h - side) / 2.0).round(),
                pick_w,
                side,
            );
            widgets::icon_button(c, button, Glyph::Folder, self.setup_look(control));
            self.regions.overlay.push((button, control));
            let text_x = x + icon + c.px(10.0);
            let detail = if set {
                crate::platform::file_name(std::path::Path::new(&path))
            } else {
                "No folder".to_string()
            };
            let color = if set {
                theme::ink(1.0)
            } else {
                theme::ink_secondary()
            };
            self.two_lines(
                c,
                Area::new(text_x, y, button.x - c.px(8.0) - text_x, row_h),
                game.label(),
                &detail,
                color,
                theme::ink_secondary(),
            );
        }
    }
}
