//! The changing room's screen, laid out like the game's own wardrobe: title and slanted tabs, a thin list
//! with a fading white bar, colours and "Wearing" at the bottom left, buttons at the bottom right. Drawn
//! here into two see-through windows over the game's. They never take the focus or a click.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Condvar, Mutex};
use std::time::Duration;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, PartialEq, Default)]
pub struct Row {
    pub name: String,
    /// She has it on.
    pub on: bool,
    /// 0 to 1.
    pub slider: Option<f32>,
}

#[derive(Clone, PartialEq)]
pub struct Swatch {
    pub name: &'static str,
    pub on: bool,
}

/// As a button: the D-pad, up and down marked (the arrow keys on a keyboard).
pub const DPAD: &str = "\u{1}";

#[derive(Clone, PartialEq)]
pub struct Prompt {
    pub text: String,
    pub pad: &'static str,
    pub key: &'static str,
}

#[derive(Clone, PartialEq, Default)]
pub struct View {
    /// Small and grey over the title.
    pub above: String,
    pub title: String,
    /// Grey behind the title.
    pub beside: String,
    pub tabs: Vec<&'static str>,
    pub tab: usize,
    pub row: usize,
    pub rows: Vec<Row>,
    /// The one garment on show instead of a list, and which of how many it is.
    pub item: String,
    pub count: (usize, usize),
    pub swatches: Vec<Swatch>,
    pub colour: usize,
    pub colour_name: String,
    pub wearing: Option<bool>,
    pub note: String,
    pub prompts: Vec<Prompt>,
    pub pad: bool,
    /// Only this line and the buttons, at the top of the screen: over a card in the Strangers app.
    pub card: String,
}

struct Shared {
    view: Option<View>,
    fresh: bool,
}
static SHARED: Mutex<Shared> = Mutex::new(Shared { view: None, fresh: false });
static WAKE: Condvar = Condvar::new();
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn show(view: View) {
    LAST_MS.store(crate::now_ms(), Ordering::Release);
    let Ok(mut s) = SHARED.lock() else { return };
    if s.view.as_ref() != Some(&view) {
        (s.view, s.fresh) = (Some(view), true);
        WAKE.notify_all();
    }
    if !RUNNING.swap(true, Ordering::AcqRel)
        && std::thread::Builder::new().name("visf-changing-room".into()).spawn(run).is_err()
    {
        RUNNING.store(false, Ordering::Release);
    }
}

pub fn hide() {
    if let Ok(mut s) = SHARED.lock() {
        s.view = None;
        WAKE.notify_all();
    }
}

type Rgb = [f32; 3];
const WHITE: Rgb = [0.96, 0.96, 0.97];
const GREY: Rgb = [0.62, 0.64, 0.69];
const DARK: Rgb = [0.07, 0.07, 0.10];
const NIGHT: Rgb = [0.070, 0.066, 0.150];

const HEAD: windows_sys::core::PCWSTR = windows_sys::w!("Bahnschrift SemiBold Condensed");
const BODY: windows_sys::core::PCWSTR = windows_sys::w!("Segoe UI");

/// Premultiplied BGRA picture, top row first, with the GDI surface the text is drawn on.
struct Canvas {
    w: i32,
    h: i32,
    k: f32,
    px: Vec<[f32; 4]>,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
}

