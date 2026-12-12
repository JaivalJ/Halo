//! What the pill and the hover card look like. All sizes in 96-dpi units.

use crate::gfx::{Align, Canvas};
use crate::preferences::{Layout, Summary};
use crate::providers::{Icon, Limit, Reading};
use crate::timefmt;
use crate::Status;

// Colors are 0xAARRGGBB.
const BG: u32 = 0xFF0B_0B0D;
const BORDER: u32 = 0xFF26_262B;
const TRACK: u32 = 0xFF2A_2A30;
const ICON_BG: u32 = 0xFF1C_1C21;
const LOGO_BG: u32 = 0xFFF4_F6FA;
const TEXT: u32 = 0xFFED_EDED;
const DIM: u32 = 0xFF8A_8A93;
const WARN: u32 = 0xFFFF_B020;
const LOW: u32 = 0xFFFF_5A52;
/// "Finished, not yet seen" badge.
const DONE: u32 = 0xFF34_D399;
const DONE_TEXT: u32 = 0xFF06_2A1E;
/// Finished items listed per service in the card before "+N more".
const MAX_DONE: usize = 3;

fn ago(secs: i64) -> String {
    match secs {
        s if s < 60 => "just now".into(),
        s if s < 3600 => format!("{}m ago", s / 60),
        s => format!("{}h ago", s / 3600),
    }
}

fn reading_age(now: i64, updated_at: i64) -> String {
    let seconds = now.saturating_sub(updated_at);
    if seconds >= 86_400 {
        format!("{}d ago", seconds / 86_400)
    } else {
        ago(seconds)
    }
}

/// Lines the card spends on a service's finished items.
fn done_lines(p: &Status) -> usize {
    match p.done.len() {
        n if n > MAX_DONE => MAX_DONE + 1,
        n => n,
    }
}

fn left(l: &Limit) -> Option<f64> {
    let Reading::PercentUsed(used) = l.reading else { return None };
    Some((100.0 - used).clamp(0.0, 100.0))
}

/// Brand color, or red when nearly out.
fn tone(brand: u32, left: f64) -> u32 {
    if left <= 15.0 { LOW } else { brand }
}

fn draw_icon(c: &Canvas, icon: Icon, color: u32, cx: f32, cy: f32, s: f32) {
    match icon {
        Icon::Image(pixels) => c.image_circle(pixels, cx, cy, 10.0 * s, LOGO_BG),
        Icon::Letter(ch) => {
            let r = 9.0 * s;
            c.text(&ch.to_string(), cx - r, cy - r, r * 2.0, r * 2.0, 11.0 * s, true, color, Align::Center);
        }
    }
}

fn color_track(accent: u32) -> u32 {
    let channel = |shift| {
        (((TRACK >> shift) & 255_u32) + 2_u32 * ((accent >> shift) & 255_u32)) / 3_u32
    };
    0xFF00_0000_u32 | (channel(16) << 16) | (channel(8) << 8) | channel(0)
}

// ---- pill (always visible) ---------------------------------------------------

const PILL_W: f32 = 80.0;
const PILL_PAD: f32 = 12.0;
const PILL_ROW: f32 = 36.0;
const RING_X: f32 = 25.0;
const RING_R: f32 = 13.0;

#[derive(Clone, Copy)]
pub struct Grid {
    cols: usize,
    rows: usize,
    cell_width: f32,
    vertical: bool,
    compact: bool,
    fit: f32,
}

impl Grid {
    pub fn new(layout: Layout, count: usize, width: f32, height: f32) -> Self {
        let slots = count.max(1);
        let vertical = layout == Layout::Vertical;
        let compact = count > 0 && layout == Layout::Compact;
        let cell_width = if compact { 48.0 } else { PILL_W };
        let max_cols = ((width - 2.0 * PILL_PAD) / cell_width).max(1.0) as usize;
        let max_rows = ((height - 2.0 * PILL_PAD) / PILL_ROW).max(1.0) as usize;
        let (cols, rows) = if vertical {
            let rows = slots.min(max_rows);
            (slots.div_ceil(rows), rows)
        } else {
            let cols = slots.min(max_cols);
            (cols, slots.div_ceil(cols))
        };
        let fit = |cols, rows| {
            let w = cols as f32 * cell_width;
            let h = PILL_PAD * 2.0 + rows as f32 * PILL_ROW;
            (width.max(1.0) / w).min(height.max(1.0) / h).min(1.0)
        };
        let mut grid = Self { cols, rows, cell_width, vertical, compact, fit: fit(cols, rows) };
        // Rearrange only if the normal wrap can't show every tile at full scale.
        if grid.fit < 1.0 {
            for cols in 1..=slots {
                let rows = slots.div_ceil(cols);
                let scale = fit(cols, rows);
                if scale > grid.fit {
                    grid.cols = cols;
                    grid.rows = rows;
                    grid.fit = scale;
                }
            }
        }
        grid
    }

