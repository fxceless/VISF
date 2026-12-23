//! Standalone universal DLL bundle (`bbc_mods.dll`) for **VISF (VI Sex Framework — WIP)** + Mod Settings.
//!
//! Loaded automatically by `xinput1_4.dll` right before the title's entry point executes — works
//! unmodified across LARP v1.2.2+ (NVIDIA and AMD) without ever recompiling or replacing `larp.exe`.

pub(crate) mod larp_loader;
mod self_bootstrap;

use std::fs::OpenOptions;
use std::path::PathBuf;
use std::sync::Once;
use std::sync::atomic::AtomicUsize;

static INIT_ONCE: Once = Once::new();

fn detour_bridge(
    target: usize,
    entry: &[u8],
    rip_rel: &[usize],
    hook: usize,
    original: &AtomicUsize,
) -> Result<(), String> {
    // SAFETY: called before the title starts executing.
    unsafe { larp_loader::detour(target, entry, rip_rel, hook, original) }
}

fn call_sites_bridge(
    target: usize,
    entry: &[u8],
    sites: &[usize],
    hook: usize,
    direct: Option<&AtomicUsize>,
) -> Result<(), String> {
    // SAFETY: called before the title starts executing.
    unsafe { larp_loader::call_sites(target, entry, sites, hook, direct) }
}

fn unlock_tail_bridge(target: usize, lock: usize, hook: usize, original: &AtomicUsize) -> Result<(), String> {
    // SAFETY: called before the title starts executing.
    unsafe { larp_loader::unlock_tail(target, lock, hook, original) }
}

fn init_logging() {
    let log_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(PathBuf::from))
        .map(|d| {
            if d.file_name().is_some_and(|n| n.eq_ignore_ascii_case("bin")) {
                d.parent().map(PathBuf::from).unwrap_or(d)
            } else {
                d
            }
        })
        .unwrap_or_else(|| PathBuf::from("."))
        .join("logs");
    let _ = std::fs::create_dir_all(&log_dir);
    let log_path = log_dir.join("visf.log");
    if let Ok(file) = OpenOptions::new().create(true).write(true).truncate(true).open(&log_path) {
        let _ = tracing_subscriber::fmt()
            .with_ansi(false)
            .with_target(false)
            .with_writer(std::sync::Mutex::new(file))
            .try_init();
    }
}

/// Entry point called by `xinput1_4.dll` on the title main thread right before the title starts.
#[unsafe(no_mangle)]
pub extern "C" fn bbc_mod_init(base: usize, tls_index: u32) {
    INIT_ONCE.call_once(|| {
        init_logging();
        tracing::info!(
            "VISF (VI Sex Framework) v{} initializing (base={base:#x}, tls_index={tls_index})",
            env!("CARGO_PKG_VERSION")
        );
        bbc_mods::host::set_detour(detour_bridge);
        bbc_mods::host::set_quiet_hooks(call_sites_bridge, unlock_tail_bridge);
        bbc_mods::host::set_title_tls_index(tls_index);
        intimacy::install(base);
        bbc_mods::pause_entries::install(base);
        tracing::info!("VISF: initialized cleanly");
    });
}

#[cfg(test)]
mod whole_game_tests {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc};

    /// Installs everything over a copy of the real 1.0.2.1 executable and checks what other mods
    /// compare. `GAME_EXE=...\\game_scarlett_master.exe cargo test -- --ignored whole_game`;
    /// `DUMP_TEXT=file` keeps the hooked code.
    #[test]
    #[ignore = "needs the game's executable (GAME_EXE)"]
    fn whole_game_install_leaves_shared_entries_stock() {
        let file = std::fs::read(std::env::var("GAME_EXE").expect("GAME_EXE")).unwrap();
        let u16_at = |o: usize| u16::from_le_bytes(file[o..o + 2].try_into().unwrap()) as usize;
        let u32_at = |o: usize| u32::from_le_bytes(file[o..o + 4].try_into().unwrap()) as usize;
        let pe = u32_at(0x3C);
        let size = u32_at(pe + 24 + 56);
        let table = pe + 24 + u16_at(pe + 20);
        let image = unsafe { VirtualAlloc(std::ptr::null(), size, MEM_COMMIT | MEM_RESERVE, PAGE_EXECUTE_READWRITE) };
        assert!(!image.is_null());
        let put = |rva: usize, bytes: &[u8]| {
            assert!(rva + bytes.len() <= size);
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), (image as *mut u8).add(rva), bytes.len()) };
        };
        put(0, &file[..0x400]);
        let mut text = (0, 0);
        for i in 0..u16_at(pe + 6) {
            let h = table + i * 40;
            let (len, rva, at) = (u32_at(h + 16).min(u32_at(h + 8)), u32_at(h + 12), u32_at(h + 20));
            put(rva, &file[at..at + len]);
            if file[h..].starts_with(b".text") {
                text = (rva, len);
            }
        }
        let code = |rva: usize, len: usize| unsafe { std::slice::from_raw_parts((image as *const u8).add(rva), len) };
        let shared = [0x04D9_DAB0usize, 0x0277_8520, 0x04DA_4DB0, 0x04DA_5740];
        let before: Vec<Vec<u8>> = shared.iter().map(|&r| code(r, 18).to_vec()).collect();

        super::bbc_mod_init(image as usize, u32::MAX);

        if let Ok(to) = std::env::var("DUMP_TEXT") {
            std::fs::write(to, code(text.0, text.1)).unwrap();
        }
        for (&rva, was) in shared.iter().zip(&before) {
            assert_eq!(code(rva, 18), &was[..], "+{rva:#x} was changed");
        }
        assert_eq!(code(0x04D9_DAB0 + 0x12, 1), [0xE9], "the release hook is in place");
    }
}
