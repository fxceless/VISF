//! The light in the photos of saved strangers: soft, warm and with her well lit, whatever it was like there.
//!
//! The game draws its HDR picture and its normal one from the same scene with the same film curve, only for
//! another screen. A photo taken in HDR goes back through the one and out through the other: that is the picture
//! the game makes without HDR. In between there is only light, and there it gets its look.

use crate::rva::{base, rd};
use crate::strangers_photo::is_skin;
use std::sync::OnceLock;

/// The curve for a screen from `low` to `peak` nits (the single stage tone scale of ACES 1.1, which the game
/// uses for HDR). `middle`: how bright middle grey is.
pub struct Curve {
    out: Vec<f32>,
}

const FROM: f32 = -24.0;
const STEPS: f32 = 32.0;
const COUNT: usize = 1281;
/// The three numbers of the game for the HDR picture: middle, black and peak.
const RVA_HDR_MIDDLE: usize = 0x0916_2C8C;
const RVA_HDR_BLACK: usize = 0x0916_2C7C;
const RVA_HDR_PEAK: usize = 0x0916_2C68;
/// `IsHdr()`: reads whether the screen it draws on is an HDR one. It uses storage only the game's own threads
/// have, so it is not called here: what it reads is read, as long as it is that function.
const RVA_IS_HDR: usize = 0x0012_0140;
const ENTRY_IS_HDR: &[u8] =
    &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x28, 0x8B, 0x35, 0xE0, 0x37, 0x82, 0x0A, 0x8B, 0x3D, 0xD6, 0x37];
const RVA_ADAPTER: usize = 0x0A94_3928;
const RVA_SCREEN: usize = 0x0A94_392C;
const RVA_ADAPTERS: usize = 0x075D_DBE8;

fn is_hdr(b: usize) -> bool {
    let at = |rva: usize| unsafe { rd::<u32>(b + rva) }.map(|v| v as usize).filter(|&v| v < 16);
    let read = || {
        let list = b + RVA_ADAPTERS;
        let set = unsafe { rd::<u8>(list + 8) }.filter(|&v| v < 4)? as usize;
        let (adapter, screen) = (at(RVA_ADAPTER)?, at(RVA_SCREEN)?);
        if unsafe { rd::<u32>(list + set * 4 + 0x20) }? as usize <= adapter {
            return None;
        }
        let adapter = unsafe { rd::<usize>(list + set * 8 + adapter * 8 + 0x10) }.filter(|&p| crate::rva::is_valid_ptr(p))?;
        if unsafe { rd::<u32>(adapter + 0x154) }? as usize <= screen {
            return None;
        }
        unsafe { rd::<u8>(adapter + screen * 0x140 + 0x268) }.map(|v| v & 4 != 0)
    };
    crate::rva::starts_with(RVA_IS_HDR, ENTRY_IS_HDR, "the HDR picture") && read().unwrap_or(false)
}

impl Curve {
    pub fn new(low: f32, peak: f32, middle: f32) -> Curve {
        let plain: Vec<f32> = (0..COUNT).map(|i| scale(FROM + i as f32 / STEPS, low, peak)).collect();
        let grey = 0.18f32.log2();
        let off = find(&plain, middle.log2()) - grey;
        let at = |stop: f32| read(&plain, stop + off);
        Curve { out: (0..COUNT).map(|i| at(FROM + i as f32 / STEPS)).collect() }
    }

    /// Light in the scene to nits.
    fn nits(&self, scene: f32) -> f32 {
        read(&self.out, scene.max(1e-7).log2()).exp2()
    }

    fn scene(&self, nits: f32) -> f32 {
        find(&self.out, nits.max(1e-6).log2()).exp2()
    }
}

fn read(table: &[f32], stop: f32) -> f32 {
    let at = ((stop - FROM) * STEPS).clamp(0.0, (COUNT - 1) as f32 - 0.001);
    let i = at as usize;
    table[i] + (table[i + 1] - table[i]) * at.fract()
}

/// Where a rising table reaches `v`.
fn find(table: &[f32], v: f32) -> f32 {
    let i = table.partition_point(|&t| t < v).clamp(1, COUNT - 1);
    let (a, b) = (table[i - 1], table[i]);
    let part = if b > a { ((v - a) / (b - a)).clamp(0.0, 1.0) } else { 0.0 };
    FROM + (i as f32 - 1.0 + part) / STEPS
}