    pub fn size(self) -> (f32, f32) {
        let (w, h) = self.canvas_size();
        (w * self.fit, h * self.fit)
    }

    pub fn fit_scale(self) -> f32 { self.fit }

    fn canvas_size(self) -> (f32, f32) {
        (self.cols as f32 * self.cell_width, PILL_PAD * 2.0 + self.rows as f32 * PILL_ROW)
    }

    fn cell(self, i: usize) -> (f32, f32) {
        let (col, row) = if self.vertical { (i / self.rows, i % self.rows) } else { (i % self.cols, i / self.cols) };
        (col as f32 * self.cell_width, PILL_PAD + row as f32 * PILL_ROW + PILL_ROW / 2.0)
    }

    pub fn index(self, x: f32, y: f32, count: usize) -> Option<usize> {
        let col = (x / self.fit / self.cell_width).floor();
        let row = ((y / self.fit - PILL_PAD) / PILL_ROW).floor();
        if col < 0.0 || row < 0.0 || col >= self.cols as f32 || row >= self.rows as f32 {
            return None;
        }
        let (col, row) = (col as usize, row as usize);
        let index = if self.vertical { col * self.rows + row } else { row * self.cols + col };
        (index < count).then_some(index)
    }
}

fn compact_count(count: u64) -> String {
    if count < 1000 { count.to_string() } else { format!("{}k", count / 1000) }
}

fn summary_percentage(limits: &[crate::providers::Limit], summary: Summary, now: i64) -> Option<f64> {
    let active = || limits.iter().filter(|limit| !limit.expired(now));
    let weekly = || active().find(|limit| limit.label == "Weekly").and_then(left);
    let short = || active().find(|limit| limit.is_session()).and_then(left);
    let tightest = || active().filter_map(left).reduce(f64::min);
    match summary {
        Summary::Weekly => weekly().or_else(tightest),
        Summary::Session => short().or_else(weekly).or_else(tightest),
        Summary::Tightest => tightest(),
    }
}

pub fn draw_pill(c: &Canvas, st: &[&Status], grid: Grid, summary: Summary) {
    let (w, h) = grid.canvas_size();
    let radius = (w.min(h) - 1.0) / 2.0;
    c.round_rect(0.5, 0.5, w - 1.0, h - 1.0, radius.min(28.0), BG, BORDER);
    if st.is_empty() {
        c.text("Add AIs", 0.0, 0.0, w, h, 12.0, true, TEXT, Align::Center);
        return;
    }

    let now = crate::timefmt::now();
    for (i, p) in st.iter().enumerate() {
        let (x, cy) = grid.cell(i);
        let ring_x = x + RING_X;
        let percent = summary_percentage(&p.limits, summary, now);
        let count = p.limits.iter().find_map(|limit| match limit.reading {
            Reading::CountLeft(value) => Some(value),
            _ => None,
        });
        let balance = p.limits.iter().find_map(|limit| match limit.reading {
            Reading::Balance(currency, cents) => Some((currency, cents)),
            _ => None,
        });
        let spend = p.limits.iter().find_map(|limit| match limit.reading {
            Reading::Spend(currency, cents) => Some((currency, cents)),
            _ => None,
        });
        let credits = p.limits.iter().find_map(|limit| match limit.reading {
            Reading::Credits(credits) => Some(credits),
            _ => None,
        });
        let stale = p.reading_is_stale(now);
        let color = if stale {
            DIM
        } else if let Some(value) = percent {
            tone(p.color, value)
        } else if count == Some(0) || credits == Some(0.0) || balance.is_some_and(|(_, cents)| cents <= 0) {
            LOW
        } else if p.updated_at.is_some() {
            p.color
        } else {
            DIM
        };

        let track = if percent.is_some() || stale { TRACK } else { color_track(p.color) };
        c.ring(ring_x, cy, RING_R, 2.5, track, color, percent.unwrap_or(0.0) / 100.0);
        draw_icon(c, p.icon, p.color, ring_x, cy, 1.0);
        if !grid.compact {
            let label = percent.map(|v| format!("{v:.0}%")).or_else(|| count.map(compact_count))
                .or_else(|| credits.map(|credits| if credits < 10.0 { format!("{credits:.1}") } else { compact_count(credits.floor() as u64) }))
                .or_else(|| balance.or(spend).map(|(currency, cents)| {
                    let sign = if cents < 0 { "−" } else { "" };
                    let whole = cents.unsigned_abs() / 100;
                    if whole == 0 && cents != 0 {
                        format!("{sign}{}.{:02}", currency.symbol(), cents.unsigned_abs())
                    } else {
                        format!("{sign}{}{}", currency.symbol(), compact_count(whole))
                    }
                }))
                .unwrap_or_else(|| if p.open_only { "↗".into() } else { "–".into() });
            let text_x = ring_x + RING_R + 5.0;
            if let Some(at) = p.updated_at {
                c.text(&label, text_x, cy - 14.0, 36.0, 17.0, 12.5, true, color, Align::Left);
                let age = reading_age(now, at);
                let short = if age == "just now" { "now" } else { &age };
                c.text(short, text_x, cy + 3.0, 36.0, 11.0, 9.0, false, DIM, Align::Left);
            } else {
                c.text(&label, text_x, cy - 10.0, 36.0, 20.0, 12.5, true, color, Align::Left);
            }
        }

        // Something finished here and you haven't looked yet: a green dot on the ring,
        // with a count once there's more than one.
        let n = p.done.len();
        if n > 0 {
            let (bx, by) = (ring_x + 10.0, cy - 10.0);
            let r = if n > 1 { 7.0 } else { 4.5 };
            c.circle(bx, by, r + 1.5, BG);
            c.circle(bx, by, r, DONE);
            if n > 1 {
                let t = if n > 9 { "9+".to_string() } else { n.to_string() };
                c.text(&t, bx - r, by - r, r * 2.0, r * 2.0, 9.0, true, DONE_TEXT, Align::Center);
            }
        }
    }
}