impl Canvas {
    /// Sizes are for a 1440 pixels high screen, `k` makes them this one's.
    fn new(w: f32, h: f32, k: f32) -> Option<Self> {
        let (w, h) = ((w * k) as i32, (h * k).round() as i32);
        let mut info: BITMAPINFO = unsafe { std::mem::zeroed() };
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..unsafe { std::mem::zeroed() }
        };
        let mut bits = std::ptr::null_mut();
        unsafe {
            let dc = CreateCompatibleDC(std::ptr::null_mut());
            let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            if dc.is_null() || bmp.is_null() || bits.is_null() {
                if !dc.is_null() {
                    DeleteDC(dc);
                }
                return None;
            }
            let old = SelectObject(dc, bmp as _);
            Some(Self { w, h, k, px: vec![[0.0; 4]; (w * h) as usize], dc, bmp, old, bits: bits.cast() })
        }
    }

    fn blend(&mut self, x: i32, y: i32, c: Rgb, a: f32) {
        if (0..self.w).contains(&x) && (0..self.h).contains(&y) {
            let p = &mut self.px[(y * self.w + x) as usize];
            for i in 0..3 {
                p[i] = c[i] * a + p[i] * (1.0 - a);
            }
            p[3] = a + p[3] * (1.0 - a);
        }
    }

    /// Every point of the box gets `ink(x, y)`: colour and how much of it.
    fn paint(&mut self, x: f32, y: f32, w: f32, h: f32, ink: impl Fn(f32, f32) -> (Rgb, f32)) {
        let k = self.k;
        for py in ((y * k) as i32).max(0)..(((y + h) * k).ceil() as i32).min(self.h) {
            for px in ((x * k) as i32).max(0)..(((x + w) * k).ceil() as i32).min(self.w) {
                let (c, a) = ink((px as f32 + 0.5) / k, (py as f32 + 0.5) / k);
                if a > 0.0 {
                    self.blend(px, py, c, a.min(1.0));
                }
            }
        }
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Rgb, a: f32) {
        self.paint(x, y, w, h, |_, _| (c, a));
    }

    /// A box leaning to the right by `lean`, its edges smooth.
    fn slanted(&mut self, x: f32, y: f32, w: f32, h: f32, lean: f32, c: Rgb, a: f32) {
        let k = self.k;
        self.paint(x, y, w + lean, h, |px, py| {
            let left = x + lean * (1.0 - (py - y) / h);
            (c, a * (((px - left) * k + 0.5).clamp(0.0, 1.0)).min(((left + w - px) * k + 0.5).clamp(0.0, 1.0)))
        });
    }

    /// A pill or, with `r` half the size, a circle.
    fn round(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb) {
        let k = self.k;
        self.paint(x, y, w, h, |px, py| {
            let dx = ((px - x - w / 2.0).abs() - (w / 2.0 - r)).max(0.0);
            let dy = ((py - y - h / 2.0).abs() - (h / 2.0 - r)).max(0.0);
            (c, ((r - dx.hypot(dy)) * k).clamp(0.0, 1.0))
        });
    }

    /// Dark see-through plate behind the card's bar.
    fn back(&mut self, x: f32, w: f32) {
        let (k, h, r) = (self.k, STRIP.1, 14.0);
        self.paint(x, 0.0, w, h, |px, py| {
            let dx = ((px - x - w / 2.0).abs() - (w / 2.0 - r)).max(0.0);
            let dy = ((py - h / 2.0).abs() - (h / 2.0 - r)).max(0.0);
            (NIGHT, 0.82 * ((r - dx.hypot(dy)) * k).clamp(0.0, 1.0))
        });
    }

    fn line(&mut self, a: (f32, f32), b: (f32, f32), thick: f32, c: Rgb) {
        let k = self.k;
        let (x, y) = (a.0.min(b.0) - thick, a.1.min(b.1) - thick);
        let (w, h) = ((a.0 - b.0).abs() + 2.0 * thick, (a.1 - b.1).abs() + 2.0 * thick);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        self.paint(x, y, w, h, |px, py| {
            let t = (((px - a.0) * dx + (py - a.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
            let d = (px - a.0 - dx * t).hypot(py - a.1 - dy * t);
            (c, ((thick / 2.0 - d) * k + 0.5).clamp(0.0, 1.0))
        });
    }

    /// The white circle with a tick that marks what is on.
    fn tick(&mut self, cx: f32, cy: f32) {
        self.round(cx - 20.0, cy - 20.0, 40.0, 40.0, 20.0, WHITE);
        self.line((cx - 9.0, cy + 1.0), (cx - 3.0, cy + 8.0), 4.0, DARK);
        self.line((cx - 3.0, cy + 8.0), (cx + 10.0, cy - 7.0), 4.0, DARK);
    }

    fn font(&self, face: windows_sys::core::PCWSTR, size: f32) -> HFONT {
        unsafe {
            CreateFontW(
                -(size * self.k).round() as i32, 0, 0, 0, 400, 0, 0, 0,
                DEFAULT_CHARSET as _, OUT_DEFAULT_PRECIS as _, CLIP_DEFAULT_PRECIS as _, ANTIALIASED_QUALITY as _, 0, face,
            )
        }
    }

    fn width(&self, s: &str, face: windows_sys::core::PCWSTR, size: f32) -> f32 {
        let wide: Vec<u16> = s.encode_utf16().collect();
        let mut out = SIZE { cx: 0, cy: 0 };
        unsafe {
            let font = self.font(face, size);
            let before = SelectObject(self.dc, font as _);
            GetTextExtentPoint32W(self.dc, wide.as_ptr(), wide.len() as i32, &mut out);
            SelectObject(self.dc, before);
            DeleteObject(font as _);
        }
        out.cx as f32 / self.k
    }

    /// `y` is the middle of the line. Returns where the words end.
    #[allow(clippy::too_many_arguments)]
    fn text(&mut self, s: &str, face: windows_sys::core::PCWSTR, x: f32, y: f32, w: f32, size: f32, c: Rgb, a: f32) -> f32 {
        if s.is_empty() {
            return x;
        }
        let k = self.k;
        let mut r = RECT {
            left: ((x * k) as i32).clamp(0, self.w),
            top: (((y - size) * k) as i32).clamp(0, self.h),
            right: (((x + w) * k) as i32).clamp(0, self.w),
            bottom: (((y + size) * k) as i32).clamp(0, self.h),
        };
        let area = r;
        let end = x + self.width(s, face, size).min(w);
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let all = std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize);
            for py in area.top..area.bottom {
                all[(py * self.w + area.left) as usize..(py * self.w + area.right) as usize].fill(0);
            }
            let font = self.font(face, size);
            let before = SelectObject(self.dc, font as _);
            SetBkMode(self.dc, TRANSPARENT as _);
            SetTextColor(self.dc, 0x00FF_FFFF);
            DrawTextW(self.dc, wide.as_ptr(), wide.len() as i32, &mut r, DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
            GdiFlush();
            SelectObject(self.dc, before);
            DeleteObject(font as _);
        }
        for py in area.top..area.bottom {
            for px in area.left..area.right {
                let v = unsafe { *self.bits.add((py * self.w + px) as usize) } & 0xFF;
                if v > 0 {
                    self.blend(px, py, c, a * v as f32 / 255.0);
                }
            }
        }
        end
    }

    /// A button: a circle for one letter, a pill for more. Returns its width.
    fn button(&mut self, s: &str, x: f32, y: f32) -> f32 {
        let tw = self.width(s, HEAD, 25.0);
        let w = if s.chars().count() == 1 { 38.0 } else { tw + 22.0 };
        self.round(x, y - 19.0, w, 38.0, if w == 38.0 { 19.0 } else { 9.0 }, WHITE);
        self.text(s, HEAD, x + (w - tw) / 2.0, y, tw + 4.0, 25.0, DARK, 1.0);
        w
    }

    fn pixels(&self) -> Vec<u32> {
        self.px
            .iter()
            .map(|p| {
                let b = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
                b(p[3]) << 24 | b(p[0]) << 16 | b(p[1]) << 8 | b(p[2])
            })
            .collect()
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp as _);
            DeleteDC(self.dc);
        }
    }
}

