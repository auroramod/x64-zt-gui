use super::{Application, CardButton, Control};
use crate::game::Game;
use crate::ui::canvas::{self, Align, Weight};
use crate::ui::theme;
use crate::ui::widgets::{self, Area, Canvas, Glyph, Look};

const ROW: f32 = 38.0;
const ICON: f32 = 26.0;
const MEGABYTE: u64 = 1024 * 1024;

impl Application {
    pub(super) fn setup_card_area(&self, c: &Canvas) -> Area {
        let rows = 1 + Game::available().count();
        let w = c
            .px(480.0)
            .min(self.window.width as f32 - c.px(theme::CARD_WINDOW_MARGIN));
        let h = (c.px(theme::CARD_HEADER)
            + c.px(ROW) * rows as f32
            + c.px(22.0)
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

    fn zonetool_status(&self) -> (String, bool) {
        if self.downloads.zonetool {
            let done = crate::download::zonetool_bytes(&self.folder);
            return (
                done.map_or("Downloading".to_string(), |bytes| {
                    format!("Downloading {} MB", bytes / MEGABYTE)
                }),
                false,
            );
        }
        if let Some(fault) = &self.downloads.zonetool_fault {
            return (fault.clone(), true);
        }
        match &self.exe {
            Some(path) => (crate::platform::path_text(path), false),
            None => ("Not found".into(), false),
        }
    }

    pub(super) fn draw_setup_card(&mut self, c: &mut Canvas, area: Area) {
        let content = widgets::card(c, area, "Set up");
        let row_h = c.px(ROW);
        let side = c.px(theme::FIELD_HEIGHT);
        let gap = c.px(theme::SPACING);
        let pick_w = side + c.px(4.0);
        let pick_x = content.right() - pick_w;
        let size = c.text_size(theme::TEXT_SIZE);
        let mut y = content.y;

        let top = y + ((row_h - side) / 2.0).round();
        let pick = Area::new(pick_x, top, pick_w, side);
        let download_w = widgets::button_width(c, "Download").max(c.px(96.0));
        let download = Area::new(pick.x - gap - download_w, top, download_w, side);
        widgets::button(
            c,
            download,
            "Download",
            self.setup_look(Control::SetupDownload),
        );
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
        let name_w = c.label(
            "zonetool",
            Area::new(content.x, y, content.w, row_h),
            theme::TEXT_SIZE,
            Weight::Bold,
            theme::ink(1.0),
            Align::Left,
        );
        let (status, fault) = self.zonetool_status();
        let status_x = content.x + name_w + c.px(12.0);
        let status_area = Area::new(status_x, y, download.x - gap - status_x, row_h);
        let fitted = c
            .text
            .fit(&status, size, Weight::Regular, status_area.w)
            .into_owned();
        c.label(
            &fitted,
            status_area,
            theme::TEXT_SIZE,
            Weight::Regular,
            if fault {
                theme::error()
            } else {
                theme::ink_secondary()
            },
            Align::Left,
        );
        y += row_h;

        let icon = c.px(ICON).round();
        let text_x = content.x + icon + c.px(12.0);
        for game in Game::available() {
            canvas::fill_rect(
                &mut c.pixmap,
                content.x,
                y.round(),
                content.w,
                widgets::px(c.scale, 1.0).max(1.0),
                theme::ink(0.08),
            );
            let path = self.settings.path(game).trim().to_string();
            let set = !path.is_empty();
            if let Some(image) = self.tab_icon(game, icon as u32) {
                canvas::draw_image(
                    &mut c.pixmap,
                    &image,
                    content.x,
                    (y + (row_h - icon) / 2.0).round(),
                    icon,
                    icon,
                    if set { 1.0 } else { 0.5 },
                );
            }
            let control = Control::SetupFolder(game);
            let button = Area::new(pick_x, y + ((row_h - side) / 2.0).round(), pick_w, side);
            widgets::icon_button(c, button, Glyph::Folder, self.setup_look(control));
            self.regions.overlay.push((button, control));
            let text_area = Area::new(text_x, y, button.x - gap - text_x, row_h);
            let text = if set {
                path
            } else {
                game.info().title.to_string()
            };
            let fitted = c
                .text
                .fit(&text, size, Weight::Regular, text_area.w)
                .into_owned();
            c.label(
                &fitted,
                text_area,
                theme::TEXT_SIZE,
                Weight::Regular,
                if set {
                    theme::ink(1.0)
                } else {
                    theme::ink_secondary()
                },
                Align::Left,
            );
            y += row_h;
        }

        let button_h = c.px(theme::BUTTON_HEIGHT);
        let done_w = widgets::button_width(c, "Done").max(c.px(theme::CARD_BUTTON_WIDTH));
        let done = Area::new(
            content.right() - done_w,
            area.bottom() - c.px(theme::CARD_PADDING) - button_h,
            done_w,
            button_h,
        );
        widgets::button(
            c,
            done,
            "Done",
            self.setup_look(Control::CardButton(CardButton::Confirm)),
        );
        self.regions
            .overlay
            .push((done, Control::CardButton(CardButton::Confirm)));
    }
}