// ---- hover card -------------------------------------------------------------

pub const CARD_W: f32 = 244.0;
const CP: f32 = 14.0; // padding
const HEAD: f32 = 26.0;
const LROW: f32 = 18.0;
const BAR: f32 = 14.0;
const MSG: f32 = 16.0;
const SYNC_MSG: f32 = 3.0 * MSG;
const SEP: f32 = 14.0;

pub fn card_height(st: &[&Status]) -> f32 {
    let mut h = CP;
    for (i, p) in st.iter().enumerate() {
        if i > 0 {
            h += SEP;
        }
        h += HEAD + (LROW + BAR) * p.limits.len() as f32;
        if p.sync_error.is_some() {
            h += SYNC_MSG;
        } else if p.error.is_some() || p.limits.is_empty() {
            h += MSG;
        }
        if p.updated_at.is_some() {
            h += MSG;
        }
        h += LROW * done_lines(p) as f32;
    }
    h + CP
}

pub fn draw_card(c: &Canvas, st: &[&Status], now: i64) {
    let h = card_height(st);
    c.round_rect(0.5, 0.5, CARD_W - 1.0, h - 1.0, 14.0, BG, BORDER);
    let inner = CARD_W - CP * 2.0;
    let mut y = CP;

    for (i, p) in st.iter().enumerate() {
        if i > 0 {
            c.line(CP, y + SEP / 2.0, CARD_W - CP, y + SEP / 2.0, 1.0, BORDER);
            y += SEP;
        }

        // Header: icon, name, plan.
        let cy = y + HEAD / 2.0 - 2.0;
        c.circle(CP + 10.0, cy, 11.0, ICON_BG);
        draw_icon(c, p.icon, p.color, CP + 10.0, cy, 0.85);
        c.text(&p.name, CP + 28.0, cy - 10.0, 120.0, 20.0, 13.5, true, TEXT, Align::Left);
        if let Some(plan) = &p.plan {
            c.text(&plan.to_uppercase(), CARD_W - CP - 80.0, cy - 10.0, 80.0, 20.0, 10.5, true, DIM, Align::Right);
        }
        y += HEAD;

        // One line + bar per limit.
        for l in &p.limits {
            let remaining = (!l.expired(now)).then(|| left(l)).flatten();
            let color = if p.reading_is_stale(now) || l.expired(now) { DIM } else {
                remaining.map_or(p.color, |lf| tone(p.color, lf))
            };
            let name = if p.id == "claude" && l.is_session() { "5-hour" } else { &l.label };
            let label = match l.resets_at {
                Some(t) if t > now => format!("{name}  ·  resets in {}", timefmt::countdown(t - now)),
                Some(_) => format!("{name}  ·  awaiting refresh"),
                None => name.to_string(),
            };
            let (value, width) = match l.reading {
                Reading::PercentUsed(_) => (remaining.map_or_else(|| "—".into(), |value| format!("{value:.0}%")), 48.0),
                Reading::CountLeft(count) => (format!("{count} left"), 86.0),
                Reading::Credits(credits) => (format!("{credits:.2} left"), 130.0),
                Reading::Balance(currency, cents) | Reading::Spend(currency, cents) => {
                    let sign = if cents < 0 { "−" } else { "" };
                    let absolute = cents.unsigned_abs();
                    (format!("{sign}{}.{:02} {}", absolute / 100, absolute % 100, currency.code()), 130.0)
                }
            };
            c.text(&label, CP, y, inner - width, LROW, 11.5, false, DIM, Align::Left);
            c.text(&value, CARD_W - CP - width, y, width, LROW, 12.5, true, color, Align::Right);
            if let Some(lf) = remaining {
                c.bar(CP, y + LROW + 2.0, inner, 4.0, lf / 100.0, TRACK, color);
            }
            y += LROW + BAR;
        }

        if let Some(error) = p.sync_error {
            let message = if p.from_webview { error.webview_message(&p.name) } else { error.message(&p.name) };
            c.wrapped_text(&message, CP, y, inner, SYNC_MSG, 11.0, WARN);
            y += SYNC_MSG;
        } else if let Some(err) = &p.error {
            c.text(err, CP, y, inner, MSG, 11.0, false, WARN, Align::Left);
            y += MSG;
        } else if p.limits.is_empty() {
            c.text(if p.open_only { "Shortcut" } else { "Loading…" }, CP, y, inner, MSG, 11.0, false, DIM, Align::Left);
            y += MSG;
        }

        if let Some(at) = p.updated_at {
            let mut caption = format!("Updated {}", reading_age(now, at));
            if p.from_browser && p.reading_is_stale(now) {
                caption.push_str(" · open in Chrome");
            }
            c.text(&caption, CP, y, inner, MSG, 10.5, false, DIM, Align::Left);
            y += MSG;
        }

        // Finished and not yet seen, newest first.
        let mut done: Vec<_> = p.done.iter().collect();
        done.sort_by_key(|i| std::cmp::Reverse(i.at));
        for i in done.iter().take(MAX_DONE) {
            c.circle(CP + 3.0, y + LROW / 2.0, 3.0, DONE);
            let kind = if i.cli { "Done" } else { "Reply" };
            c.text(&format!("{kind}: {}", i.label), CP + 11.0, y, inner - 11.0 - 56.0, LROW, 11.5, false, TEXT, Align::Left);
            c.text(&ago(now - i.at), CARD_W - CP - 56.0, y, 56.0, LROW, 10.5, false, DIM, Align::Right);
            y += LROW;
        }
        if done.len() > MAX_DONE {
            c.text(&format!("+{} more", done.len() - MAX_DONE), CP + 11.0, y, inner - 11.0, LROW, 10.5, false, DIM, Align::Left);
            y += LROW;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reading_ages_show_whole_elapsed_minutes_hours_or_days() {
        assert_eq!(reading_age(100, 99), "just now");
        assert_eq!(reading_age(180, 100), "1m ago");
        assert_eq!(reading_age(3600, 1), "59m ago");
        assert_eq!(reading_age(3601, 1), "1h ago");
        assert_eq!(reading_age(86401, 1), "1d ago");
    }

    #[test]
    fn prefers_the_selected_window_and_falls_back_after_its_reset() {
        let limits = [
            crate::providers::Limit::percent("Session", 50.0, Some(1200)),
            crate::providers::Limit::percent("Weekly", 25.0, Some(2400)),
        ];
        assert_eq!(summary_percentage(&limits, Summary::Session, 1100), Some(50.0));
        assert_eq!(summary_percentage(&limits, Summary::Weekly, 1100), Some(75.0));
        assert_eq!(summary_percentage(&limits, Summary::Session, 1200), Some(75.0));
    }

    #[test]
    fn wrapped_cells_keep_draw_and_click_positions_aligned() {
        for layout in [Layout::Vertical, Layout::Horizontal, Layout::Compact] {
            let grid = Grid::new(layout, 11, 320.0, 200.0);
            let (width, height) = grid.size();
            assert!(width <= 320.0 && height <= 200.0);
            for index in 0..11 {
                let (x, y) = grid.cell(index);
                assert_eq!(grid.index(x + 24.0, y, 11), Some(index));
            }
            assert_eq!(grid.index(-1.0, 42.0, 11), None);
            assert_eq!(grid.index(24.0, 0.0, 11), None);
        }
    }

    #[test]
    fn the_full_catalog_fits_a_small_work_area() {
        for layout in [Layout::Vertical, Layout::Horizontal, Layout::Compact] {
            for (width, height) in [(320.0, 200.0), (480.0, 270.0), (1920.0, 1080.0)] {
                for count in [1, 36, 48] {
                    let grid = Grid::new(layout, count, width, height);
                    let (w, h) = grid.size();
                    assert!(w <= width + 0.001 && h <= height + 0.001, "{layout:?} needs {w} × {h}");
                    for index in 0..count {
                        let (x, y) = grid.cell(index);
                        let scale = grid.fit_scale();
                        assert_eq!(grid.index((x + 24.0) * scale, y * scale, count), Some(index));
                    }
                }
            }
        }
    }
}