const ROW_H: f32 = 83.0;
const LIST_Y: f32 = 211.0;
const SHOWN: usize = 8;
const LEFT: f32 = 44.0;
const BAR_W: f32 = 650.0;
/// The two windows: the left part, and the buttons at the bottom right.
const PANEL_W: f32 = 1330.0;
const STRIP: (f32, f32) = (1560.0, 130.0);
/// Middle of the buttons in it.
const STRIP_Y: f32 = 85.0;
/// Not shown again for this long: whoever asked for it is gone.
const STALE_MS: u64 = 1500;
static LAST_MS: AtomicU64 = AtomicU64::new(0);

/// First row on screen, so the chosen one stays near the middle.
fn first_row(row: usize, rows: usize) -> usize {
    row.saturating_sub(SHOWN / 2).min(rows.saturating_sub(SHOWN))
}

/// The square's colour, from the words of its name: the first colour word counts, light and dark shade it.
fn colour_of(name: &str) -> Rgb {
    let mut c = None;
    let mut shade: f32 = 0.0;
    for w in name.split(|ch: char| !ch.is_ascii_alphabetic()).map(str::to_ascii_lowercase) {
        let rgb: u32 = match w.as_str() {
            "black" | "anthracite" => 0x17171A,
            "white" | "platinum" => 0xEDEDEA,
            "gray" | "melange" | "heather" | "slate" | "steel" => 0x85888C,
            "charcoal" | "smoky" => 0x3E4146,
            "silver" | "rhinestone" | "diamond" | "clear" | "glitter" => 0xC3C8CE,
            "gold" | "golden" => 0xCFA044,
            "bronze" => 0x8C6239,
            "red" | "scarlet" => 0xB5202A,
            "ruby" | "burgundy" => 0x6E1428,
            "coral" => 0xF0745F,
            "pink" | "rose" => 0xE58FAE,
            "fuchsia" | "magenta" => 0xD0287F,
            "purple" | "violet" => 0x6B3FA0,
            "lilac" => 0xB79BD6,
            "blue" => 0x2F5FB0,
            "indigo" | "denim" => 0x35466F,
            "navy" | "midnight" => 0x1B2545,
            "cornflower" => 0x6C93DC,
            "cyan" | "aqua" | "aquamarine" | "turquoise" => 0x46C2C4,
            "teal" => 0x1E7776,
            "green" | "forest" => 0x2E7A44,
            "olive" | "moss" | "camo" => 0x5E6338,
            "sage" => 0x9CA98A,
            "mint" => 0xA6DEC2,
            "lime" | "chartreuse" => 0xA9CF3A,
            "yellow" => 0xE8C93A,
            "ocher" => 0xB9812E,
            "orange" => 0xE07B2A,
            "brown" | "walnut" | "leather" | "cinnamon" | "tortoiseshell" => 0x65432D,
            "beige" | "sand" | "sandstone" | "ecru" | "straw" | "leopard" => 0xCDB48D,
            "tan" | "almond" | "taupe" => 0xA68A6C,
            "cream" | "ivory" => 0xEFE6D0,
            "light" | "pale" | "baby" | "icy" | "pastel" | "faded" | "bleach" | "bleached" => {
                shade = 0.35;
                continue;
            }
            "dark" | "deep" => {
                shade = -0.4;
                continue;
            }
            _ => continue,
        };
        c = c.or(Some([16, 8, 0].map(|s| (rgb >> s & 0xFF) as f32 / 255.0)));
    }
    let to: f32 = if shade > 0.0 { 1.0 } else { 0.0 };
    c.unwrap_or([0.42, 0.43, 0.47]).map(|v| v + (to - v) * shade.abs())
}

