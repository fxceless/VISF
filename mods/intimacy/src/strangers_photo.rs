//! Face photo of a newly met stranger: a short close-up by the game camera, one grab of the game's own
//! window, and the result written as a ready-made phone picture (BC1 512x1024, 64 KB tiles) into a
//! fixed-size slot of `strangers\ttdb_ui.ttpf`.

use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use crate::math::Vec3;
use crate::rva::{entity_bone_world_pos, is_ped_live, local_player_ped};

pub const W: usize = 512;
pub const H: usize = 1024;
const RAW_LEN: usize = W * H / 2;
/// zlib header + five stored blocks + the pixels + Adler-32.
pub const SLOT_LEN: usize = 2 + 5 * 5 + RAW_LEN + 4;

/// The camera holds the close-up this long at most, even if the grab hangs.
const MAX_HOLD_MS: u64 = 1_100;
/// Wait before the grab so frames drawn with the close-up camera have reached the screen.
const SETTLE_MS: u64 = 380;
const FOV: f32 = 45.0;

static PED: AtomicUsize = AtomicUsize::new(0);
static STARTED_MS: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);
/// Slot for the photo in progress: -1 not known yet, -2 not wanted.
static SLOT: AtomicI32 = AtomicI32::new(-1);
static WRITE_LOCK: Mutex<()> = Mutex::new(());

/// Starts the close-up of `ped` and the grab. The photo is kept only once `assign_slot` names its slot.
pub fn start(ped: usize) {
    if ped == 0 || !crate::strangers::pictures_ready() || BUSY.swap(true, Ordering::AcqRel) {
        return;
    }
    SLOT.store(-1, Ordering::Release);
    STARTED_MS.store(crate::now_ms(), Ordering::Release);
    PED.store(ped, Ordering::Release);
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(SETTLE_MS));
        let shot = if crate::game_is_foreground() { grab::portrait() } else { Err("game not in front".into()) };
        PED.store(0, Ordering::Release);
        match shot {
            Ok(rgb) => save_when_assigned(&zlib_stored(&tile(&encode_bc1(&rgb)))),
            Err(e) => tracing::warn!("intimacy/strangers: no photo: {e}"),
        }
        BUSY.store(false, Ordering::Release);
    });
}

fn save_when_assigned(data: &[u8]) {
    for _ in 0..100 {
        match SLOT.load(Ordering::Acquire) {
            -1 => std::thread::sleep(Duration::from_millis(50)),
            s if s >= 0 => {
                let _g = WRITE_LOCK.lock();
                match crate::strangers::write_slot(s as usize, data) {
                    Ok(()) => tracing::info!("intimacy/strangers: photo saved in slot {s}"),
                    Err(e) => tracing::warn!("intimacy/strangers: photo for slot {s} not saved: {e}"),
                }
                return;
            }
            _ => return,
        }
    }
}

pub fn assign_slot(slot: Option<usize>) {
    if BUSY.load(Ordering::Acquire) {
        SLOT.store(slot.map_or(-2, |s| s as i32), Ordering::Release);
    }
}

/// `(position, look-at, fov)` while a photo is being taken.
pub fn camera() -> Option<(Vec3, Vec3, f32)> {
    let ped = PED.load(Ordering::Acquire);
    if ped == 0 {
        return None;
    }
    if crate::now_ms().saturating_sub(STARTED_MS.load(Ordering::Acquire)) > MAX_HOLD_MS || !is_ped_live(ped) {
        PED.store(0, Ordering::Release);
        return None;
    }
    let head_tag = crate::math::joaat32("SKEL_Head");
    let head = entity_bone_world_pos(ped, head_tag)?;
    let jason = entity_bone_world_pos(local_player_ped()?, head_tag)?;
    let (pos, at) = frame_body(head, jason)?;
    Some((pos, at, FOV))
}

/// How far from her the camera stands so head to feet fit the 1:2 crop (80 % of the screen height).
const BODY_DIST: f32 = 3.3;
/// The camera swings this far off the line to Jason, so he isn't standing in the picture.
const SIDE_ANGLE: f32 = 0.75;

