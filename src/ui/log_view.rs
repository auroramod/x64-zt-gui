use super::numbers::compact_count;
use super::{Application, Control, Spot};
use crate::job::{self, Outcome};
use crate::log::{Filter, Kind, LEVEL_COLUMNS, LineRef};
use crate::ui::canvas::{self, Align, Weight};
use crate::ui::theme::{self, Level};
use crate::ui::widgets::{self, Area, Canvas, FieldLook, Look, Tween};
use std::time::Duration;

const QUIET_AFTER: Duration = Duration::from_secs(10);

fn char_range(text: &str, from: usize, to: usize) -> (usize, usize) {
    let mut start = text.len();
    let mut end = text.len();
    for (count, (i, _)) in text.char_indices().enumerate() {
        if count == from {
            start = i;
        }
        if count == to {
            end = i;
            break;
        }
    }
    (start.min(end), end)
}

fn level_color(kind: Kind) -> tiny_skia::Color {
    match kind {
        Kind::Warning => theme::warning(),
        Kind::Error => theme::error(),
        Kind::Debug => theme::ink_disabled(),
        _ => theme::ink_secondary(),
    }
}

fn word_character(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '_' | '.' | '/' | '\\' | ':' | '-')
}

impl Application {
    fn rule_columns(&self) -> usize {
        if self.layout.columns == 0 {
            usize::MAX
        } else {
            self.layout.columns
        }
    }

    fn log_rows(&self) -> usize {
        self.log.total_rows() + usize::from(self.log.provisional.is_some())
    }

    fn log_max(&self) -> f32 {
        (self.log_rows() as f32 * self.layout.row_height - self.layout.log_text.h).max(0.0)
    }

    fn log_offset(&self) -> f32 {
        self.log_pane.scroll.value().clamp(0.0, self.log_max())
    }

    pub(super) fn draw_log_region(&mut self, c: &mut Canvas) {
        self.regions.log.clear();
        let region = self.layout.log_region;
        if region.w <= 0.0 {
            return;
        }
        canvas::replace_rect(
            &mut c.pixmap,
            region.x,
            region.y,
            region.w,
            region.h,
            theme::surface(Level::Window),
        );
        self.draw_status(c);
        self.draw_log(c);
        if self.run.is_some() {
            self.draw_strip(c);
        }
    }

