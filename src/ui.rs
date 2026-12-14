//! What the pill and the hover card look like. All sizes in 96-dpi units.

use crate::gfx::{Align, Canvas};
use crate::pill_windows;
use crate::preferences::Layout;
use crate::providers::{Icon, Limit, Reading};
use crate::timefmt;
use crate::Status;

// Colors are 0xAARRGGBB.
const BORDER: u32 = 0xFF26_262B;
const LIGHT_BORDER: u32 = 0xFFD6_DDE8;
const TRACK: u32 = 0xFF2A_2A30;
const LOGO_BG: u32 = 0xFFF4_F6FA;
const DIM: u32 = 0xFF8A_8A93;
const LOW: u32 = 0xFFFF_5A52;
const WHITE: u32 = 0xFFFF_FFFF;
const INK: u32 = 0xFF16_233A;
const BLACK: u32 = 0xFF00_0000;
/// "Finished, not yet seen" badge.
const DONE: u32 = 0xFF34_D399;
const DONE_TEXT: u32 = 0xFF06_2A1E;
/// Finished items listed per service in the card before "+N more".
const MAX_DONE: usize = 3;

fn luminance(color: u32) -> f64 {
    let channel = |shift| {
        let srgb = ((color >> shift) & 255_u32) as f64 / 255.0;
        if srgb <= 0.04045 { srgb / 12.92 } else { ((srgb + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

struct PillColors {
    background: u32,
    text: u32,
    border: u32,
    light: bool,
}

impl PillColors {
    fn new(background: u32) -> Self {
        let brightness = luminance(background);
        let light = 1.05 / (brightness + 0.05) < 4.5;
        // Midtones can miss AA with both white and the design ink.
        let text = if !light { WHITE } else if (brightness + 0.05) / (luminance(INK) + 0.05) >= 4.5 { INK } else { BLACK };
        let border = if light { LIGHT_BORDER } else { BORDER };
        Self { background, text, border, light }
    }
}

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

fn draw_icon(c: &Canvas, status: &Status, colors: &PillColors, cx: f32, cy: f32, s: f32) {
    if let Some(pixels) = crate::providers::brands::monochrome_icon(&status.id, colors.light) {
        c.image_circle(pixels, cx, cy, 10.0 * s, colors.background);
        return;
    }
    match status.icon {
        Icon::Image(pixels) => c.image_circle(pixels, cx, cy, 10.0 * s, LOGO_BG),
        Icon::Letter(ch) => {
            let r = 9.0 * s;
            c.text(&ch.to_string(), cx - r, cy - r, r * 2.0, r * 2.0, 11.0 * s, true, colors.text, Align::Center);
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
const COMPACT_ROW: f32 = 32.0;
const RING_X: f32 = 25.0;
const RING_R: f32 = 13.0;
const PILL_TEXT_X: f32 = RING_X + RING_R + 5.0;
const COMPACT_TEXT_X: f32 = 37.0;
const PILL_SEPARATOR: &str = " · ";

#[derive(Clone, Copy)]
pub struct Grid {
    cols: usize,
    rows: usize,
    cell_width: f32,
    row_height: f32,
    vertical: bool,
    compact: bool,
    fit: f32,
}

impl Grid {
    pub fn new(layout: Layout, count: usize, label_width: Option<f32>, width: f32, height: f32) -> Self {
        let slots = count.max(1);
        let vertical = layout == Layout::Vertical;
        let compact = count > 0 && layout == Layout::Compact;
        let row_height = if compact { COMPACT_ROW } else { PILL_ROW };
        let cell_width = match (count, compact, label_width) {
            (0, _, _) => PILL_W,
            (_, _, None) => 48.0,
            (_, true, Some(label)) => (COMPACT_TEXT_X + label + 6.0).max(64.0),
            (_, false, Some(label)) => (PILL_TEXT_X + label + 6.0).max(PILL_W),
        };
        let max_cols = (width / cell_width).max(1.0) as usize;
        let max_rows = ((height - 2.0 * PILL_PAD) / row_height).max(1.0) as usize;
        let (cols, rows) = if vertical {
            let rows = slots.min(max_rows);
            (slots.div_ceil(rows), rows)
        } else {
            let cols = slots.min(max_cols);
            (cols, slots.div_ceil(cols))
        };
        let fit = |cols, rows| {
            let w = cols as f32 * cell_width;
            let h = PILL_PAD * 2.0 + rows as f32 * row_height;
            (width.max(1.0) / w).min(height.max(1.0) / h).min(1.0)
        };
        let mut grid = Self { cols, rows, cell_width, row_height, vertical, compact, fit: fit(cols, rows) };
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
        (self.cols as f32 * self.cell_width, PILL_PAD * 2.0 + self.rows as f32 * self.row_height)
    }

    fn cell(self, i: usize) -> (f32, f32) {
        let (col, row) = if self.vertical { (i / self.rows, i % self.rows) } else { (i % self.cols, i / self.cols) };
        (col as f32 * self.cell_width, PILL_PAD + row as f32 * self.row_height + self.row_height / 2.0)
    }

    pub fn index(self, x: f32, y: f32, count: usize) -> Option<usize> {
        let col = (x / self.fit / self.cell_width).floor();
        let row = ((y / self.fit - PILL_PAD) / self.row_height).floor();
        if col < 0.0 || row < 0.0 || col >= self.cols as f32 || row >= self.rows as f32 {
            return None;
        }
        let (col, row) = (col as usize, row as usize);
        let index = if self.vertical { col * self.rows + row } else { row * self.cols + col };
        (index < count).then_some(index)
    }
}

fn compact_count(count: u64) -> String {
    for (unit, suffix) in [(1_000_000_000_000, "T"), (1_000_000_000, "B"), (1_000_000, "M"), (1000, "k")] {
        if count >= unit { return format!("{}{suffix}", count / unit); }
    }
    count.to_string()
}

pub fn pill_value(limit: &Limit) -> String {
    match limit.reading {
        Reading::PercentUsed(used) => format!("{:.0}%", (100.0 - used).clamp(0.0, 100.0)),
        Reading::CountLeft(count) => compact_count(count),
        Reading::Credits(credits) if credits < 10.0 => format!("{credits:.1}"),
        Reading::Credits(credits) => compact_count(credits.floor() as u64),
        Reading::Balance(currency, cents) | Reading::Spend(currency, cents) => {
            let sign = if cents < 0 { "−" } else { "" };
            let whole = cents.unsigned_abs() / 100;
            if whole == 0 && cents != 0 {
                format!("{sign}{}.{:02}", currency.symbol(), cents.unsigned_abs())
            } else {
                format!("{sign}{}{}", currency.symbol(), compact_count(whole))
            }
        }
    }
}

pub struct PillTile<'a> {
    status: &'a Status,
    label: Option<String>,
    remaining: Option<f64>,
    empty_balance: bool,
}

impl<'a> PillTile<'a> {
    pub fn new(status: &'a Status, windows: &[String], now: i64) -> Self {
        let limits = pill_windows::selected(&status.limits, windows, now);
        let label = if windows.is_empty() {
            None
        } else if limits.is_empty() {
            Some(if status.open_only { "↗" } else { "–" }.into())
        } else {
            Some(limits.iter().map(|limit| pill_value(limit)).collect::<Vec<_>>().join(PILL_SEPARATOR))
        };
        let remaining = limits.iter().find_map(|limit| left(limit));
        let empty_balance = limits.iter().any(|limit| match limit.reading {
            Reading::CountLeft(0) => true,
            Reading::Credits(left) => left == 0.0,
            Reading::Balance(_, cents) => cents <= 0,
            _ => false,
        });
        Self { status, label, remaining, empty_balance }
    }

    pub fn label_width(&self, layout: Layout) -> Option<f32> {
        let label = self.label.as_ref()?;
        // Budget for the Segoe UI number glyphs, separators and GDI+ overhang.
        let width: f32 = label.chars().map(|ch| match ch {
            '%' => 12.0,
            ' ' | '.' | '·' => 4.0,
            _ => 8.0,
        }).sum();
        let scale = if layout == Layout::Compact { 10.5 / 12.5 } else { 1.0 };
        Some((width * scale + 5.0).ceil())
    }
}

pub fn draw_pill(c: &Canvas, tiles: &[PillTile<'_>], grid: Grid, now: i64, background: u32) {
    let colors = PillColors::new(background);
    let (w, h) = grid.canvas_size();
    let radius = (w.min(h) - 1.0) / 2.0;
    c.round_rect(0.5, 0.5, w - 1.0, h - 1.0, radius.min(28.0), colors.background, colors.border);
    if tiles.is_empty() {
        c.text("Add AIs", 0.0, 0.0, w, h, 12.0, true, colors.text, Align::Center);
        return;
    }

    for (i, tile) in tiles.iter().enumerate() {
        let p = tile.status;
        let (x, cy) = grid.cell(i);
        let ring_x = x + if tile.label.is_none() { grid.cell_width / 2.0 } else if grid.compact { 20.0 } else { RING_X };
        let percent = tile.remaining;
        let stale = p.reading_is_stale(now);
        let color = if stale {
            DIM
        } else if let Some(value) = percent {
            tone(p.color, value)
        } else if tile.empty_balance {
            LOW
        } else if p.updated_at.is_some() {
            p.color
        } else {
            DIM
        };

        let track = if percent.is_some() || stale { TRACK } else { color_track(p.color) };
        c.ring(ring_x, cy, RING_R, 2.5, track, color, percent.unwrap_or(0.0) / 100.0);
        draw_icon(c, p, &colors, ring_x, cy, 1.0);
        if let Some(label) = &tile.label {
            let inset = if grid.compact { COMPACT_TEXT_X } else { PILL_TEXT_X };
            let text_x = x + inset;
            let width = grid.cell_width - inset - 6.0;
            if grid.compact {
                c.text(label, text_x, cy - 10.0, width, 20.0, 10.5, true, colors.text, Align::Left);
            } else if let Some(at) = p.updated_at {
                c.text(label, text_x, cy - 14.0, width, 17.0, 12.5, true, colors.text, Align::Left);
                let age = reading_age(now, at);
                let short = if age == "just now" { "now" } else { &age };
                c.text(short, text_x, cy + 3.0, width, 11.0, 9.0, false, colors.text, Align::Left);
            } else {
                c.text(label, text_x, cy - 10.0, width, 20.0, 12.5, true, colors.text, Align::Left);
            }
        }

        // Something finished here and you haven't looked yet: a green dot on the ring,
        // with a count once there's more than one.
        let n = p.done.len();
        if n > 0 {
            let (bx, by) = (ring_x + 10.0, cy - 10.0);
            let r = if n > 1 { 7.0 } else { 4.5 };
            c.circle(bx, by, r + 1.5, colors.background);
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
const RESET_ROW: f32 = 14.0;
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
        h += RESET_ROW * p.limits.iter().filter(|limit| limit.resets_at.is_some()).count() as f32;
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

fn hover_limit_name(reported: &str) -> &str {
    let key = pill_windows::key(reported);
    if pill_windows::minutes(&key).is_some() { pill_windows::label(&key, reported) } else { reported }
}

pub fn draw_card(c: &Canvas, st: &[&Status], now: i64, background: u32) {
    let colors = PillColors::new(background);
    let h = card_height(st);
    c.round_rect(0.5, 0.5, CARD_W - 1.0, h - 1.0, 14.0, colors.background, colors.border);
    let inner = CARD_W - CP * 2.0;
    let mut y = CP;

    for (i, p) in st.iter().enumerate() {
        if i > 0 {
            c.line(CP, y + SEP / 2.0, CARD_W - CP, y + SEP / 2.0, 1.0, colors.border);
            y += SEP;
        }

        // Header: icon, name, plan.
        let cy = y + HEAD / 2.0 - 2.0;
        draw_icon(c, p, &colors, CP + 10.0, cy, 0.85);
        c.text(&p.name, CP + 28.0, cy - 10.0, 120.0, 20.0, 13.5, true, colors.text, Align::Left);
        if let Some(plan) = &p.plan {
            c.text(&plan.to_uppercase(), CARD_W - CP - 80.0, cy - 10.0, 80.0, 20.0, 10.5, true, colors.text, Align::Right);
        }
        y += HEAD;

        // Keep each window name and value on the same line, with reset timing below.
        for l in &p.limits {
            let remaining = (!l.expired(now)).then(|| left(l)).flatten();
            let color = if p.reading_is_stale(now) || l.expired(now) { DIM } else {
                remaining.map_or(p.color, |lf| tone(p.color, lf))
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
            c.text(hover_limit_name(&l.label), CP, y, inner - width, LROW, 11.5, false, colors.text, Align::Left);
            c.text(&value, CARD_W - CP - width, y, width, LROW, 12.5, true, colors.text, Align::Right);
            y += LROW;
            if let Some(at) = l.resets_at {
                let reset = if at > now { format!("Resets in {}", timefmt::countdown(at - now)) }
                    else { "Awaiting refresh".into() };
                c.text(&reset, CP, y, inner, RESET_ROW, 10.5, false, colors.text, Align::Left);
                y += RESET_ROW;
            }
            if let Some(lf) = remaining {
                c.bar(CP, y + 2.0, inner, 4.0, lf / 100.0, TRACK, color);
            }
            y += BAR;
        }

        if let Some(error) = p.sync_error {
            let message = if p.from_webview { error.webview_message(&p.name) } else { error.message(&p.name) };
            c.wrapped_text(&message, CP, y, inner, SYNC_MSG, 11.0, colors.text);
            y += SYNC_MSG;
        } else if let Some(err) = &p.error {
            c.text(err, CP, y, inner, MSG, 11.0, false, colors.text, Align::Left);
            y += MSG;
        } else if p.limits.is_empty() {
            c.text(if p.open_only { "Shortcut" } else { "Loading…" }, CP, y, inner, MSG, 11.0, false, colors.text, Align::Left);
            y += MSG;
        }

        if let Some(at) = p.updated_at {
            let mut caption = format!("Updated {}", reading_age(now, at));
            if p.from_browser && p.reading_is_stale(now) {
                caption.push_str(" · open in Chrome");
            }
            c.text(&caption, CP, y, inner, MSG, 10.5, false, colors.text, Align::Left);
            y += MSG;
        }

        // Finished and not yet seen, newest first.
        let mut done: Vec<_> = p.done.iter().collect();
        done.sort_by_key(|i| std::cmp::Reverse(i.at));
        for i in done.iter().take(MAX_DONE) {
            c.circle(CP + 3.0, y + LROW / 2.0, 3.0, DONE);
            let kind = if i.cli { "Done" } else { "Reply" };
            c.text(&format!("{kind}: {}", i.label), CP + 11.0, y, inner - 11.0 - 56.0, LROW, 11.5, false, colors.text, Align::Left);
            c.text(&ago(now - i.at), CARD_W - CP - 56.0, y, 56.0, LROW, 10.5, false, colors.text, Align::Right);
            y += LROW;
        }
        if done.len() > MAX_DONE {
            c.text(&format!("+{} more", done.len() - MAX_DONE), CP + 11.0, y, inner - 11.0, LROW, 10.5, false, colors.text, Align::Left);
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
    fn shows_selected_windows_in_order_and_falls_back_to_first_available() {
        let limits = [
            Limit::percent("24h", 10.0, None),
            Limit::percent("Weekly", 60.0, Some(2400)),
            Limit::percent("5-hour", 28.0, Some(1200)),
        ];
        let values = |keys: &[&str], now| {
            let keys: Vec<_> = keys.iter().map(|key| key.to_string()).collect();
            pill_windows::selected(&limits, &keys, now).into_iter().map(pill_value).collect::<Vec<_>>().join(PILL_SEPARATOR)
        };
        assert_eq!(values(&["session", "weekly"], 1100), "72% · 40%");
        assert_eq!(values(&["session", "weekly", "closest"], 1100), "72% · 40%");
        assert_eq!(values(&["closest"], 1100), "40%");
        assert_eq!(values(&["session"], 1200), "90%");
        assert_eq!(values(&["monthly"], 1100), "90%");
        assert_eq!(values(&[], 1100), "");
    }

    #[test]
    fn pill_text_and_white_art_follow_wcag_contrast() {
        let navy = 0xFF1F_3A68;
        for (background, expected, light) in [
            (crate::preferences::DEFAULT_PILL_COLOR, WHITE, false),
            (0xFF16_325C, WHITE, false),
            (navy, WHITE, false),
            (0xFF77_7777, BLACK, true),
            (0xFFF1_F5F9, INK, true),
        ] {
            let colors = PillColors::new(background);
            assert_eq!(colors.text, expected);
            assert_eq!(colors.light, light);
        }
        assert!(1.05 / (luminance(navy) + 0.05) >= 4.5);
        // Grey backgrounds cover the full luminance range, including the crossover.
        for grey in 0..=255 {
            let bg = 0xFF00_0000 | grey * 0x01_0101;
            let fg = PillColors::new(bg).text;
            let (bg, fg) = (luminance(bg), luminance(fg));
            assert!((bg.max(fg) + 0.05) / (bg.min(fg) + 0.05) >= 4.5, "grey {grey}");
        }
    }

    #[test]
    fn hover_uses_the_window_names_from_settings() {
        assert_eq!(hover_limit_name("Session"), "5-hour");
        assert_eq!(hover_limit_name("24h"), "Daily");
        assert_eq!(hover_limit_name("7 days"), "Weekly");
        assert_eq!(hover_limit_name("Extra tokens  ·  250 left"), "Extra tokens  ·  250 left");
    }

    #[test]
    fn wrapped_cells_keep_draw_and_click_positions_aligned() {
        for layout in [Layout::Vertical, Layout::Horizontal, Layout::Compact] {
            let grid = Grid::new(layout, 11, Some(73.0), 320.0, 200.0);
            let (width, height) = grid.size();
            assert!(width <= 320.0 && height <= 200.0);
            for index in 0..11 {
                let (x, y) = grid.cell(index);
                let scale = grid.fit_scale();
                assert_eq!(grid.index((x + 24.0) * scale, y * scale, 11), Some(index));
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
                    let grid = Grid::new(layout, count, Some(300.0), width, height);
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

    #[test]
    fn label_space_and_icon_only_sizes_match_all_layouts() {
        for (layout, label, size, icons_only) in [
            (Layout::Vertical, 73.0, (122.0, 132.0), (48.0, 132.0)),
            (Layout::Horizontal, 73.0, (366.0, 60.0), (144.0, 60.0)),
            (Layout::Compact, 63.0, (318.0, 56.0), (144.0, 56.0)),
        ] {
            assert_eq!(Grid::new(layout, 3, Some(label), 1920.0, 1080.0).size(), size);
            assert_eq!(Grid::new(layout, 3, None, 1920.0, 1080.0).size(), icons_only);
        }
    }
}