/// log2 of the light in the scene to log2 of nits.
fn scale(stop: f32, low: f32, peak: f32) -> f32 {
    let line = |v: f32, a: (f32, f32), b: (f32, f32)| a.1 + ((v - a.0) / (b.0 - a.0)).clamp(0.0, 1.0) * (b.1 - a.1);
    let l = f32::log10;
    let two = l(2.0);
    let grey = l(0.18);
    let stops_low = line(l(low.max(1e-4)), (-4.0, -15.0), (l(0.02), -6.5));
    let stops_high = line(l(peak), (l(48.0), 6.5), (4.0, 18.0));
    let (from, to) = (grey + stops_low * two, grey + stops_high * two);
    let (dark, white, mid) = (l(low.max(1e-4)), l(peak), l(4.8));
    let (kl, kh) = ((grey - from) / 3.0, (to - grey) / 3.0);
    let slope = |x: f32| 1.55 * x + mid;
    let bend_low = line(stops_low, (-15.0, 0.18), (-6.5, 0.35));
    let bend_high = line(stops_high, (6.5, 0.89), (18.0, 0.90));
    let lows = [dark, dark, dark + bend_low * (mid - dark), slope(-0.5 * kl), slope(0.5 * kl)];
    let highs = [slope(-0.5 * kh), slope(0.5 * kh), mid + bend_high * (white - mid), white, white];
    let x = grey + (stop - 0.18f32.log2()) * two;
    let (c, k) = if x < grey { (lows, 3.0 * (x - from) / (grey - from)) } else { (highs, 3.0 * (x - grey) / (to - grey)) };
    let k = k.clamp(0.0, 2.99999);
    let (i, t) = (k as usize, k.fract());
    let (a, b, c) = (c[i], c[i + 1], c[i + 2]);
    ((0.5 * a - b + 0.5 * c) * t * t + (b - a) * t + 0.5 * (a + b)) / two
}

/// The normal picture: 48 nits, as in a cinema.
fn film() -> &'static Curve {
    static FILM: OnceLock<Curve> = OnceLock::new();
    FILM.get_or_init(|| Curve::new(0.02, 48.0, 4.8))
}

fn to_film(scene: f32) -> f32 {
    ((film().nits(scene) - 0.02) / 47.98).clamp(0.0, 1.0)
}

fn from_film(v: f32) -> f32 {
    film().scene(v.clamp(0.0, 0.999) * 47.98 + 0.02)
}