fn draw(v: &View, c: &mut Canvas) {
    // Night blue at the top left, thinning out to the right and downwards.
    c.paint(0.0, 0.0, PANEL_W, 1440.0, |x, y| {
        let across = 1.0 - ((x - 330.0) / 560.0).clamp(0.0, 1.0);
        let top = (1.0 - x / PANEL_W) * (1.0 - y / 330.0).max(0.0);
        let down = 0.95 - 0.30 * y / 1440.0;
        (NIGHT, (across * across * (3.0 - 2.0 * across) * down).max(0.75 * top))
    });
    let plain = !v.tabs.is_empty();
    if plain {
        let end = c.text(&v.title, HEAD, LEFT, 62.0, 500.0, 48.0, WHITE, 1.0);
        c.text(&v.beside, HEAD, end + 16.0, 62.0, 500.0, 48.0, GREY, 1.0);
        let (prev, next) = if v.pad { ("LB", "RB") } else { ("Q", "E") };
        let mut x = LEFT + c.button(prev, LEFT, 126.0) + 18.0;
        for (i, name) in v.tabs.iter().enumerate() {
            let w = c.width(name, HEAD, 34.0) + 30.0;
            let on = i == v.tab;
            c.slanted(x, 103.0, w, 47.0, 8.0, if on { WHITE } else { [0.75, 0.75, 0.82] }, if on { 1.0 } else { 0.20 });
            c.text(name, HEAD, x + 19.0, 126.0, w, 34.0, if on { DARK } else { WHITE }, 1.0);
            x += w + 5.0;
        }
        c.button(next, x + 22.0, 126.0);
    } else {
        c.text(&format!("{} /", v.above), HEAD, LEFT, 62.0, 700.0, 42.0, GREY, 1.0);
        c.text(&v.title, HEAD, LEFT, 118.0, 900.0, 56.0, WHITE, 1.0);
    }
    let first = first_row(v.row, v.rows.len());
    let more = first + SHOWN < v.rows.len();
    for (n, r) in v.rows.iter().enumerate().skip(first).take(SHOWN) {
        let y = LIST_Y + (n - first) as f32 * ROW_H;
        let mid = y + ROW_H / 2.0;
        let chosen = n == v.row;
        // The last one fades when there is more below, as in the game.
        let a = if more && n == first + SHOWN - 1 && !chosen { 0.45 } else { 1.0 };
        if chosen {
            c.paint(LEFT, y, BAR_W, ROW_H, |x, py| {
                let t = ((x - LEFT) / BAR_W + (py - y) / ROW_H * 0.12 - 0.42).max(0.0) / 0.70;
                (WHITE, 0.97 - 0.62 * t.min(1.0))
            });
        } else {
            c.rect(LEFT, y + ROW_H - 2.0, BAR_W, 2.0, WHITE, 0.20);
        }
        let ink = if chosen { DARK } else { WHITE };
        let room = if r.slider.is_some() { 310.0 } else if r.on { BAR_W - 85.0 } else { BAR_W - 40.0 };
        c.text(&r.name, BODY, LEFT + 22.0, mid, room, 33.0, ink, a);
        if let Some(t) = r.slider {
            let (bx, bw) = (LEFT + 350.0, BAR_W - 380.0);
            let t = t.clamp(0.0, 1.0);
            c.rect(bx, mid - 3.0, bw, 6.0, ink, 0.30);
            c.rect(bx, mid - 3.0, bw * t, 6.0, ink, 1.0);
            c.round(bx + bw * t - 11.0, mid - 11.0, 22.0, 22.0, 11.0, ink);
        } else if r.on {
            c.tick(LEFT + BAR_W - 45.0, mid);
        }
    }
    if v.rows.is_empty() {
        return draw_item(v, c);
    }
    if v.rows.len() > SHOWN {
        let (h, n) = (SHOWN as f32 * ROW_H, v.rows.len() as f32);
        c.rect(LEFT + BAR_W + 16.0, LIST_Y, 7.0, h, WHITE, 0.16);
        c.rect(LEFT + BAR_W + 16.0, LIST_Y + h * first as f32 / n, 7.0, h * SHOWN as f32 / n, WHITE, 0.55);
    }
    let y = LIST_Y + SHOWN.min(v.rows.len()) as f32 * ROW_H + 50.0;
    let end = c.text(&(v.row + 1).min(v.rows.len()).to_string(), BODY, LEFT + 2.0, y, 100.0, 31.0, WHITE, 1.0);
    c.text(&format!("/  {}", v.rows.len()), BODY, end + 16.0, y, 200.0, 31.0, GREY, 1.0);

    draw_foot(v, c);
}