/// Whole-body photo: she faces him, the camera stands a bit to his side, level with her middle.
fn frame_body(head: Vec3, viewer: Vec3) -> Option<(Vec3, Vec3)> {
    let flat = Vec3::new(viewer.x - head.x, viewer.y - head.y, 0.0);
    let d = flat.len_sq().sqrt();
    if !(0.3..=8.0).contains(&d) {
        return None;
    }
    let dir = flat.scale(1.0 / d).rotate_z(SIDE_ANGLE);
    // From the top of her head down to her feet, about 1.8 m; the centre is a little below her chest.
    let centre = head.add(Vec3::new(0.0, 0.0, -0.78));
    Some((centre.add(dir.scale(BODY_DIST)).add(Vec3::new(0.0, 0.0, 0.25)), centre))
}

// ---------------------------------------------------------------------------------------------------
// Picture encoding
// ---------------------------------------------------------------------------------------------------

fn to565(c: [f32; 3]) -> u16 {
    let q = |v: f32, m: f32| (v.clamp(0.0, 255.0) * m / 255.0 + 0.5) as u16;
    (q(c[0], 31.0) << 11) | (q(c[1], 63.0) << 5) | q(c[2], 31.0)
}

fn from565(v: u16) -> [f32; 3] {
    [(v >> 11) as f32 * 255.0 / 31.0, ((v >> 5) & 63) as f32 * 255.0 / 63.0, (v & 31) as f32 * 255.0 / 31.0]
}

fn encode_block(px: &[[f32; 3]; 16]) -> [u8; 8] {
    let mut mean = [0.0f32; 3];
    for p in px {
        for c in 0..3 {
            mean[c] += p[c] / 16.0;
        }
    }
    // Main colour direction of the block (a few power iterations on its covariance).
    let mut cov = [[0.0f32; 3]; 3];
    for p in px {
        for a in 0..3 {
            for b in 0..3 {
                cov[a][b] += (p[a] - mean[a]) * (p[b] - mean[b]);
            }
        }
    }
    let mut axis = [0.6f32, 0.6, 0.5];
    // Start from the strongest row, so a direction at right angles to the first guess is still found.
    if let Some(row) = cov.iter().max_by(|a, b| dot(a, a).total_cmp(&dot(b, b)))
        && dot(row, row) > 1e-3
    {
        axis = *row;
    }
    for _ in 0..6 {
        let n = [dot(&cov[0], &axis), dot(&cov[1], &axis), dot(&cov[2], &axis)];
        let len = dot(&n, &n).sqrt();
        if len < 1e-3 {
            break;
        }
        axis = n.map(|v| v / len);
    }
    let len = dot(&axis, &axis).sqrt();
    axis = axis.map(|v| v / len);
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for p in px {
        let t = dot(&[p[0] - mean[0], p[1] - mean[1], p[2] - mean[2]], &axis);
        lo = lo.min(t);
        hi = hi.max(t);
    }
    let inset = (hi - lo) / 32.0;
    let at = |t: f32| [mean[0] + axis[0] * t, mean[1] + axis[1] * t, mean[2] + axis[2] * t];
    let (mut c0, mut c1) = (to565(at(hi - inset)), to565(at(lo + inset)));
    if c0 < c1 {
        std::mem::swap(&mut c0, &mut c1);
    }
    let mut bits = 0u32;
    if c0 != c1 {
        let (a, b) = (from565(c0), from565(c1));
        let mix = |t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
        let pal = [a, b, mix(1.0 / 3.0), mix(2.0 / 3.0)];
        for (i, p) in px.iter().enumerate() {
            let err = |q: &[f32; 3]| (0..3).map(|c| (p[c] - q[c]) * (p[c] - q[c])).sum::<f32>();
            let best = (0..4).min_by(|&x, &y| err(&pal[x]).total_cmp(&err(&pal[y]))).unwrap_or(0);
            bits |= (best as u32) << (2 * i);
        }
    }
    let mut out = [0u8; 8];
    out[..2].copy_from_slice(&c0.to_le_bytes());
    out[2..4].copy_from_slice(&c1.to_le_bytes());
    out[4..].copy_from_slice(&bits.to_le_bytes());
    out
}

