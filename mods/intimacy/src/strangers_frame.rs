//! A single Windows Graphics Capture item for the foreground title window.
//! The item never follows focus. There is no display capture or alternate pixel source.
use crate::strangers_photo::{H, W};
use std::time::{Duration, Instant};
use windows::{
    Graphics::{
        Capture::{Direct3D11CaptureFramePool, GraphicsCaptureItem, GraphicsCaptureSession},
        DirectX::{Direct3D11::IDirect3DDevice, DirectXPixelFormat},
    },
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{Common::{DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT}, IDXGIDevice},
        },
        System::WinRT::{
            Direct3D11::{CreateDirect3D11DeviceFromDXGIDevice, IDirect3DDxgiInterfaceAccess},
            Graphics::Capture::IGraphicsCaptureItemInterop,
            RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize,
        },
    },
    core::{Interface, factory},
};
use windows_sys::Win32::{System::Threading::GetCurrentProcessId, UI::WindowsAndMessaging::*};

#[derive(Clone, Copy, PartialEq)]
pub struct GameWindow {
    handle: usize,
    thread: u32,
}

// LARP 1.2.5 stores the subclass procedure in a private map. The title
// registers an ANSI class. Its original class procedure still belongs to
// the mapped game even after the runner subclasses the window.
fn title_proc(address: usize, base: usize) -> bool {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_IMAGE, MEMORY_BASIC_INFORMATION, VirtualQuery};
    let mut mem = MEMORY_BASIC_INFORMATION::default();
    base != 0
        && address != 0
        && unsafe { VirtualQuery(address as _, &mut mem, size_of::<MEMORY_BASIC_INFORMATION>()) } != 0
        && mem.State == MEM_COMMIT
        && mem.Type == MEM_IMAGE
        && mem.AllocationBase as usize == base
}

pub fn foreground() -> Option<GameWindow> {
    // VODKA tags the title window with larp.wndproc. A runner-created
    // presentation window, when used instead, has class "larp".
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid = 0;
        let thread = GetWindowThreadProcessId(hwnd, &mut pid);
        if hwnd.is_null()
            || thread == 0
            || pid != GetCurrentProcessId()
            || GetAncestor(hwnd, GA_ROOT) != hwnd
            || IsWindowVisible(hwnd) == 0
            || IsIconic(hwnd) != 0
        {
            return None;
        }
        let mut name = [0u16; 64];
        let n = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32);
        let host = n == 4 && name[..4].iter().copied().eq("larp".encode_utf16());
        let prop = GetPropW(hwnd, windows_sys::w!("larp.wndproc"));
        if !host && prop.is_null() && !title_proc(GetClassLongPtrA(hwnd, GCLP_WNDPROC), crate::rva::base()) {
            return None;
        }
        Some(GameWindow {
            handle: hwnd as usize,
            thread,
        })
    }
}

struct Apartment;
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}

pub fn crop(width: u32, height: u32) -> Option<D3D11_BOX> {
    if !(320..=16384).contains(&width) || !(320..=16384).contains(&height) {
        return None;
    }
    let w = (height * 2 / 5).min(width);
    let left = (width - w) / 2;
    let top = (height - 2 * w) / 2;
    Some(D3D11_BOX {
        left,
        top,
        front: 0,
        right: left + w,
        bottom: top + 2 * w,
        back: 1,
    })
}

fn to_linear(v: u8) -> f32 {
    let v = v as f32 / 255.0;
    if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
}

fn from_linear(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let v = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
    (v * 255.0 + 0.5) as u8
}

/// A 16-bit float. What isn't a number, or is less than nothing (a colour the screen can't show), is 0.
fn half(b: [u8; 2]) -> f32 {
    let v = u16::from_le_bytes(b);
    let (exp, part) = ((v >> 10 & 31) as i32, (v & 1023) as f32 / 1024.0);
    match exp {
        _ if v >> 15 == 1 => 0.0,
        0 => part * 2f32.powi(-14),
        31 => 0.0,
        _ => (1.0 + part) * 2f32.powi(exp - 15),
    }
}