/// One garment: its name, colour and colours above the line, as in the wardrobe.
fn draw_item(v: &View, c: &mut Canvas) {
    if !v.swatches.is_empty() {
        let end = c.text(&v.item, HEAD, LEFT, 1050.0, 900.0, 42.0, WHITE, 1.0);
        c.text(&format!("{} / {}", v.count.0, v.count.1), HEAD, end + 20.0, 1052.0, 200.0, 32.0, GREY, 1.0);
        c.text(&v.colour_name, HEAD, LEFT, 1106.0, 900.0, 36.0, WHITE, 1.0);
        let (size, fit) = (152.0, 6);
        let from = v.colour.saturating_sub(fit / 2).min(v.swatches.len().saturating_sub(fit));
        for (i, s) in v.swatches.iter().enumerate().skip(from).take(fit) {
            let x = LEFT + (i - from) as f32 * (size + 12.0);
            let (edge, a) = if i == v.colour { (5.0, 1.0) } else { (2.0, 0.45) };
            c.rect(x, 1146.0, size, size, WHITE, a);
            c.rect(x + edge, 1146.0 + edge, size - 2.0 * edge, size - 2.0 * edge, colour_of(s.name), 1.0);
            if s.on {
                c.tick(x + size - 28.0, 1146.0 + size - 28.0);
            }
        }
    }
    draw_foot(v, c);
}