    fn draw_status(&mut self, c: &mut Canvas) {
        let area = self.layout.status;
        let s = c.px(theme::SPACING);
        let button_h = c.px(22.0);
        let top = (area.middle_y() - button_h / 2.0).round();
        let mut right = area.right();

        if self.run.is_some() {
            let width = c.measure("Stop", theme::SMALL_TEXT_SIZE, Weight::Bold) + c.px(24.0);
            let stop = Area::new(right - width, top, width, button_h);
            widgets::quiet_button(
                c,
                stop,
                "Stop",
                self.status_look(Control::Stop),
                theme::error(),
            );
            self.regions.log.push((stop, Control::Stop));
            right = stop.x - s;
        } else if !self.log.is_empty() {
            let width = c.measure("Clear", theme::SMALL_TEXT_SIZE, Weight::Bold) + c.px(20.0);
            let clear = Area::new(right - width, top, width, button_h);
            widgets::quiet_button(
                c,
                clear,
                "Clear",
                self.status_look(Control::ClearLog),
                theme::ink_secondary(),
            );
            self.regions.log.push((clear, Control::ClearLog));
            right = clear.x - s;
        }
        if let Some(find) = self.log_pane.find.clone() {
            let width = c.measure("Close", theme::SMALL_TEXT_SIZE, Weight::Bold) + c.px(20.0);
            let close = Area::new(right - width, top, width, button_h);
            widgets::quiet_button(
                c,
                close,
                "Close",
                self.status_look(Control::FindClose),
                theme::ink_secondary(),
            );
            self.regions.log.push((close, Control::FindClose));
            let field_w = c.px(200.0).min((close.x - area.x) * 0.5);
            let field = Area::new(close.x - s - field_w, top, field_w, button_h);
            widgets::field(
                c,
                field,
                FieldLook {
                    edit: &find,
                    focused: self.focused(Control::FindField),
                    hover: self.hover_amount(Control::FindField),
                    enabled: true,
                    invalid: false,
                    placeholder: "Find",
                    caret_on: self.caret_on(),
                },
            );
            self.regions.log.push((field, Control::FindField));
            right = field.x - s;
        }

        let mut x = area.x + c.px(2.0);
        let (text, color, weight) = if let Some(run) = &self.run {
            (run.step.clone(), theme::ink(1.0), Weight::Bold)
        } else if let Some((outcome, text)) = &self.result {
            let color = match outcome {
                Outcome::Done => theme::accent(),
                Outcome::Failed => theme::error(),
                Outcome::Stopped => theme::ink_secondary(),
            };
            (text.clone(), color, Weight::Bold)
        } else {
            (String::new(), theme::ink(1.0), Weight::Regular)
        };
        let filters: Vec<_> = [
            (Filter::Info, Control::Infos, "Info", theme::ink(0.85)),
            (
                Filter::Warning,
                Control::Warnings,
                "Warnings",
                theme::warning(),
            ),
            (Filter::Error, Control::Errors, "Errors", theme::error()),
        ]
        .into_iter()
        .map(|(filter, control, name, color)| {
            let count = compact_count(self.log.count(filter));
            let width = widgets::filter_segment_width(c, name, &count);
            (filter, control, name, color, count, width)
        })
        .collect();
        let strip_w: f32 = filters.iter().map(|filter| filter.5).sum::<f32>() + c.px(4.0);
        if right - strip_w >= x + c.px(120.0) {
            let strip = Area::new(right - strip_w, top, strip_w, button_h);
            widgets::filter_strip(c, strip);
            let mut segment_x = strip.x + c.px(2.0);
            for (filter, control, name, color, count, width) in filters {
                let segment = Area::new(segment_x, top, width, button_h);
                let look = Look {
                    pressed: self.input.pressed == Some(control)
                        && self.input.hover == Some(control),
                    focused: self.ring(control),
                    ..Look::new(self.hover_amount(control), self.log.count(filter) > 0)
                };
                widgets::filter_segment(
                    c,
                    segment,
                    name,
                    &count,
                    look,
                    color,
                    self.log.shown(filter),
                );
                self.regions.log.push((segment, control));
                segment_x += width;
            }
            right = strip.x - s;
        }
        let gap = c.px(12.0);
        let time = self.run.as_ref().map(|_| job::elapsed_text(self.elapsed()));
        let quiet = self
            .run
            .as_ref()
            .map(|run| run.heard.elapsed())
            .filter(|quiet| *quiet >= QUIET_AFTER)
            .map(|quiet| format!("No output for {}", job::elapsed_text(quiet)));
        let time_w = time.as_ref().map_or(0.0, |stamp| {
            c.measure(stamp, theme::TEXT_SIZE, Weight::Regular) + gap
        });
        let quiet_w = quiet.as_ref().map_or(0.0, |label| {
            c.measure(label, theme::TEXT_SIZE, Weight::Regular) + gap
        });
        if !text.is_empty() {
            let room = (right - gap - x - time_w - quiet_w).max(c.px(60.0));
            let width = c.label(
                &text,
                Area::new(x, area.y, room, area.h),
                theme::TEXT_SIZE,
                weight,
                color,
                Align::Left,
            );
            x += width + gap;
        }
        if let Some(time) = time {
            c.label(
                &time,
                Area::new(x, area.y, time_w, area.h),
                theme::TEXT_SIZE,
                Weight::Regular,
                theme::ink_secondary(),
                Align::Left,
            );
            x += time_w;
        }
        if let Some(quiet) = quiet {
            c.label(
                &quiet,
                Area::new(x, area.y, (right - x).max(0.0), area.h),
                theme::TEXT_SIZE,
                Weight::Regular,
                theme::warning(),
                Align::Left,
            );
        }
    }

    fn status_look(&self, control: Control) -> Look {
        Look {
            pressed: self.input.pressed == Some(control) && self.input.hover == Some(control),
            focused: self.ring(control),
            ..Look::new(self.hover_amount(control), true)
        }
    }

