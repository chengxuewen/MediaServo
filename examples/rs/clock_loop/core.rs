//! Shared core for the clock-loop ground-truth examples (headless + egui).
//! Lives in a subdirectory so the examples band `rs/*.rs` registry audit does not
//! treat it as a standalone example lane.

use std::time::{SystemTime, UNIX_EPOCH};

use mediaservo_media::pipeline::generator::BitmapFont;

pub fn now_us() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_micros() as i64).unwrap_or(0)
}

pub fn env_parse<T: std::str::FromStr>(key: &str, default: T) -> T {
    std::env::var(key).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

/// Howard Hinnant days_from_civil: UTC civil date -> days since 1970-01-01.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub const GW: usize = 6; // BitmapFont::new() default scale_x=1 -> 6*1
pub const GH: usize = 10; // default scale_y=1 -> 10*1
pub const OX: usize = 4; // TopLeft anchor
pub const OY: usize = 4;
const DIGIT_CELLS: [usize; 17] = [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18, 20, 21, 22];

pub fn digit_templates(font: &BitmapFont) -> [[u8; GW * GH]; 10] {
    let mut t = [[0u8; GW * GH]; 10];
    for d in 0..10u8 {
        let mut buf = [0u8; GW * GH];
        font.draw_glyph(&mut buf, GW, char::from(b'0' + d), 0, 0, GW as u32, GH as u32);
        for i in 0..GW * GH {
            t[d as usize][i] = if buf[i] > 0 { 1 } else { 0 };
        }
    }
    t
}

/// Read the burned DateTime line ("YYYY-MM-DD HH:MM:SS.mmm") from the decoded Y
/// plane -> UTC epoch ms. Only the 17 digit cells are recognized; separators are
/// fixed by the format. Returns None on an implausible date (misread rejected).
pub fn read_datetime_ms(
    y: &[u8],
    stride: usize,
    width: u32,
    height: u32,
    t: &[[u8; GW * GH]; 10],
) -> Option<i64> {
    if (width as usize) < OX + 23 * GW || (height as usize) < OY + GH {
        return None;
    }
    let mut digits = [0u8; 17];
    for (k, &cell) in DIGIT_CELLS.iter().enumerate() {
        let cx = OX + cell * GW;
        let mut mask = [0u8; GW * GH];
        for py in 0..GH {
            for px in 0..GW {
                mask[py * GW + px] = if y[(OY + py) * stride + (cx + px)] > 200 { 1 } else { 0 };
            }
        }
        let mut best = 0usize;
        let mut best_score = usize::MAX;
        for (d, row) in t.iter().enumerate().take(10) {
            let score: usize = mask.iter().zip(row.iter()).map(|(a, b)| (*a ^ *b) as usize).sum();
            if score < best_score {
                best_score = score;
                best = d;
            }
        }
        digits[k] = best as u8;
    }
    let num = |a: usize, b: usize| -> i64 {
        let mut v = 0i64;
        for &digit in &digits[a..=b] {
            v = v * 10 + digit as i64;
        }
        v
    };
    let (year, month, day) = (num(0, 3), num(4, 5), num(6, 7));
    let (hour, min, sec, ms) = (num(8, 9), num(10, 11), num(12, 13), num(14, 16));
    if !(1970..2100).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || min > 59
        || sec > 60
        || ms > 999
    {
        return None;
    }
    Some(
        days_from_civil(year, month, day) * 86_400_000
            + hour * 3_600_000
            + min * 60_000
            + sec * 1000
            + ms,
    )
}

/// I420 (packed, stride==width) -> RGB8 for display.
#[allow(dead_code)] // display helper kept alongside the other frame utilities
pub fn i420_to_rgb(data: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let cw = w.div_ceil(2);
    let y_off = 0;
    let u_off = w * h;
    let v_off = u_off + cw * h.div_ceil(2);
    let mut rgb = vec![0u8; w * h * 3];
    for py in 0..h {
        for px in 0..w {
            let y = data[y_off + py * w + px] as i32;
            let u = data.get(u_off + (py / 2) * cw + px / 2).copied().unwrap_or(128) as i32 - 128;
            let v = data.get(v_off + (py / 2) * cw + px / 2).copied().unwrap_or(128) as i32 - 128;
            let r = y + ((91881 * v) >> 16);
            let g = y - ((22554 * u + 46802 * v) >> 16);
            let b = y + ((116130 * u) >> 16);
            let o = (py * w + px) * 3;
            rgb[o] = r.clamp(0, 255) as u8;
            rgb[o + 1] = g.clamp(0, 255) as u8;
            rgb[o + 2] = b.clamp(0, 255) as u8;
        }
    }
    rgb
}