/// How bright the middle of a picture should be, and her skin at the most, as light: like in one with soft
/// evening light, the look of all of them. From `KNEE` on light is squeezed in below white.
const MIDDLE: f32 = 0.050;
const SKIN: f32 = 0.052;
const KNEE: f32 = 0.45;
/// A dark picture only goes this part of the way, and gets this many times the light at the most.
const NIGHT: f32 = 0.55;
const FLASH: f32 = 6.0;

fn light(p: [f32; 3]) -> f32 {
    0.2126 * p[0] + 0.7152 * p[1] + 0.0722 * p[2]
}

/// With HDR on 1 is 80 nits, and normal white is as bright as the player has set it in Windows. Without it is 1.
fn white(handle: usize) -> f32 {
    use windows_sys::Win32::{Devices::Display::*, Graphics::Gdi::*};
    let level = || unsafe {
        let mut screen: MONITORINFOEXW = std::mem::zeroed();
        screen.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(handle as _, MONITOR_DEFAULTTONEAREST), (&raw mut screen).cast()) == 0 {
            return None;
        }
        let (mut n, mut m) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut n, &mut m) != 0 {
            return None;
        }
        let mut paths: Vec<DISPLAYCONFIG_PATH_INFO> = vec![std::mem::zeroed(); n as usize];
        let mut modes: Vec<DISPLAYCONFIG_MODE_INFO> = vec![std::mem::zeroed(); m as usize];
        let none = std::ptr::null_mut();
        if QueryDisplayConfig(QDC_ONLY_ACTIVE_PATHS, &mut n, paths.as_mut_ptr(), &mut m, modes.as_mut_ptr(), none) != 0 {
            return None;
        }
        paths.iter().take(n as usize).find_map(|p| {
            let mut name: DISPLAYCONFIG_SOURCE_DEVICE_NAME = std::mem::zeroed();
            name.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                size: size_of_val(&name) as u32,
                adapterId: p.sourceInfo.adapterId,
                id: p.sourceInfo.id,
            };
            if DisplayConfigGetDeviceInfo(&mut name.header) != 0 || name.viewGdiDeviceName != screen.szDevice {
                return None;
            }
            let mut level: DISPLAYCONFIG_SDR_WHITE_LEVEL = std::mem::zeroed();
            level.header = DISPLAYCONFIG_DEVICE_INFO_HEADER {
                r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SDR_WHITE_LEVEL,
                size: size_of_val(&level) as u32,
                adapterId: p.targetInfo.adapterId,
                id: p.targetInfo.id,
            };
            (DisplayConfigGetDeviceInfo(&mut level.header) == 0).then_some(level.SDRWhiteLevel as f32 / 1000.0)
        })
    };
    level().unwrap_or(1.0).clamp(1.0, 12.5)
}