    fn draw_log(&mut self, c: &mut Canvas) {
        let area = self.layout.log;
        let radius = c.px(theme::RADIUS);
        canvas::fill_rounded_rect(
            &mut c.pixmap,
            area.x,
            area.y,
            area.w,
            area.h,
            radius,
            theme::surface(Level::Log),
        );
        let border = if self.ring(Control::LogArea) {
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
        self.regions.log.push((area, Control::LogArea));
        self.layout.strip = Area::new(
            area.x + radius,
            area.y + c.px(1.0),
            area.w - radius * 2.0,
            c.px(2.0),
        );

        let size = c.text_size(theme::LOG_TEXT_SIZE);
        let advance = c.text.mono_advance(size);
        let row_h = c.px(theme::LOG_ROW_HEIGHT);
        let wrap = self.settings.log_wrap;
        let inset = c.px(8.0);
        let bar = c.px(theme::SCROLLBAR_WIDTH);
        let text = Area::new(
            area.x + inset + c.px(4.0),
            area.y + c.px(6.0),
            area.w - inset * 2.0 - c.px(4.0) - bar,
            area.h - c.px(12.0) - if wrap { 0.0 } else { bar },
        );
        let columns = if wrap {
            ((text.w / advance).floor() as usize).max(24)
        } else {
            0
        };
        self.layout.log_text = text;
        self.layout.columns = columns;
        self.layout.row_height = row_h;
        self.layout.advance = advance;
        self.log.layout(columns);

        if self.log.is_empty() && self.log.provisional.is_none() {
            self.draw_log_empty(c, area);
            return;
        }

        let max = self.log_max();
        if self.log_pane.follow && (self.log_pane.scroll.target() - max).abs() > 0.5 {
            if self.log_pane.scroll.running() {
                self.log_pane.scroll.toward(max, theme::SCROLL_EASE);
            } else {
                self.log_pane.scroll = Tween::settled(max);
            }
        }
        let offset = self.log_offset();
        let rule = self.rule_columns();
        let total = self.log.total_rows();
        let first = (offset / row_h).floor() as usize;
        let count = (text.h / row_h).ceil() as usize + 1;
        let hscroll = if wrap {
            0.0
        } else {
            self.log_pane.horizontal_scroll
        };
        let selection = self
            .log_pane
            .selection
            .filter(|(a, b)| a != b)
            .map(|(a, b)| if a <= b { (a, b) } else { (b, a) });
        let mut widest = 0usize;

        c.text.set_clip(Some(
            Area::new(
                text.x - c.px(4.0),
                area.y + c.px(1.0),
                text.w + c.px(4.0),
                area.h - c.px(2.0),
            )
            .clip(),
        ));
        for row in first..(first + count).min(total) {
            let (index, sub) = self.log.line_at_row(row);
            let line = self.log.line(index);
            let y = text.y + row as f32 * row_h - offset;
            let mc = self.log.message_column(&line, rule);
            let (from, to) = self.log.row_range(&line, columns, sub);
            let last_row = to >= line.characters;
            widest = widest.max(mc + line.characters + 6);
            let column_x = |column: usize| text.x + column as f32 * advance - hscroll;

            if self.log_pane.find_hit == Some(index) {
                canvas::fill_rect(
                    &mut c.pixmap,
                    area.x + widgets::px(c.scale, 1.0),
                    y,
                    area.w - widgets::px(c.scale, 2.0),
                    row_h,
                    theme::accent_alpha(0.12),
                );
            }
            if matches!(line.kind, Kind::Warning | Kind::Error) {
                canvas::fill_rect(
                    &mut c.pixmap,
                    area.x + widgets::px(c.scale, 2.0),
                    y,
                    widgets::px(c.scale, 3.0),
                    row_h,
                    level_color(line.kind),
                );
            }
            if line.kind == Kind::Step && sub == 0 && index > 0 {
                canvas::fill_rect(
                    &mut c.pixmap,
                    text.x,
                    (y + widgets::px(c.scale, 1.0)).round(),
                    text.w,
                    widgets::px(c.scale, 1.0).max(1.0),
                    theme::surface(Level::Border),
                );
            }
            if let Some((a, b)) = selection {
                if (a.0..=b.0).contains(&index) {
                    let start = if index == a.0 { a.1 } else { 0 };
                    let end = if index == b.0 {
                        b.1
                    } else {
                        line.characters + 1
                    };
                    let (s0, s1) = (start.max(from), end.min(if last_row { to + 1 } else { to }));
                    if s1 > s0 {
                        let x0 = column_x(mc + s0 - from);
                        canvas::fill_rect(
                            &mut c.pixmap,
                            x0,
                            y,
                            (s1 - s0) as f32 * advance,
                            row_h,
                            theme::accent_alpha(0.28),
                        );
                    }
                }
            }
            let top = c
                .text
                .top_for_middle(y + row_h / 2.0, size, Weight::Mono)
                .round();
            if sub == 0 {
                if let Some(millis) = line.millis {
                    let stamp = job::millis_text(millis);
                    let right = self.log.time_columns().saturating_sub(2);
                    c.text.draw_run(
                        &mut c.pixmap,
                        &stamp,
                        column_x(right.saturating_sub(stamp.len())),
                        top,
                        size,
                        Weight::Mono,
                        theme::ink_disabled(),
                    );
                }
                let word = line.kind.level();
                if !word.is_empty() && line.kind != Kind::Info {
                    let weight = if matches!(line.kind, Kind::Warning | Kind::Error) {
                        Weight::MonoBold
                    } else {
                        Weight::Mono
                    };
                    c.text.draw_run(
                        &mut c.pixmap,
                        word,
                        column_x(self.log.time_columns()),
                        top,
                        size,
                        weight,
                        level_color(line.kind),
                    );
                }
                if !line.function.is_empty() {
                    let length = line.function.chars().count();
                    let (start, _) = char_range(
                        line.function,
                        length.saturating_sub(self.log.function_room(&line, rule)),
                        length,
                    );
                    c.text.draw_run(
                        &mut c.pixmap,
                        &line.function[start..],
                        column_x(self.log.time_columns() + LEVEL_COLUMNS),
                        top,
                        size,
                        Weight::Mono,
                        theme::ink_secondary(),
                    );
                }
            }
            let (color, weight) = match line.kind {
                Kind::Step => (theme::ink(1.0), Weight::MonoBold),
                Kind::Done => (theme::accent(), Weight::MonoBold),
                Kind::Failed => (theme::error(), Weight::MonoBold),
                Kind::Hint => (theme::ink_secondary(), Weight::Mono),
                Kind::Debug => (theme::ink_secondary(), Weight::Mono),
                _ => (theme::ink(0.92), Weight::Mono),
            };
            let (b0, b1) = char_range(line.message, from, to);
            let pen = c.text.draw_run(
                &mut c.pixmap,
                &line.message[b0..b1],
                column_x(mc),
                top,
                size,
                weight,
                color,
            );
            if last_row && line.repeat > 1 {
                let count = format!(" x{}", line.repeat);
                c.text.draw_run(
                    &mut c.pixmap,
                    &count,
                    pen,
                    top,
                    size,
                    Weight::MonoBold,
                    theme::ink_secondary(),
                );
            }
        }
        if let Some(partial) = self.log.provisional.clone() {
            let y = text.y + total as f32 * row_h - offset;
            if y < text.bottom() && y + row_h > text.y {
                let top = c
                    .text
                    .top_for_middle(y + row_h / 2.0, size, Weight::Mono)
                    .round();
                c.text.draw_run(
                    &mut c.pixmap,
                    &partial,
                    text.x + (self.log.time_columns() + LEVEL_COLUMNS) as f32 * advance - hscroll,
                    top,
                    size,
                    Weight::Mono,
                    theme::ink_disabled(),
                );
            }
        }
        c.text.set_clip(None);

        let content = self.log_rows() as f32 * row_h;
        let track = Area::new(
            area.right() - bar - c.px(2.0),
            area.y + c.px(4.0),
            bar,
            area.h - c.px(8.0) - if wrap { 0.0 } else { bar },
        );
        let hover = self.hover_amount(Control::LogScroll).max(
            if matches!(self.input.drag, Some(super::Drag::LogScroll { .. })) {
                1.0
            } else {
                0.0
            },
        );
        if let Some(handle) = widgets::scrollbar(c, track, content, text.h, offset, hover, false) {
            self.regions.log.push((handle, Control::LogScroll));
        }
        if !wrap {
            let content_w = widest as f32 * advance;
            let track = Area::new(
                area.x + c.px(4.0),
                area.bottom() - bar - c.px(2.0),
                area.w - c.px(8.0) - bar,
                bar,
            );
            let hover = self.hover_amount(Control::LogHorizontal).max(
                if matches!(self.input.drag, Some(super::Drag::LogHorizontal { .. })) {
                    1.0
                } else {
                    0.0
                },
            );
            if let Some(handle) = widgets::scrollbar(
                c,
                track,
                content_w.max(hscroll + text.w),
                text.w,
                hscroll,
                hover,
                true,
            ) {
                self.regions.log.push((handle, Control::LogHorizontal));
            }
        }

        if !self.log_pane.follow && self.log_pane.unseen > 0 {
            let label = format!(
                "{} new line{}",
                self.log_pane.unseen,
                if self.log_pane.unseen == 1 { "" } else { "s" }
            );
            let h = c.px(24.0);
            let w = c.measure(&label, theme::SMALL_TEXT_SIZE, Weight::Bold) + c.px(24.0);
            let pill = Area::new(
                area.right() - w - bar - c.px(12.0),
                area.bottom() - h - c.px(10.0) - if wrap { 0.0 } else { bar },
                w,
                h,
            );
            widgets::shadow(c, pill, h / 2.0, 0.6);
            let hover = self.hover_amount(Control::NewLines);
            canvas::fill_rounded_rect(
                &mut c.pixmap,
                pill.x,
                pill.y,
                pill.w,
                pill.h,
                h / 2.0,
                theme::mix(
                    theme::surface(Level::Menu),
                    theme::surface(Level::RowHover),
                    hover,
                ),
            );
            canvas::stroke_rounded_rect(
                &mut c.pixmap,
                pill.x,
                pill.y,
                pill.w,
                pill.h,
                h / 2.0,
                widgets::px(c.scale, 1.0).max(1.0),
                theme::mix(theme::surface(Level::Border), theme::accent(), hover),
            );
            c.label(
                &label,
                pill,
                theme::SMALL_TEXT_SIZE,
                Weight::Bold,
                theme::ink(1.0),
                Align::Center,
            );
            self.regions.log.push((pill, Control::NewLines));
        }
    }

    fn draw_log_empty(&mut self, c: &mut Canvas, area: Area) {
        let middle = area.y + area.h * 0.45;
        if self.exe.is_none() {
            c.label(
                crate::zonetool::NOT_FOUND,
                Area::new(area.x, middle - c.px(24.0), area.w, c.px(20.0)),
                theme::TEXT_SIZE,
                Weight::Regular,
                theme::ink_secondary(),
                Align::Center,
            );
            let w = widgets::button_width(c, "Locate").max(c.px(90.0));
            let button = Area::new(
                (area.x + area.w / 2.0 - w / 2.0).round(),
                middle + c.px(4.0),
                w,
                c.px(theme::BUTTON_HEIGHT),
            );
            let look = Look {
                focused: self.ring(Control::Locate),
                pressed: self.input.pressed == Some(Control::Locate),
                ..Look::new(self.hover_amount(Control::Locate), true)
            };
            widgets::button(c, button, "Locate", look);
            self.regions.log.push((button, Control::Locate));
        } else {
            c.label(
                "No output",
                Area::new(area.x, area.y, area.w, area.h * 0.9),
                theme::TEXT_SIZE,
                Weight::Regular,
                theme::ink_disabled(),
                Align::Center,
            );
        }
    }

    pub(super) fn draw_strip(&mut self, c: &mut Canvas) {
        let strip = self.layout.strip;
        if strip.w <= 0.0 {
            return;
        }
        canvas::replace_rect(
            &mut c.pixmap,
            strip.x,
            strip.y,
            strip.w,
            strip.h,
            theme::surface(Level::Window),
        );
        canvas::fill_rect(
            &mut c.pixmap,
            strip.x,
            strip.y,
            strip.w,
            strip.h,
            theme::surface(Level::Log),
        );
        if self.run.is_none() {
            return;
        }
        let segment = (strip.w * 0.22).max(c.px(40.0));
        let start = strip.x - segment + (strip.w + segment) * self.strip_position();
        let slices = 16;
        let slice = segment / slices as f32;
        for i in 0..slices {
            let x0 = (start + i as f32 * slice).max(strip.x);
            let x1 = (start + (i + 1) as f32 * slice).min(strip.right());
            if x1 <= x0 {
                continue;
            }
            let t = (i as f32 + 0.5) / slices as f32;
            let alpha = 1.0 - (t * 2.0 - 1.0).abs();
            canvas::fill_rect(
                &mut c.pixmap,
                x0,
                strip.y,
                x1 - x0,
                strip.h,
                theme::with_alpha(theme::accent(), alpha.powf(0.7)),
            );
        }
    }

    pub(super) fn scroll_log_by(&mut self, delta: f32) {
        let max = self.log_max();
        let goal = (self.log_pane.scroll.target().min(max) + delta)
            .clamp(0.0, max)
            .round();
        if delta < 0.0 && max > 0.0 {
            self.log_pane.follow = false;
        }
        self.log_pane.scroll.toward(goal, theme::SCROLL_EASE);
        if goal >= max - 0.5 {
            self.log_pane.follow = true;
            self.log_pane.unseen = 0;
        }
        self.request_log_redraw();
    }

    pub(super) fn follow_bottom(&mut self) {
        self.log_pane.follow = true;
        self.log_pane.unseen = 0;
        let max = self.log_max();
        self.log_pane.scroll.toward(max, theme::SCROLL_EASE);
        self.request_log_redraw();
    }

    fn scroll_to_line(&mut self, index: usize) {
        let row_h = self.layout.row_height;
        let view = self.layout.log_text.h;
        let top = self.log.first_row(index) as f32 * row_h;
        let current = self.log_pane.scroll.target();
        if top < current || top + row_h > current + view {
            self.log_pane.follow = false;
            let goal = (top - view / 3.0).clamp(0.0, self.log_max()).round();
            self.log_pane.scroll.toward(goal, theme::SCROLL_EASE);
        }
        self.request_log_redraw();
    }

    pub(super) fn drag_log_scroll(&mut self, grab: f32) {
        let track_y = self.layout.log.y + self.px(4.0);
        let track_h = self.layout.log.h
            - self.px(8.0)
            - if self.settings.log_wrap {
                0.0
            } else {
                self.px(theme::SCROLLBAR_WIDTH)
            };
        let content = self.log_rows() as f32 * self.layout.row_height;
        let view = self.layout.log_text.h;
        if content <= view {
            return;
        }
        let handle = (track_h * view / content).max(self.px(24.0)).min(track_h);
        let ratio =
            ((self.input.pointer.1 - grab - track_y) / (track_h - handle).max(1.0)).clamp(0.0, 1.0);
        let goal = (ratio * (content - view)).round();
        self.log_pane.follow = goal >= content - view - 0.5;
        if self.log_pane.follow {
            self.log_pane.unseen = 0;
        }
        self.log_pane.scroll = Tween::settled(goal);
        self.request_log_redraw();
    }

    pub(super) fn drag_log_horizontal(&mut self, grab: f32) {
        let area = self.layout.log;
        let track_x = area.x + self.px(4.0);
        let track_w = area.w - self.px(8.0) - self.px(theme::SCROLLBAR_WIDTH);
        let view = self.layout.log_text.w;
        let content = self.widest_visible() as f32 * self.layout.advance;
        let content = content.max(self.log_pane.horizontal_scroll + view);
        if content <= view {
            return;
        }
        let handle = (track_w * view / content).max(self.px(24.0)).min(track_w);
        let ratio =
            ((self.input.pointer.0 - grab - track_x) / (track_w - handle).max(1.0)).clamp(0.0, 1.0);
        self.log_pane.horizontal_scroll = (ratio * (content - view)).round();
        self.request_log_redraw();
    }

    fn widest_visible(&self) -> usize {
        let row_h = self.layout.row_height.max(1.0);
        let first = (self.log_offset() / row_h).floor() as usize;
        let count = (self.layout.log_text.h / row_h).ceil() as usize + 1;
        let rule = self.rule_columns();
        (first..(first + count).min(self.log.total_rows()))
            .map(|row| {
                let line = self.log.line(self.log.line_at_row(row).0);
                self.log.message_column(&line, rule) + line.characters + 6
            })
            .max()
            .unwrap_or(0)
    }

    fn spot_at(&self, (x, y): (f32, f32)) -> Option<Spot> {
        if self.log.is_empty() || self.layout.row_height <= 0.0 {
            return None;
        }
        let text = self.layout.log_text;
        let row = ((y - text.y + self.log_offset()) / self.layout.row_height)
            .floor()
            .max(0.0) as usize;
        let row = row.min(self.log.total_rows().saturating_sub(1));
        let (index, sub) = self.log.line_at_row(row);
        let line = self.log.line(index);
        let mc = self.log.message_column(&line, self.rule_columns());
        let hscroll = if self.settings.log_wrap {
            0.0
        } else {
            self.log_pane.horizontal_scroll
        };
        let column = ((x - text.x + hscroll) / self.layout.advance)
            .round()
            .max(0.0) as usize;
        let (from, to) = self.log.row_range(&line, self.layout.columns, sub);
        let character = from.saturating_add(column.saturating_sub(mc)).min(to);
        Some((index, character))
    }

    pub(super) fn log_press(&mut self, double: bool) {
        let Some(spot) = self.spot_at(self.input.pointer) else {
            self.log_pane.selection = None;
            return self.request_log_redraw();
        };
        if double {
            let line = self.log.line(spot.0);
            let characters: Vec<char> = line.message.chars().collect();
            let mut start = spot.1.min(characters.len());
            let mut end = start;
            while start > 0 && word_character(characters[start - 1]) {
                start -= 1;
            }
            while end < characters.len() && word_character(characters[end]) {
                end += 1;
            }
            self.log_pane.selection = Some(((spot.0, start), (spot.0, end)));
        } else if self.input.modifiers.shift_key() {
            let anchor = self.log_pane.selection.map_or(spot, |(a, _)| a);
            self.log_pane.selection = Some((anchor, spot));
        } else {
            self.log_pane.selection = Some((spot, spot));
        }
        self.request_log_redraw();
    }

    pub(super) fn log_drag(&mut self) {
        let text = self.layout.log_text;
        if self.input.pointer.1 < text.y {
            self.scroll_log_by(-self.layout.row_height);
        } else if self.input.pointer.1 > text.bottom() {
            self.scroll_log_by(self.layout.row_height);
        }
        let point = (
            self.input.pointer.0,
            self.input.pointer.1.clamp(text.y, text.bottom() - 1.0),
        );
        if let (Some(spot), Some((anchor, _))) = (self.spot_at(point), self.log_pane.selection) {
            self.log_pane.selection = Some((anchor, spot));
            self.request_log_redraw();
        }
    }

    fn selected_text(&self) -> Option<String> {
        let (a, b) = self.log_pane.selection.filter(|(a, b)| a != b)?;
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        let mut out = String::new();
        for index in a.0..=b.0.min(self.log.len().saturating_sub(1)) {
            let line: LineRef = self.log.line(index);
            if !self.log.visible(line.kind) {
                continue;
            }
            let whole = index != a.0 && index != b.0;
            if whole {
                out.push_str(&line.copy_text());
            } else {
                let start = if index == a.0 { a.1 } else { 0 };
                let end = if index == b.0 { b.1 } else { line.characters };
                let (s, e) = char_range(line.message, start, end);
                if index == a.0 && start == 0 && index != b.0 {
                    out.push_str(&line.copy_text());
                } else {
                    out.push_str(&line.message[s..e]);
                }
            }
            if index != b.0 {
                out.push('\n');
            }
        }
        Some(out)
    }

    pub(super) fn copy_log_selection(&mut self) {
        let Some(text) = self.selected_text() else {
            return;
        };
        super::set_clipboard(&text);
    }

    pub(super) fn select_all_log(&mut self) {
        if self.log.is_empty() {
            return;
        }
        let last = self.log.len() - 1;
        let end = self.log.line(last).characters;
        self.log_pane.selection = Some(((0, 0), (last, end)));
        self.request_log_redraw();
    }

    pub(super) fn toggle_filter(&mut self, filter: Filter) {
        if self.log.count(filter) == 0 {
            return;
        }
        let shown = self.log.shown(filter);
        self.log.set_shown(filter, !shown);
        self.log_pane.selection = None;
        self.request_log_redraw();
    }

    pub(super) fn jump_to_mark(&mut self, kind: Kind) {
        if let Some(filter) = kind.filter() {
            if !self.log.shown(filter) {
                self.log.set_shown(filter, true);
            }
        }
        if let Some(index) = self.log.next_mark(kind, self.log_pane.find_hit) {
            self.log_pane.find_hit = Some(index);
            self.scroll_to_line(index);
        }
    }

    pub(super) fn find_next(&mut self, backwards: bool) {
        let Some(needle) = self.log_pane.find.as_ref().map(|edit| edit.text.clone()) else {
            return;
        };
        self.log_pane.find_hit = self.log.find(&needle, self.log_pane.find_hit, backwards);
        if let Some(index) = self.log_pane.find_hit {
            self.scroll_to_line(index);
        }
        self.request_log_redraw();
    }
}