fn dot(a: &[f32; 3], b: &[f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// `rgb`: `W * H` 8-bit pixels. Returns BC1 blocks row by row.
fn encode_bc1(rgb: &[[u8; 3]]) -> Vec<u8> {
    let mut out = Vec::with_capacity(RAW_LEN);
    for by in 0..H / 4 {
        for bx in 0..W / 4 {
            let mut px = [[0.0f32; 3]; 16];
            for (i, p) in px.iter_mut().enumerate() {
                *p = rgb[(by * 4 + i / 4) * W + bx * 4 + i % 4].map(f32::from);
            }
            out.extend_from_slice(&encode_block(&px));
        }
    }
    out
}

/// Byte offset of block `(x, y)` in the phone's tiled layout (confirmed on the shipped portraits).
fn tiled_offset(x: usize, y: usize) -> usize {
    let bit = |v: usize, from: usize, to: usize| ((v >> from) & 1) << to;
    let micro = bit(x, 0, 3) | bit(y, 0, 4) | bit(x, 1, 5) | bit(x, 2, 6) | bit(y, 1, 7);
    let upper = bit(y, 2, 8)
        | bit(x, 3, 9)
        | bit(y, 3, 10)
        | bit(x, 4, 11)
        | bit(y, 4, 12)
        | bit(x, 5, 13)
        | bit(y, 5, 14)
        | bit(x, 6, 15);
    (y / 64) * 65536 + (micro | upper)
}

fn tile(blocks: &[u8]) -> Vec<u8> {
    let mut out = vec![0u8; RAW_LEN];
    for y in 0..H / 4 {
        for x in 0..W / 4 {
            let (s, d) = ((y * (W / 4) + x) * 8, tiled_offset(x, y));
            out[d..d + 8].copy_from_slice(&blocks[s..s + 8]);
        }
    }
    out
}

/// zlib stream with uncompressed blocks, so every photo has exactly the size of its slot.
fn zlib_stored(data: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(SLOT_LEN);
    out.extend_from_slice(&[0x78, 0x01]);
    let n = data.chunks(65535).count();
    for (i, c) in data.chunks(65535).enumerate() {
        out.push((i + 1 == n) as u8);
        out.extend_from_slice(&(c.len() as u16).to_le_bytes());
        out.extend_from_slice(&(!(c.len() as u16)).to_le_bytes());
        out.extend_from_slice(c);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for c in data.chunks(5552) {
        for &v in c {
            a += v as u32;
            b += a;
        }
        a %= 65521;
        b %= 65521;
    }
    out.extend_from_slice(&((b << 16) | a).to_be_bytes());
    out
}

/// Linear light to 8-bit. `white` is normal white in the source; the exposure follows the picture only
/// a little way from there, so a night shot stays a night shot.
fn develop(lin: &[[f32; 3]], white: f32) -> Vec<[u8; 3]> {
    let mut l: Vec<f32> =
        lin.iter().step_by(7).map(|p| dot(p, &[0.2126, 0.7152, 0.0722])).filter(|v| v.is_finite()).collect();
    l.sort_by(f32::total_cmp);
    let p90 = l.get(l.len() * 9 / 10).copied().unwrap_or(1.0).max(1e-4);
    let gain = (0.55 / p90).clamp(0.6 / white, 2.2 / white);
    lin.iter()
        .map(|p| {
            p.map(|c| {
                let v = if c.is_finite() { (c * gain).max(0.0) } else { 0.0 };
                // Straight up to 0.7, then roll off so bright spots don't turn into flat patches.
                let v = if v > 0.7 { 0.7 + 0.3 * (1.0 - (-(v - 0.7) / 0.3).exp()) } else { v };
                let s = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
                (s * 255.0 + 0.5) as u8
            })
        })
        .collect()
}

/// Cuts the middle 1:2 portrait (80 % of the height, so corner HUD and subtitles stay out) and
/// resizes it with area averaging. `px(x, y)` reads the source in linear light.
fn crop_portrait(w: usize, h: usize, px: impl Fn(usize, usize) -> [f32; 3]) -> Vec<[f32; 3]> {
    const N: usize = 3;
    let ch = (h as f32 * 0.8).min(w as f32 * 2.0);
    let cw = ch * 0.5;
    let (x0, y0) = ((w as f32 - cw) * 0.5, (h as f32 - ch) * 0.5);
    let (sx, sy) = (cw / W as f32, ch / H as f32);
    let mut out = Vec::with_capacity(W * H);
    for y in 0..H {
        for x in 0..W {
            let mut s = [0.0f32; 3];
            for j in 0..N {
                for i in 0..N {
                    let fx = (x0 + (x as f32 + (i as f32 + 0.5) / N as f32) * sx - 0.5).max(0.0);
                    let fy = (y0 + (y as f32 + (j as f32 + 0.5) / N as f32) * sy - 0.5).max(0.0);
                    let (ix, iy) = ((fx as usize).min(w - 1), (fy as usize).min(h - 1));
                    let (jx, jy) = ((ix + 1).min(w - 1), (iy + 1).min(h - 1));
                    let (tx, ty) = ((fx - ix as f32).clamp(0.0, 1.0), (fy - iy as f32).clamp(0.0, 1.0));
                    let (a, b, c, d) = (px(ix, iy), px(jx, iy), px(ix, jy), px(jx, jy));
                    for k in 0..3 {
                        s[k] += (a[k] * (1.0 - tx) + b[k] * tx) * (1.0 - ty) + (c[k] * (1.0 - tx) + d[k] * tx) * ty;
                    }
                }
            }
            out.push(s.map(|v| v / (N * N) as f32));
        }
    }
    out
}

/// Overwrites one slot in place. The file's time stamp is kept: the runner's cache keys on it.
pub fn write_slot_file(path: &Path, offset: u64, data: &[u8]) -> std::io::Result<()> {
    use std::io::{Error, ErrorKind, Read, Seek, SeekFrom, Write};
    use std::os::windows::fs::OpenOptionsExt;
    if data.len() != SLOT_LEN {
        return Err(Error::new(ErrorKind::InvalidInput, "wrong photo size"));
    }
    let mut f = std::fs::OpenOptions::new().read(true).write(true).share_mode(7).open(path)?;
    let meta = f.metadata()?;
    let times = std::fs::FileTimes::new().set_modified(meta.modified()?);
    let mut head = [0u8; 7];
    f.seek(SeekFrom::Start(offset))?;
    f.read_exact(&mut head)?;
    if head != [0x78, 0x01, 0x00, 0xFF, 0xFF, 0x00, 0x00] || offset + data.len() as u64 > meta.len() {
        return Err(Error::new(ErrorKind::InvalidData, "not a photo slot"));
    }
    f.seek(SeekFrom::Start(offset))?;
    f.write_all(data)?;
    f.set_times(times)
}

mod grab {
    use windows::Win32::Foundation::{HMODULE, POINT, RECT};
    use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_UNKNOWN;
    use windows::Win32::Graphics::Direct3D11::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::Win32::Graphics::Gdi::ClientToScreen;
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext};
    use windows::Win32::UI::WindowsAndMessaging::{GetClientRect, GetForegroundWindow};
    use windows::core::Interface;

    /// Grabs the game's window once and returns the finished `W * H` portrait.
    pub fn portrait() -> Result<Vec<[u8; 3]>, String> {
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let hwnd = GetForegroundWindow();
            let mut rc = RECT::default();
            GetClientRect(hwnd, &mut rc).map_err(|e| format!("window size: {e}"))?;
            let mut at = POINT { x: 0, y: 0 };
            let _ = ClientToScreen(hwnd, &mut at);
            region(RECT { left: at.x, top: at.y, right: at.x + rc.right, bottom: at.y + rc.bottom })
        }
    }

    fn why(what: &'static str) -> impl Fn(windows::core::Error) -> String {
        move |e| format!("{what}: {e}")
    }

    pub unsafe fn region(want: RECT) -> Result<Vec<[u8; 3]>, String> {
        unsafe {
            // Without this Windows refuses the float format on an HDR screen. Only this thread changes.
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mid = ((want.left + want.right) / 2, (want.top + want.bottom) / 2);
            let factory: IDXGIFactory1 = CreateDXGIFactory1().map_err(why("factory"))?;
            let mut a = 0;
            while let Ok(adapter) = factory.EnumAdapters1(a) {
                a += 1;
                let mut o = 0;
                while let Ok(output) = adapter.EnumOutputs(o) {
                    o += 1;
                    let d = output.GetDesc().map_err(why("screen"))?.DesktopCoordinates;
                    if mid.0 >= d.left && mid.0 < d.right && mid.1 >= d.top && mid.1 < d.bottom {
                        return screen(&adapter, &output, d, want);
                    }
                }
            }
            Err("screen of the game not found".into())
        }
    }

    unsafe fn screen(
        adapter: &IDXGIAdapter1,
        output: &IDXGIOutput,
        d: RECT,
        want: RECT,
    ) -> Result<Vec<[u8; 3]>, String> {
        unsafe {
            let (mut dev, mut ctx) = (None, None);
            D3D11CreateDevice(
                adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut dev),
                None,
                Some(&mut ctx),
            )
            .map_err(why("device"))?;
            let (Some(dev), Some(ctx)) = (dev, ctx) else { return Err("device: none".into()) };
            let formats = [DXGI_FORMAT_R16G16B16A16_FLOAT, DXGI_FORMAT_B8G8R8A8_UNORM];
            // The float format needs a DPI-aware process; the plain call is the way out when it's refused.
            let dup = output
                .cast::<IDXGIOutput5>()
                .and_then(|o5| o5.DuplicateOutput1(&dev, 0, &formats))
                .or_else(|e| {
                    tracing::warn!("intimacy/strangers: HDR grab refused ({e}), using the plain one");
                    #[cfg(test)]
                    eprintln!("HDR grab refused: {e}");
                    output.cast::<IDXGIOutput1>().and_then(|o1| o1.DuplicateOutput(&dev))
                })
                .map_err(why("screen grab"))?;
            for _ in 0..8 {
                let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
                let mut res: Option<IDXGIResource> = None;
                if let Err(err) = dup.AcquireNextFrame(120, &mut info, &mut res) {
                    if err.code() == DXGI_ERROR_WAIT_TIMEOUT {
                        continue;
                    }
                    return Err(format!("frame: {err}"));
                }
                // The first frame can carry only the mouse pointer.
                let Some(res) = res.filter(|_| info.LastPresentTime != 0) else {
                    let _ = dup.ReleaseFrame();
                    continue;
                };
                let tex: ID3D11Texture2D = res.cast().map_err(why("frame"))?;
                let mut td = D3D11_TEXTURE2D_DESC::default();
                tex.GetDesc(&mut td);
                tracing::info!("intimacy/strangers: grabbed {}x{} format {}", td.Width, td.Height, td.Format.0);
                #[cfg(test)]
                eprintln!("format {}", td.Format.0);
                td.Usage = D3D11_USAGE_STAGING;
                td.BindFlags = 0;
                td.MiscFlags = 0;
                td.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
                let mut staging = None;
                dev.CreateTexture2D(&td, None, Some(&mut staging)).map_err(why("copy"))?;
                let Some(staging) = staging else { return Err("copy: none".into()) };
                ctx.CopyResource(&staging, &tex);
                let mut m = D3D11_MAPPED_SUBRESOURCE::default();
                ctx.Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut m)).map_err(why("read"))?;
                let _ = dup.ReleaseFrame();
                let x0 = (want.left - d.left).max(0) as usize;
                let y0 = (want.top - d.top).max(0) as usize;
                let x1 = ((want.right - d.left).max(0) as usize).min(td.Width as usize);
                let y1 = ((want.bottom - d.top).max(0) as usize).min(td.Height as usize);
                let (base, pitch) = (m.pData as *const u8, m.RowPitch as usize);
                let out = if x1 < x0 + 200 || y1 < y0 + 200 {
                    Err("game window too small".to_string())
                } else if td.Format == DXGI_FORMAT_R16G16B16A16_FLOAT {
                    Ok(super::crop_portrait(x1 - x0, y1 - y0, |x, y| {
                        let p = base.add((y + y0) * pitch + (x + x0) * 8) as *const [u16; 3];
                        p.read_unaligned().map(half)
                    }))
                } else if td.Format == DXGI_FORMAT_B8G8R8A8_UNORM {
                    Ok(super::crop_portrait(x1 - x0, y1 - y0, |x, y| {
                        let p = (base.add((y + y0) * pitch + (x + x0) * 4) as *const [u8; 3]).read_unaligned();
                        [p[2], p[1], p[0]].map(|v| (v as f32 / 255.0).powf(2.2))
                    }))
                } else {
                    Err(format!("picture format {}", td.Format.0))
                };
                ctx.Unmap(&staging, 0);
                // HDR desktops count 1.0 as 80 nits; games put normal white at roughly 300.
                let white = if td.Format == DXGI_FORMAT_R16G16B16A16_FLOAT { 3.75 } else { 1.0 };
                return out.map(|lin| super::develop(&lin, white));
            }
            Err("no new frame".into())
        }
    }

    pub fn half(v: u16) -> f32 {
        let (e, m) = (((v >> 10) & 31) as u32, (v & 1023) as u32);
        let mag = match e {
            0 => m as f32 * 2f32.powi(-24),
            31 => f32::INFINITY,
            _ => f32::from_bits(((e + 112) << 23) | (m << 13)),
        };
        if v >> 15 != 0 { -mag } else { mag }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiled_layout_uses_every_block_once() {
        let mut seen = vec![false; RAW_LEN / 8];
        for y in 0..H / 4 {
            for x in 0..W / 4 {
                let o = tiled_offset(x, y);
                assert_eq!(o % 8, 0);
                assert!(!std::mem::replace(&mut seen[o / 8], true));
            }
        }
    }

    #[test]
    fn photo_stream_always_fits_its_slot() {
        assert_eq!(zlib_stored(&vec![7u8; RAW_LEN]).len(), SLOT_LEN);
        assert_eq!(SLOT_LEN, 262_175);
    }

    #[test]
    fn blocks_keep_their_colours() {
        let mut px = [[200.0, 40.0, 30.0]; 16];
        px[8..].fill([20.0, 60.0, 180.0]);
        let b = encode_block(&px);
        let (c0, c1) = (u16::from_le_bytes([b[0], b[1]]), u16::from_le_bytes([b[2], b[3]]));
        assert!(c0 > c1, "four-colour mode");
        let idx = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
        for (i, want) in [(0usize, px[0]), (15, px[15])] {
            let got = from565(if (idx >> (2 * i)) & 3 == 0 { c0 } else { c1 });
            assert!((0..3).all(|c| (got[c] - want[c]).abs() < 14.0), "{got:?} vs {want:?}");
        }
    }

    #[test]
    fn half_floats_decode() {
        assert_eq!([0x3C00, 0xC000, 0x0000, 0x3555].map(grab::half), [1.0, -2.0, 0.0, 0.333_251_95]);
    }

    #[test]
    fn whole_body_fits_and_jason_is_out_of_the_way() {
        let (her, him) = (Vec3::new(0.0, 0.0, 1.6), Vec3::new(0.0, 1.5, 1.8));
        let (pos, at) = frame_body(her, him).unwrap();
        // Head (+0.15) to feet (-1.65 from the head bone) inside the crop: 80 % of a 45 degree view.
        let half = (pos.sub(at).len_sq().sqrt()) * (22.5f32.to_radians().tan() * 0.8);
        assert!(at.z + half > her.z + 0.15 && at.z - half < her.z - 1.65, "half height {half}");
        // In front of her, and well to the side of where Jason stands.
        assert!(pos.y > 1.5);
        let side = (pos.x * 1.5 - 0.0) / pos.sub(at).len_sq().sqrt();
        assert!(side.abs() > 0.5, "camera off Jason's line ({side})");
        assert!(frame_body(her, her).is_none());
    }

    #[test]
    fn exposure_keeps_dark_scenes_dark() {
        let mid = |v: f32, white: f32| develop(&vec![[v; 3]; 700], white)[0][0];
        assert!(mid(0.04, 3.75) < 60, "night stays dark");
        assert!((150..220).contains(&mid(1.9, 3.75)), "daylight in HDR");
        assert!((150..220).contains(&mid(0.5, 1.0)), "daylight in SDR");
    }

    /// Run by hand with `STRANGERS_TEST_FILE` (a copy of the picture file) and `STRANGERS_TEST_AT`
    /// (slot offset): grabs the main screen and writes it into that slot.
    #[test]
    #[ignore]
    fn grab_screen_by_hand() {
        let screen = windows::Win32::Foundation::RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        let rgb = unsafe { grab::region(screen) }.expect("grab");
        let at = std::env::var("STRANGERS_TEST_AT").unwrap().parse().unwrap();
        let file = std::env::var("STRANGERS_TEST_FILE").unwrap();
        write_slot_file(Path::new(&file), at, &zlib_stored(&tile(&encode_bc1(&rgb)))).unwrap();
    }
}