/// Like a camera: the more light there is on her, the less of it is let in. With HDR the sun is many times
/// brighter than white, and would all be cut off at white without this. When it is dark there is a flash,
/// strongest on her and weaker towards the edges. `white`: the light that is normal white.
fn expose(rgb: &[[f32; 3]], white: f32) -> Vec<[u8; 3]> {
    let middle: Vec<[f32; 3]> = (H / 8..H * 7 / 8)
        .flat_map(|y| (W / 4..W * 3 / 4).map(move |x| rgb[y * W + x].map(|v| v / white)))
        .collect();
    let is = (middle.iter().map(|&p| light(p).max(0.0005).ln()).sum::<f32>() / middle.len() as f32).exp();
    let mut open = if is > MIDDLE { MIDDLE / is } else { (MIDDLE / is).powf(NIGHT).min(FLASH) };
    // Next to black clothes she would get too much light: her skin says how much is enough.
    let mut skin: Vec<f32> = middle
        .iter()
        .filter(|p| crate::strangers_photo::is_skin(p.map(|v| from_linear(v * open) as f32)))
        .map(|&p| light(p))
        .collect();
    let on_her = skin.len() * 12 >= middle.len();
    if on_her {
        skin.sort_by(f32::total_cmp);
        open = open.min((SKIN / skin[skin.len() / 2].max(0.0005)).max(if is > MIDDLE { 0.0 } else { 1.0 }));
    }
    tracing::info!(
        "intimacy/strangers: photo light: white {white:.2}, middle {is:.3}, skin {}, let in {open:.3}",
        if on_her { format!("{:.3}", skin[skin.len() / 2]) } else { "-".into() }
    );
    let edge = |i: usize| {
        let (x, y) = ((i % W) as f32 / W as f32 * 2.0 - 1.0, (i / W) as f32 / H as f32 * 2.0 - 1.0);
        if open > 1.0 { 1.0 + (open - 1.0) * (1.0 - 0.6 * (x * x + y * y).min(1.0)) } else { open }
    };
    (0..)
        .zip(rgb)
        .map(|(i, p)| {
            let open = edge(i) / white;
            let p = p.map(|v| v * open);
            let top = p[0].max(p[1]).max(p[2]);
            if top <= KNEE {
                return p.map(from_linear);
            }
            // The same factor for all three keeps the colour; only very bright light turns white.
            let to = KNEE + (1.0 - KNEE) * (1.0 - (-(top - KNEE) / (1.0 - KNEE)).exp());
            let pale = ((top - 1.0) / 6.0).clamp(0.0, 0.8);
            p.map(|v| from_linear(v / top * to * (1.0 - pale) + to * pale))
        })
        .collect()
}

/// `src`: 8 bits a colour (blue first), or 16-bit floats (`wide`). Gives linear light, 1 is white.
fn sample(src: &[u8], pitch: usize, w: usize, h: usize, wide: bool) -> Option<Vec<[f32; 3]>> {
    let size = if wide { 8 } else { 4 };
    if w == 0 || h != 2 * w || pitch < w * size || pitch.checked_mul(h)? > src.len() {
        return None;
    }
    let src: Vec<[f32; 3]> = (0..w * h)
        .map(|i| {
            let p = i / w * pitch + i % w * size;
            std::array::from_fn(|c| {
                if wide { half([src[p + c * 2], src[p + c * 2 + 1]]) } else { to_linear(src[p + 2 - c]) }
            })
        })
        .collect();
    // Every source pixel counts by how much of it falls into the target pixel (blends when enlarging):
    // picking single pixels made edges and hair jagged.
    let (cols, rows) = (spans(w, W), spans(h, H));
    let mut out = Vec::with_capacity(W * H);
    for row in &rows {
        for col in &cols {
            let mut sum = [0.0f32; 3];
            for &(y, wy) in row {
                for &(x, wx) in col {
                    for c in 0..3 {
                        sum[c] += src[y * w + x][c] * wx * wy;
                    }
                }
            }
            out.push(sum);
        }
    }
    // A protected or blank surface must not replace a good portrait.
    out.iter().any(|p| p.iter().any(|&v| from_linear(v) > 8)).then_some(out)
}

/// For each of `to` pixels: the source pixels it is made of and their share.
fn spans(from: usize, to: usize) -> Vec<Vec<(usize, f32)>> {
    let step = from as f32 / to as f32;
    let reach = step.max(1.0);
    (0..to)
        .map(|i| {
            let mid = (i as f32 + 0.5) * step;
            let first = (mid - reach).floor().max(0.0) as usize;
            let last = ((mid + reach).ceil() as usize).min(from);
            let mut v: Vec<(usize, f32)> = (first..last)
                .map(|x| (x, 1.0 - (x as f32 + 0.5 - mid).abs() / reach))
                .filter(|p| p.1 > 0.0)
                .collect();
            let total: f32 = v.iter().map(|p| p.1).sum();
            v.iter_mut().for_each(|p| p.1 /= total);
            v
        })
        .collect()
}

/// Runs on a fresh mod worker. Close the session before encoding or writing anything.
pub fn capture(target: GameWindow) -> Option<Vec<[u8; 3]>> {
    let there = || foreground() == Some(target);
    // With HDR only the float picture has all the light.
    shoot(target.handle, there, DirectXPixelFormat::R16G16B16A16Float)
        .or_else(|| shoot(target.handle, there, DirectXPixelFormat::B8G8R8A8UIntNormalized))
        .map(|rgb| expose(&rgb, white(target.handle)))
}