fn draw_foot(v: &View, c: &mut Canvas) {
    c.rect(LEFT, 1336.0, BAR_W, 2.0, WHITE, 0.25);
    if !v.note.is_empty() {
        c.text(&v.note, BODY, LEFT + 8.0, 1380.0, 1000.0, 33.0, WHITE, 1.0);
    } else if let Some(on) = v.wearing {
        if on {
            c.tick(LEFT + 20.0, 1380.0);
        }
        c.text(if on { "Wearing" } else { "Not wearing" }, BODY, LEFT + if on { 54.0 } else { 8.0 }, 1380.0, 400.0, 33.0, WHITE, 1.0);
    }
}

/// Width of a button and of its words.
fn prompt_size(p: &Prompt, pad: bool, c: &mut Canvas) -> (f32, f32) {
    let key = if pad { p.pad } else { p.key };
    let kw = if key.chars().count() == 1 { 38.0 } else { c.width(key, HEAD, 25.0) + 22.0 };
    (kw, c.width(&p.text, HEAD, 34.0))
}

fn draw_strip(v: &View, c: &mut Canvas) {
    let mut x = STRIP.0 - 48.0;
    if !v.card.is_empty() {
        let line = c.width(&v.card, BODY, 32.0).min(STRIP.0 - 80.0);
        let buttons: f32 = v.prompts.iter().map(|p| prompt_size(p, v.pad, c)).map(|(k, t)| k + t + 48.0).sum::<f32>() - 34.0;
        let wide = line.max(buttons) + 60.0;
        c.back((STRIP.0 - wide) / 2.0, wide);
        c.text(&v.card, BODY, (STRIP.0 - line) / 2.0, 34.0, line + 8.0, 32.0, WHITE, 1.0);
        x = (STRIP.0 + buttons) / 2.0;
    }
    for p in v.prompts.iter().rev() {
        let key = if v.pad { p.pad } else { p.key };
        let (kw, tw) = prompt_size(p, v.pad, c);
        if key == DPAD {
            for (dx, dy) in [(0.0, -12.0), (0.0, 12.0), (-12.0, 0.0), (12.0, 0.0)] {
                let ink = if dx == 0.0 { WHITE } else { GREY };
                c.round(x - 19.0 + dx - 5.5, STRIP_Y + dy - 5.5, 11.0, 11.0, 3.0, ink);
            }
        } else {
            c.button(key, x - kw, STRIP_Y);
        }
        // A soft shadow keeps the words readable on a bright room.
        c.text(&p.text, HEAD, x - kw - 14.0 - tw + 2.0, STRIP_Y + 2.0, tw + 6.0, 34.0, [0.0; 3], 0.7);
        c.text(&p.text, HEAD, x - kw - 14.0 - tw, STRIP_Y, tw + 6.0, 34.0, WHITE, 1.0);
        x -= kw + 14.0 + tw + 34.0;
    }
}

/// The whole screen over a plain picture.
#[cfg(test)]
pub fn save_bmp(v: &View, w: i32, h: i32, path: &str) {
    let k = h as f32 / 1440.0;
    let (mut c, mut s) = (Canvas::new(PANEL_W, 1440.0, k).unwrap(), Canvas::new(STRIP.0, STRIP.1, k).unwrap());
    let card = !v.card.is_empty();
    if !card {
        draw(v, &mut c);
    }
    draw_strip(v, &mut s);
    let mut px = vec![[0.45f32, 0.38, 0.30]; (w * h) as usize];
    for (c, ox, oy) in [(&c, 0, 0), if card { (&s, (w - s.w) / 2, s.h / 6) } else { (&s, w - s.w, h - s.h) }] {
        for y in 0..c.h {
            for x in 0..c.w {
                let p = c.px[(y * c.w + x) as usize];
                let q = &mut px[((y + oy) * w + x + ox) as usize];
                for i in 0..3 {
                    q[i] = p[i] + q[i] * (1.0 - p[3]);
                }
            }
        }
    }
    let mut out = b"BM".to_vec();
    for n in [54 + w * h * 4, 0, 54, 40, w, -h, 1 | 32 << 16, 0, w * h * 4, 0, 0, 0, 0] {
        out.extend_from_slice(&n.to_le_bytes());
    }
    for p in px {
        out.extend([p[2], p[1], p[0], 1.0].map(|v| (v * 255.0) as u8));
    }
    std::fs::write(path, out).unwrap();
}