pub fn light(p: [f32; 3]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

pub fn code(v: f32) -> f32 {
    255.0 * if v <= 0.0031308 { v.max(0.0) * 12.92 } else { 1.055 * v.min(1.0).powf(1.0 / 2.4) - 0.055 }
}

pub fn uncode(v: f32) -> f32 {
    let v = v / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

/// The curve of the picture on the screen now, from the game's own numbers. `None` when that isn't HDR.
pub fn hdr_curve() -> Option<Curve> {
    let b = base();
    if b == 0 || !is_hdr(b) {
        return None;
    }
    let get = |at: usize| unsafe { rd::<f32>(b + at) }.filter(|v| v.is_finite());
    let peak = unsafe { rd::<u32>(b + RVA_HDR_PEAK) }.map(|v| v as f32);
    let middle = get(RVA_HDR_MIDDLE).filter(|v| (8.0..150.0).contains(v)).unwrap_or(35.0);
    let black = get(RVA_HDR_BLACK).filter(|v| (0.0..=1.0).contains(v)).unwrap_or(0.04);
    let peak = peak.filter(|v| (200.0..=10000.0).contains(v)).unwrap_or(1000.0);
    tracing::info!("intimacy/strangers: photo from HDR: middle {middle} black {black} peak {peak}");
    Some(Curve::new(black, peak, middle))
}

/// A dot of the HDR picture (1 is 80 nits) back to the light in the scene.
pub fn from_hdr(curve: &Curve, p: [f32; 3]) -> [f32; 3] {
    let p = p.map(|v| v * 80.0);
    let y = light(p).max(1e-4);
    let k = curve.scene(y) / y;
    p.map(|v| 0.5 * curve.scene(v.max(1e-4)) + 0.5 * v * k)
}

/// The same for a dot of a normal picture, 0 to 1.
pub fn from_sdr(p: [f32; 3]) -> [f32; 3] {
    let y = light(p).max(1e-5);
    let k = from_film(y) / y;
    p.map(|v| v * k)
}

/// And out again: a normal picture, 0 to 1. Bright colours fade a little into white.
fn shown(scene: [f32; 3]) -> [f32; 3] {
    let y = light(scene).max(1e-7);
    let k = to_film(y) / y;
    scene.map(|v| (0.5 * v * k + 0.5 * to_film(v)).clamp(0.0, 1.0))
}

/// How bright (0 to 255) half of her skin is, or half of the picture around her when there is little skin to
/// see; a quarter of the picture is darker than `DARK`, and little of it is lighter than `BRIGHT`. After one
/// taken in the evening under a street light.
const HER: f32 = 76.0;
const AROUND: f32 = 58.0;
const LEAST: f32 = 40.0;
const DARK: f32 = 26.0;
const BRIGHT: f32 = 165.0;
/// How much more red than blue her skin has.
const WARM: f32 = 1.98;
/// So much more light at the most: night stays night.
const MORE: f32 = 12.0;
/// So much of the middle has to be skin.
const SKIN_SHARE: f32 = 1.0 / 16.0;

/// What gives one picture that light.
#[derive(Debug)]
pub struct Grade {
    open: f32,
    her: f32,
    low: f32,
    high: f32,
    tint: [f32; 3],
}

type Seen = Vec<([f32; 3], f32)>;

fn part(list: &mut [(f32, f32)], share: f32) -> f32 {
    list.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut left = list.iter().map(|v| v.1).sum::<f32>() * share;
    let there = list.iter().find(|v| {
        left -= v.1;
        left <= 0.0
    });
    there.or(list.last()).map_or(0.0, |v| v.0)
}

/// Stops away from her: near her nothing changes, further away it is `k` of it.
fn bend(d: f32, low: f32, high: f32) -> f32 {
    const NEAR: f32 = 0.4;
    const FAR: f32 = 2.0;
    let (a, k) = (d.abs(), if d < 0.0 { low } else { high });
    let u = ((a - NEAR) / (FAR - NEAR)).clamp(0.0, 1.0);
    let v = if a <= NEAR {
        a
    } else {
        NEAR + (FAR - NEAR) * (u - (1.0 - k) * (u.powi(3) - u.powi(4) / 2.0)) + k * (a - FAR).max(0.0)
    };
    v.copysign(d)
}

impl Grade {
    /// `middle`: where she is, `all`: the whole picture, both as light in the scene with how many dots have it.
    /// `None` when a picture that is already `saved` looks like that, or shows nothing.
    pub fn of(middle: &Seen, all: &Seen, saved: bool) -> Option<Grade> {
        let total: f32 = middle.iter().map(|s| s.1).sum();
        let mut lights: Vec<(f32, f32)> = all.iter().map(|s| (light(s.0).max(1e-6), s.1)).collect();
        if total <= 0.0 || code(to_film(part(&mut lights, 0.95))) < 2.0 {
            return None;
        }
        let value = |c: f32| from_film(uncode(c));
        let around = (middle.iter().map(|s| light(s.0).max(1e-4).ln() * s.1).sum::<f32>() / total).exp();
        let skin = |open: f32| -> Seen {
            let is = |p: [f32; 3]| {
                let c = shown(p.map(|v| v * open)).map(code);
                is_skin(c) || is_skin([c[0] * 1.12, c[1], c[2] * 0.82].map(|v| v.min(255.0)))
            };
            let list: Seen = middle.iter().filter(|s| is(s.0)).copied().collect();
            if list.iter().map(|s| s.1).sum::<f32>() >= total * SKIN_SHARE { list } else { Vec::new() }
        };
        let level = |list: &Seen| part(&mut list.iter().map(|s| (light(s.0), s.1)).collect::<Vec<_>>(), 0.5);
        let mut open = if saved { 1.0 } else { value(AROUND) / around };
        let mut her = around;
        let mut goal = AROUND;
        for _ in 0..if saved { 1 } else { 3 } {
            let list = skin(open);
            (her, goal) = if list.is_empty() { (around, AROUND) } else { (level(&list), HER) };
            if !saved {
                open = value(goal) / her;
            }
        }
        // Black clothes or a dark skin in front of a dark wall: the rest must not go black for it.
        let wanted = (value(goal) / her).max(value(LEAST) / around).min(MORE);
        let now = code(to_film(her));
        let dark = code(to_film(part(&mut lights, 0.25)));
        let fine = saved
            && ((goal * 0.92..goal * 1.21).contains(&now)
                || ((goal * 0.76..goal).contains(&now) && dark >= 20.0)
                || (0.89..1.12).contains(&wanted));
        open = if fine { 1.0 } else { wanted };
        let (mut low, mut high) = (1.0, 1.0);
        if !fine {
            let far = |lights: &mut Vec<(f32, f32)>, share: f32| (part(lights, share) / her).log2();
            let goal = |c: f32| (value(c) / (her * open)).log2();
            let steps = || (0..=25).map(|i| 1.0 - i as f32 * 0.02);
            let (d, b) = (far(&mut lights, 0.25), far(&mut lights, 0.95));
            low = steps().find(|&k| bend(d, k, 1.0) >= goal(DARK)).unwrap_or(0.5);
            high = steps().find(|&k| bend(b, 1.0, k) <= goal(BRIGHT)).unwrap_or(0.5);
        }
        let mut grade = Grade { open, her, low, high, tint: [1.0; 3] };
        let list = skin(open);
        let sum = list.iter().fold([0.0f32; 3], |a, s| {
            let c = grade.give(s.0).map(code);
            std::array::from_fn(|i| a[i] + c[i] * s.1)
        });
        let warm = if list.is_empty() { 1.0 } else { (WARM * sum[2] / sum[0].max(1.0)).powf(2.2).clamp(1.0, 2.0) };
        if warm >= 1.1 {
            let tint = [warm.powf(0.4), 1.0, warm.powf(-0.6)];
            let k = light(tint);
            grade.tint = tint.map(|v| v / k);
        } else if fine {
            return None;
        }
        Some(grade)
    }

    /// Light in the scene to the picture, 0 to 1.
    pub fn give(&self, scene: [f32; 3]) -> [f32; 3] {
        let y = light(scene).max(1e-7);
        let d = (y / self.her).log2();
        let k = self.open * (bend(d, self.low, self.high) - d).exp2();
        // Only what is lit gets warmer: shadows stay cool.
        static UNLIT: OnceLock<f32> = OnceLock::new();
        let unlit = *UNLIT.get_or_init(|| from_film(uncode(14.0)));
        let lit = ((y * k / unlit).log2() / 2.5).clamp(0.0, 1.0);
        let lit = lit * lit * (3.0 - 2.0 * lit);
        shown(std::array::from_fn(|i| scene[i].max(0.0) * k * (1.0 + (self.tint[i] - 1.0) * lit)))
    }
}

/// The game's pin for the way to a place is drawn over everything, at the upper edge when that is where it
/// goes: it is painted over with what is around it. `rgb`: `w` wide, linear light; `white`: normal white.
pub fn without_pin(rgb: &mut [[f32; 3]], w: usize, white: f32) -> usize {
    let h = rgb.len() / w;
    let pin = |p: [f32; 3]| p[1] > 0.2 * white && p[0] < 0.12 * p[1] && (0.6..0.95).contains(&(p[2] / p[1]));
    let mut seen = vec![false; rgb.len()];
    let mut found = Vec::new();
    for i in 0..rgb.len() {
        if seen[i] || !pin(rgb[i]) {
            continue;
        }
        let (mut todo, mut n) = (vec![i], 0);
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0, 0);
        seen[i] = true;
        while let Some(i) = todo.pop() {
            let (x, y) = (i % w, i / w);
            (x0, y0, x1, y1, n) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y), n + 1);
            let next = [(x > 0, i.wrapping_sub(1)), (x + 1 < w, i + 1), (y > 0, i.wrapping_sub(w)), (y + 1 < h, i + w)];
            for (_, j) in next.into_iter().filter(|n| n.0) {
                if !seen[j] && pin(rgb[j]) {
                    seen[j] = true;
                    todo.push(j);
                }
            }
        }
        // Its size and shape, with the dark hole in it.
        let (pw, ph) = (x1 - x0 + 1, y1.wrapping_sub(y0) + 1);
        let hole = rgb[(y0 + ph * 42 / 100) * w + (x0 + x1) / 2];
        let filled = n as f32 / (pw * ph) as f32;
        if (14..=28).contains(&pw) && (18..=34).contains(&ph) && (0.35..0.75).contains(&filled) && light(hole) < 0.1 * white {
            found.push((x0, y0, x1, y1));
        }
    }
    for &(x0, y0, x1, y1) in &found {
        // With its black edge and the arrow over it.
        let (x0, x1) = (x0.saturating_sub(5).max(1), (x1 + 5).min(w - 2));
        let (y0, y1) = (y0.saturating_sub(20), (y1 + 5).min(h - 2));
        let log = |p: [f32; 3]| p.map(|v| v.max(1e-5).ln());
        let mut a: Vec<[f32; 3]> = (y0..=y1 + 1).flat_map(|y| (x0 - 1..=x1 + 1).map(move |x| y * w + x)).map(|i| log(rgb[i])).collect();
        let (cw, rows) = (x1 - x0 + 3, y1 - y0 + 1);
        for y in 0..rows {
            let (l, r) = (a[y * cw], a[y * cw + cw - 1]);
            for x in 1..cw - 1 {
                let t = x as f32 / (cw - 1) as f32;
                a[y * cw + x] = std::array::from_fn(|c| l[c] + (r[c] - l[c]) * t);
            }
        }
        for _ in 0..300 {
            for y in 0..rows {
                for x in 1..cw - 1 {
                    let i = y * cw + x;
                    let up = if y > 0 { i - cw } else { i };
                    a[i] = std::array::from_fn(|c| (a[up][c] + a[i + cw][c] + a[i - 1][c] + a[i + 1][c]) / 4.0);
                }
            }
        }
        for y in 0..rows {
            for x in 1..cw - 1 {
                rgb[(y0 + y) * w + x0 - 1 + x] = a[y * cw + x].map(f32::exp);
            }
        }
    }
    found.len()
}