fn shoot(handle: usize, there: impl Fn() -> bool, format: DirectXPixelFormat) -> Option<Vec<[f32; 3]>> {
    if !there() {
        return None;
    }
    // Windows unloads its capture part when nobody uses it any more, and the next photo would call into nothing.
    static STAY: std::sync::Once = std::sync::Once::new();
    STAY.call_once(|| {
        let mut cookie = std::ptr::null_mut();
        unsafe { windows_sys::Win32::System::Com::CoIncrementMTAUsage(&mut cookie) };
    });
    unsafe { RoInitialize(RO_INIT_MULTITHREADED).ok()? };
    let _apartment = Apartment;
    if !GraphicsCaptureSession::IsSupported().ok()? {
        return None;
    }
    let interop: IGraphicsCaptureItemInterop = factory::<GraphicsCaptureItem, _>().ok()?;
    if !there() {
        return None;
    }
    let item: GraphicsCaptureItem = unsafe { interop.CreateForWindow(HWND(handle as _)).ok()? };
    if !there() {
        return None;
    }
    let size = item.Size().ok()?;
    crop(size.Width as u32, size.Height as u32)?;
    let (mut device, mut context) = (None, None);
    unsafe {
        D3D11CreateDevice(
            None,
            D3D_DRIVER_TYPE_HARDWARE,
            HMODULE::default(),
            D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            None,
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
        .ok()?
    };
    let (device, context) = (device?, context?);
    let dxgi: IDXGIDevice = device.cast().ok()?;
    let winrt: IDirect3DDevice = unsafe { CreateDirect3D11DeviceFromDXGIDevice(&dxgi).ok()?.cast().ok()? };
    let pool = Direct3D11CaptureFramePool::CreateFreeThreaded(&winrt, format, 1, size).ok()?;
    let session = pool.CreateCaptureSession(&item).ok()?;
    let result = (|| {
        let _ = session.SetIsCursorCaptureEnabled(false);
        let _ = session.SetIncludeSecondaryWindows(false);
        if !there() {
            return None;
        }
        session.StartCapture().ok()?;
        let start = Instant::now();
        let frame = loop {
            if !there() || start.elapsed() > Duration::from_millis(650) {
                return None;
            }
            if let Ok(frame) = pool.TryGetNextFrame() {
                break frame;
            }
            std::thread::sleep(Duration::from_millis(6));
        };
        if frame.ContentSize().ok()? != size || !there() {
            return None;
        }
        let access: IDirect3DDxgiInterfaceAccess = frame.Surface().ok()?.cast().ok()?;
        let tex: ID3D11Texture2D = unsafe { access.GetInterface().ok()? };
        let pixels = read_crop(&device, &context, &tex, size.Width as u32, size.Height as u32);
        let _ = frame.Close();
        pixels
    })();
    let _ = session.Close();
    let _ = pool.Close();
    if !there() {
        return None;
    }
    result
}

fn read_crop(
    device: &ID3D11Device,
    context: &ID3D11DeviceContext,
    tex: &ID3D11Texture2D,
    width: u32,
    height: u32,
) -> Option<Vec<[f32; 3]>> {
    let region = crop(width, height)?;
    let mut desc = D3D11_TEXTURE2D_DESC::default();
    unsafe { tex.GetDesc(&mut desc) };
    let wide = desc.Format == DXGI_FORMAT_R16G16B16A16_FLOAT;
    if !(wide || desc.Format == DXGI_FORMAT_B8G8R8A8_UNORM)
        || desc.Width != width
        || desc.Height != height
        || desc.SampleDesc.Count != 1
    {
        return None;
    }
    desc.Width = region.right - region.left;
    desc.Height = region.bottom - region.top;
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.MiscFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
    let mut stage = None;
    unsafe { device.CreateTexture2D(&desc, None, Some(&mut stage)).ok()? };
    let stage = stage?;
    let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
    // Only the portrait crop reaches CPU memory. The staging texture is
    // owned by this worker and remains mapped for the duration of sample().
    unsafe {
        context.CopySubresourceRegion(&stage, 0, 0, 0, 0, tex, 0, Some(&region));
        context.Map(&stage, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).ok()?;
    }
    let pitch = mapped.RowPitch as usize;
    let (w, h) = (desc.Width as usize, desc.Height as usize);
    let pixels = if mapped.pData.is_null() || pitch > 131072 || pitch < w * 4 {
        None
    } else {
        let src = unsafe { std::slice::from_raw_parts(mapped.pData.cast::<u8>(), pitch * h) };
        sample(src, pitch, w, h, wide)
    };
    unsafe { context.Unmap(&stage, 0) };
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn class_procedure_must_belong_to_the_mapped_title() {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        let image = unsafe { GetModuleHandleW(std::ptr::null()) } as usize;
        let own = title_proc as *const () as usize;
        assert!(title_proc(own, image));
        assert!(!title_proc(own, 0));
        assert!(!title_proc(0, image));
        assert!(!title_proc(
            own,
            unsafe { GetModuleHandleW(windows_sys::w!("kernel32.dll")) } as usize
        ));
        assert!(!title_proc(std::ptr::addr_of!(image) as usize, image));
    }
    // Exercise the real copy, readback and resample path with a known D3D
    // surface. WARP needs no interactive desktop or foreground window.
    #[test]
    #[ignore = "requires the Windows D3D11 software driver"]
    fn readback_excludes_every_pixel_outside_the_portrait() {
        use windows::Win32::Graphics::Direct3D::D3D_DRIVER_TYPE_WARP;
        let (mut device, mut context) = (None, None);
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_WARP,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )
            .unwrap();
        }
        let (device, context) = (device.unwrap(), context.unwrap());
        let mut desc = D3D11_TEXTURE2D_DESC {
            Width: 640,
            Height: 400,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            ..Default::default()
        };
        desc.SampleDesc.Count = 1;
        let mut data = vec![[0u8, 0, 255, 255]; 640 * 400];
        for y in 40..360 {
            data[y * 640 + 240..y * 640 + 400].fill(if y < 200 { [0, 255, 0, 255] } else { [255, 0, 0, 255] });
        }
        let initial = D3D11_SUBRESOURCE_DATA {
            pSysMem: data.as_ptr().cast(),
            SysMemPitch: 640 * 4,
            SysMemSlicePitch: 0,
        };
        let mut texture = None;
        unsafe {
            device
                .CreateTexture2D(&desc, Some(&initial), Some(&mut texture))
                .unwrap()
        };
        let texture = texture.unwrap();
        assert!(read_crop(&device, &context, &texture, 641, 400).is_none());
        let rgb = read_crop(&device, &context, &texture, 640, 400).unwrap();
        let rgb: Vec<[u8; 3]> = rgb.into_iter().map(|p| p.map(from_linear)).collect();
        assert_eq!(rgb.len(), W * H);
        // Not a trace of the red around it; only the seam in the middle blends.
        assert!(rgb.iter().all(|p| p[0] == 0));
        assert!(rgb[..W * (H / 2 - 4)].iter().all(|&p| p == [0, 255, 0]));
        assert!(rgb[W * (H / 2 + 4)..].iter().all(|&p| p == [0, 0, 255]));
    }

    #[test]
    fn only_centered_portrait_region_is_read() {
        let b = crop(2560, 1440).unwrap();
        assert_eq!((b.left, b.top, b.right, b.bottom), (992, 144, 1568, 1296));
        assert!(crop(1, 20).is_none());
        assert!(crop(320, u32::MAX).is_none());
    }
    #[test]
    fn pitch_order_and_blank_frames() {
        let mut src = vec![0u8; 24];
        assert!(sample(&src, 12, 1, 2, false).is_none());
        src[..4].copy_from_slice(&[4, 45, 77, 255]);
        src[12..16].copy_from_slice(&[199, 5, 9, 255]);
        let out = sample(&src, 12, 1, 2, false).unwrap();
        let out: Vec<[u8; 3]> = out.into_iter().map(|p| p.map(from_linear)).collect();
        assert_eq!(out[0], [77, 45, 4]);
        assert_eq!(out[W * H - 1], [9, 5, 199]);
        assert!(sample(&src[..16], 12, 1, 2, false).is_none());
        // The same in floats, where light can be brighter than white.
        let mut src = [0u8; 16];
        src[..6].copy_from_slice(&[0x00, 0x44, 0x00, 0x38, 0x00, 0xBC]);
        assert_eq!(sample(&src, 8, 1, 2, true).unwrap()[0], [4.0, 0.5, 0.0]);
    }

    #[test]
    fn sun_is_not_cut_off_and_night_stays_night() {
        // Her on the left, her hair, and light sand on the right. 1 is normal white.
        let scene = |k: f32| -> Vec<[f32; 3]> {
            let of = |x: usize| {
                if x < W / 2 { [0.40, 0.24, 0.16] } else if x < W * 5 / 8 { [0.03, 0.02, 0.02] } else { [0.9, 0.85, 0.8] }
            };
            (0..W * H).map(|i| of(i % W).map(|v| v * k)).collect()
        };
        let row = W * (H / 2);
        let parts = |v: &[[u8; 3]]| [v[row + W * 3 / 8], v[row + W * 9 / 16], v[row + W * 11 / 16]];
        let luma = |p: [u8; 3]| 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
        let [skin, hair, sand] = parts(&expose(&scene(4.0), 1.0));
        assert!((50.0..75.0).contains(&luma(skin)) && skin[0] > skin[1] && skin[1] > skin[2], "{skin:?}");
        assert!(luma(hair) < 25.0 && luma(sand) > luma(skin) + 30.0 && luma(sand) < 200.0, "{hair:?} {sand:?}");
        // The same picture on a screen where white is three times as bright.
        let [again, ..] = parts(&expose(&scene(12.0), 3.0));
        assert!((0..3).all(|c| again[c].abs_diff(skin[c]) < 2), "{again:?} {skin:?}");
        // At night there is a flash, but it stays darker than by day, and black stays black.
        let before = scene(0.02);
        let [dark, dark_hair, _] = parts(&expose(&before, 1.0));
        assert!(luma(dark) > luma(before[row + W * 3 / 8].map(from_linear)) + 8.0 && luma(dark) < luma(skin), "{dark:?}");
        assert!(luma(dark_hair) < 12.0, "{dark_hair:?}");
        assert_eq!(expose(&vec![[0.0; 3]; W * H], 1.0)[row], [0, 0, 0]);
    }

    /// `VISF_WINDOW`: a window to take a picture of, nothing is changed in it. Goes to `VISF_PANEL_OUT`.
    #[test]
    #[ignore = "needs a window"]
    fn shoot_a_window() {
        let window = std::env::var("VISF_WINDOW").unwrap().parse().unwrap();
        let out = std::env::var("VISF_PANEL_OUT").unwrap();
        let old = shoot(window, || true, DirectXPixelFormat::B8G8R8A8UIntNormalized).unwrap();
        let new = shoot(window, || true, DirectXPixelFormat::R16G16B16A16Float).unwrap();
        let most = |v: &[[f32; 3]]| v.iter().map(|p| light(*p)).fold(0.0, f32::max);
        println!("white {}, most light: 8 bit {}, float {}", white(window), most(&old), most(&new));
        let raw: Vec<u8> = new.iter().flatten().flat_map(|v| v.to_le_bytes()).collect();
        std::fs::write(format!("{out}/light.f32"), raw).unwrap();
        let old = crate::strangers_photo::print(old.into_iter().map(|p| p.map(from_linear)).collect());
        let new = crate::strangers_photo::print(expose(&new, white(window)));
        let list = [("00", old.clone()), ("01", new.clone())];
        for (n, v) in list {
            std::fs::write(format!("{out}/portrait-{n}.bc1"), v).unwrap();
        }
    }
}
