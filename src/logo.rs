//! The name in large letters: on the left it has crumbled to ash, on the
//! right it glows again. Two pixels stand in one place of the terminal, one
//! above the other.

use crate::theme::Theme;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;

const HEIGHT: usize = 10;
const R: [&str; HEIGHT] = [
    "######.", "#######", "##...##", "##...##", "######.", "######.", "##.##..", "##..##.",
    "##...##", "##...##",
];
const E: [&str; HEIGHT] = [
    "#######", "#######", "##.....", "##.....", "######.", "######.", "##.....", "##.....",
    "#######", "#######",
];
const V: [&str; HEIGHT] = [
    "##...##", "##...##", "##...##", "##...##", "##...##", "##...##", ".##.##.", ".##.##.",
    "..###..", "..###..",
];
const I: [&str; HEIGHT] = ["##"; HEIGHT];
const A: [&str; HEIGHT] = [
    "..###..", ".#####.", "##...##", "##...##", "#######", "#######", "##...##", "##...##",
    "##...##", "##...##",
];
const B: [&str; HEIGHT] = [
    "######.", "#######", "##...##", "##...##", "######.", "######.", "##...##", "##...##",
    "#######", "######.",
];
const L: [&str; HEIGHT] = [
    "##.....", "##.....", "##.....", "##.....", "##.....", "##.....", "##.....", "##.....",
    "#######", "#######",
];
const LETTERS: [[&str; HEIGHT]; 9] = [R, E, V, I, V, A, B, L, E];

const GAP: usize = 2;
/// Eight letters of seven, one of two, and the gaps between them.
pub const WIDTH: u16 = 8 * 7 + 2 + 8 * GAP as u16;
/// With a line above it for the sparks.
pub const ROWS: u16 = HEIGHT as u16 / 2 + 1;

/// Looks random, and is the same every time.
fn chance(a: usize, b: usize) -> usize {
    let mut n = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca6b);
    n ^= n >> 15;
    n = n.wrapping_mul(0x2c1b_3c6d) & 0xffff_ffff;
    (n ^ n >> 12) % 100
}

/// How hot the pixel is, or none where there is nothing or no longer.
fn pixel(x: usize, y: usize, tick: usize) -> Option<u32> {
    let mut start = 0;
    let (number, letter) = LETTERS.iter().enumerate().find(|(_, letter)| {
        let is_past = x >= start + letter[0].len() + GAP;
        if is_past {
            start += letter[0].len() + GAP;
        }
        !is_past
    })?;
    if letter[y].as_bytes().get(x - start) != Some(&b'#') {
        return None;
    }
    // The first letters fall apart, but can still be read.
    let is_gone = chance(x, y) < [11, 8, 5, 2].get(number).copied().unwrap_or(0);
    if is_gone {
        return None;
    }
    let along = x * 100 / usize::from(WIDTH);
    // Hotter below, and a slow glow that moves through the hot end.
    let below = y * 14 / HEIGHT;
    let wave = (tick / 2 + x + 2 * y) % 24;
    let glow = wave.abs_diff(12) * along / 100;
    let heat = (along + below + glow).saturating_sub(14).min(100);
    Some(u32::try_from(heat).unwrap_or(100))
}

pub fn draw(
    buffer: &mut Buffer,
    area: Rect,
    theme: &Theme,
    tick: usize,
    fit: impl Fn(ratatui::style::Style) -> ratatui::style::Style,
) {
    let area = area.intersection(buffer.area);
    if area.width < WIDTH || area.height < ROWS {
        return;
    }
    let color = |heat: Option<u32>| heat.and_then(|heat| fit(theme.heat(heat)).fg);
    for x in 0..WIDTH {
        for row in 0..ROWS - 1 {
            let (column, y) = (usize::from(x), usize::from(row) * 2);
            let (top, bottom) = (pixel(column, y, tick), pixel(column, y + 1, tick));
            let cell = &mut buffer[(area.x + x, area.y + 1 + row)];
            let (sign, front, back) = match (top, bottom) {
                (None, None) => continue,
                (Some(_), None) => ("▀", color(top), None),
                (None, Some(_)) => ("▄", color(bottom), None),
                // Without colours, both halves have to be the same sign.
                (Some(_), Some(_)) if color(top) == color(bottom) => ("█", color(top), None),
                (Some(_), Some(_)) => ("▀", color(top), color(bottom)),
            };
            cell.set_symbol(sign);
            if let Some(front) = front {
                cell.set_fg(front);
            }
            if let Some(back) = back {
                cell.set_bg(back);
            }
        }
    }
    // Sparks rise from the hot half, through whatever is empty.
    const LIFE: usize = 18;
    for spark in 0..7 {
        let age = tick + spark * 11;
        let (round, age) = (age / LIFE, age % LIFE);
        let half = usize::from(WIDTH) / 2;
        let x = half + chance(spark + 3, round) * half / 100;
        let Some(row) = usize::from(ROWS - 1).checked_sub(age / 3) else {
            continue;
        };
        let place = (area.x + x as u16, area.y + row as u16);
        let cell = &mut buffer[place];
        if cell.symbol() == " " {
            cell.set_symbol(if age < LIFE / 2 { "•" } else { "·" });
            let heat = u32::try_from(100 - age * 5).unwrap_or(0);
            if let Some(color) = color(Some(heat)) {
                cell.set_fg(color);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::THEMES;

    #[test]
    fn letters_have_their_size_and_glow_to_the_right() {
        for letter in LETTERS {
            assert!(letter.iter().all(|row| row.len() == letter[0].len()));
        }
        let width: usize = LETTERS.iter().map(|letter| letter[0].len() + GAP).sum();
        assert_eq!(width - GAP, usize::from(WIDTH));
        for tick in 0..60 {
            let heat = |range: std::ops::Range<usize>| -> u32 {
                let all = range.flat_map(|x| (0..HEIGHT).filter_map(move |y| pixel(x, y, tick)));
                let all: Vec<u32> = all.collect();
                all.iter().sum::<u32>() / all.len() as u32
            };
            assert!(heat(0..7) < 25 && heat(67..74) > 80);
        }
    }

    #[test]
    fn too_little_room_draws_nothing() {
        let area = Rect::new(0, 0, WIDTH - 1, ROWS);
        let mut buffer = Buffer::empty(area);
        draw(&mut buffer, area, &THEMES[0], 5, |style| style);
        assert_eq!(buffer, Buffer::empty(area));
    }
}