fn game_rect() -> Option<(HWND, RECT)> {
    crate::strangers_frame::foreground()?;
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut r: RECT = std::mem::zeroed();
        (GetWindowRect(hwnd, &mut r) != 0 && r.bottom - r.top >= 480).then_some((hwnd, r))
    }
}

fn run() {
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        let class = windows_sys::w!("visf.changing-room");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(DefWindowProcW);
        (wc.hInstance, wc.lpszClassName) = (module, class);
        RegisterClassW(&wc);
        let style = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW;
        let owner = game_rect().map_or(std::ptr::null_mut(), |g| g.0);
        let window = || CreateWindowExW(style, class, class, WS_POPUP, 0, 0, 1, 1, owner, std::ptr::null_mut(), module, std::ptr::null());
        let windows = [window(), window()];
        let mut canvases: Option<[Canvas; 2]> = None;
        let mut at = (0, 0, 0, 0);
        while windows.iter().all(|h| !h.is_null()) {
            let (view, fresh) = {
                let Ok(s) = SHARED.lock() else { break };
                let Ok((mut s, _)) = WAKE.wait_timeout_while(s, Duration::from_millis(100), |s| s.view.is_some() && !s.fresh)
                else {
                    break;
                };
                if crate::now_ms().saturating_sub(LAST_MS.load(Ordering::Acquire)) > STALE_MS {
                    s.view = None;
                }
                let Some(v) = s.view.clone() else { break };
                (v, std::mem::take(&mut s.fresh))
            };
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            let Some((_, r)) = game_rect() else {
                windows.iter().for_each(|&h| {
                    ShowWindow(h, SW_HIDE);
                });
                continue;
            };
            let place = (r.left, r.top, r.right, r.bottom);
            if !fresh && place == at && IsWindowVisible(windows[0]) != 0 {
                continue;
            }
            if canvases.is_none() || place != at {
                let k = (r.bottom - r.top) as f32 / 1440.0;
                canvases = Canvas::new(PANEL_W, 1440.0, k).zip(Canvas::new(STRIP.0, STRIP.1, k)).map(|(a, b)| [a, b]);
            }
            let Some(both) = canvases.as_mut() else { break };
            for (i, c) in both.iter_mut().enumerate() {
                c.px.fill([0.0; 4]);
                let card = !view.card.is_empty();
                match (i, card) {
                    (0, true) => {}
                    (0, false) => draw(&view, c),
                    _ => draw_strip(&view, c),
                }
                let px = c.pixels();
                std::ptr::copy_nonoverlapping(px.as_ptr(), c.bits, px.len());
                let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as _, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as _ };
                let dst = if i == 0 {
                    POINT { x: r.left, y: r.top }
                } else if card {
                    POINT { x: (r.left + r.right - c.w) / 2, y: r.top + c.h / 6 }
                } else { POINT { x: r.right - c.w, y: r.bottom - c.h } };
                let (src, size) = (POINT { x: 0, y: 0 }, SIZE { cx: c.w, cy: c.h });
                UpdateLayeredWindow(windows[i], std::ptr::null_mut(), &dst, &size, c.dc, &src, 0, &blend, ULW_ALPHA);
                ShowWindow(windows[i], SW_SHOWNOACTIVATE);
            }
            at = place;
        }
        for h in windows.into_iter().filter(|h| !h.is_null()) {
            DestroyWindow(h);
        }
    }
    RUNNING.store(false, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chosen_row_is_always_on_screen() {
        for rows in [1, 14, 15, 16, 400] {
            for row in 0..rows {
                let f = first_row(row, rows);
                assert!(f <= row && row < f + SHOWN);
            }
        }
    }
}