#[cfg(test)]
pub const IS_HDR: (usize, &[u8]) = (RVA_IS_HDR, ENTRY_IS_HDR);

#[cfg(test)]
impl Curve {
    /// Light in the scene as this screen shows it, in nits.
    pub fn show(&self, scene: [f32; 3]) -> [f32; 3] {
        let y = light(scene).max(1e-7);
        let k = self.nits(y) / y;
        scene.map(|v| 0.5 * v * k + 0.5 * self.nits(v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_are_the_games_and_lead_back() {
        // What the game's own tables give, two stops apart: nits on a 600 nit screen, and 0 to 255 without HDR.
        let hdr = Curve::new(0.04, 600.0, 50.0);
        for (stop, nits) in [(-4.0f32, 1.15f32), (-2.0, 8.89), (0.0, 50.0), (2.0, 166.5), (4.0, 354.3), (8.0, 582.9)] {
            let scene = 0.18 * stop.exp2();
            assert!((hdr.nits(scene) / nits - 1.0).abs() < 0.02, "{stop}: {}", hdr.nits(scene));
            assert!((hdr.scene(nits) / scene).log2().abs() < 0.05, "{stop}");
        }
        for (stop, v) in [(-3.0f32, 11.0f32), (-1.0, 51.0), (0.0, 89.0), (2.0, 181.0), (5.0, 248.0)] {
            let is = code(to_film(0.18 * stop.exp2()));
            assert!((is - v).abs() < 1.5, "{stop}: {is}");
        }
    }

    #[test]
    fn only_the_pin_is_painted_over() {
        let (w, h) = (120, 100);
        let wall = |i: usize| [0.2, 0.2 + (i % w) as f32 * 0.001, 0.25];
        let mut rgb: Vec<[f32; 3]> = (0..w * h).map(wall).collect();
        // A leaf, and the pin: a disc with a hole over a point.
        (40..70).for_each(|y| (5..30).for_each(|x| rgb[y * w + x] = [0.1, 0.9, 0.2]));
        let leaf = rgb.clone();
        for (y, x) in (18..43usize).flat_map(|y| (60..81usize).map(move |x| (y, x))) {
            let (dx, dy) = (x as f32 - 70.0, y as f32 - 28.0);
            let r = dx.hypot(dy);
            if (r < 10.3 && r > 3.5) || (dy > 0.0 && dy < 15.0 && dx.abs() < (15.0 - dy) * 0.7 && r > 3.5) {
                rgb[y * w + x] = [0.05, 2.4, 1.85];
            } else if r <= 3.5 {
                rgb[y * w + x] = [0.0; 3];
            }
        }
        assert_eq!(without_pin(&mut rgb, w, 3.0), 1);
        assert!((0..w * h).all(|i| (0..3).all(|c| (rgb[i][c] - leaf[i][c]).abs() < 0.05)));
        assert_eq!(without_pin(&mut rgb, w, 3.0), 0);
    }
}
