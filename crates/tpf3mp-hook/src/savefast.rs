//! Faster saves, after silver2127's Big Maps for TPF2 (tpf2-bigmap,
//! `save_fast`; docs/BIGMAPS.md, "Saving").
//!
//! TF3 compresses a save with zstd at level 3 through a 128-byte stream
//! buffer. On a big map that is most of a save's time: a 45 km world's
//! 438 MB save took 7.7 s. Two sequences of the save writer's
//! `PushCompressor` are rewritten in place (profiles/…/hooks.toml, "Faster
//! saves"): the level becomes 1 and the buffer 64 KiB on older builds.
//! Build 40464 inlines the allocation, so it uses 4064 bytes, safely below
//! the 4096-byte threshold for a different deallocator. On TPF2 that made
//! compression 2.79 times faster for files about 9% larger. A save is still
//! a standard zstd frame of the same bytes, so every game loads it, with or
//! without the hook; loading is not touched (`PushDecompressor` keeps
//! reading the level constant, which stays 3).
//!
//! A room never compares save files: it judges the lanes' digests
//! (docs/PROTOCOL.md, "Saving"), so games with and without this agree.
//! Each rewrite checks the site's bytes first and installs alone; a build
//! where either is not exactly as expected keeps the game's own.
//!
//! On by default since the measurement on Steam Windows 40425: periodic
//! room saves of the same 150 MB world took 4.4-4.6 s with it against
//! 7.2-7.4 s without (6.1-7.1 s in a later baseline), for files about 6.5%
//! larger (investigation/PERFORMANCE_EXPERIMENTS_2026-10-28.md). Every
//! player of a room saves at the same step and stands still while it
//! does, so this is the longest freeze a room has.

#![allow(unsafe_code)]

#[cfg(tpf3mp_native_savefast)]
use tpf3mp_hookcore::detour::Rewrite;

#[cfg(all(tpf3mp_native_savefast, not(tpf3mp_inline_compressor)))]
use crate::build_data::native::savefast::BUFFER_64K_BYTES as BUFFER_FAST_BYTES;
#[cfg(tpf3mp_inline_compressor)]
use crate::build_data::native::savefast::BUFFER_FAST_BYTES;
#[cfg(tpf3mp_native_savefast)]
pub use crate::build_data::native::savefast::{
    BUFFER_BYTES, BUFFER_SIZE, LEVEL_LOAD, LEVEL_LOAD_BYTES, LEVEL_ONE_BYTES,
};

/// On unless switched off: unset or `1`/`on`/`true`/`yes` rewrites both
/// sites; `0`/`off`/`false`/`no` keeps the game's level and buffer. Any
/// other value also keeps the game's (an unrecognized setting is never
/// read as consent to patch).
pub const ENV: &str = "TPF3MP_HOOK_SAVE_FAST";

fn enabled(value: Option<&str>) -> bool {
    match value.map(|value| value.trim().to_ascii_lowercase()) {
        None => true,
        Some(value) => matches!(value.as_str(), "1" | "on" | "true" | "yes"),
    }
}

/// Rewrites both sites the profile resolved, where their bytes are the
/// expected ones, and says what it did.
///
/// # Safety
///
/// `at` gives addresses in this process's image; nothing saves yet (the
/// hook installs before the game's first frame).
pub unsafe fn install(at: &dyn Fn(&str) -> Result<usize, String>) -> String {
    let setting = std::env::var(ENV).ok();
    // SAFETY: forwarded from this function's caller.
    unsafe { install_with_setting(setting.as_deref(), at) }
}

unsafe fn install_with_setting(
    setting: Option<&str>,
    at: &dyn Fn(&str) -> Result<usize, String>,
) -> String {
    if !enabled(setting) {
        return format!("faster saves: off ({ENV} says so; unset or 1 enables them)");
    }

    #[cfg(not(tpf3mp_native_savefast))]
    {
        let _ = at;
        "faster saves: unavailable for this build (no verified save targets; the game's own)"
            .to_owned()
    }

    #[cfg(tpf3mp_native_savefast)]
    {
        let rewrite = |name: &str, expected: &[u8], replacement: &[u8]| {
            at(name).and_then(|address| {
                // SAFETY: the caller's; Rewrite checks the bytes before writing.
                unsafe { Rewrite::install(address as *mut u8, expected, replacement) }
                    .map_err(|error| error.to_string())
            })
        };
        let level = rewrite(LEVEL_LOAD, &LEVEL_LOAD_BYTES, &LEVEL_ONE_BYTES);
        let buffer = rewrite(BUFFER_SIZE, &BUFFER_BYTES, &BUFFER_FAST_BYTES);
        let level = match level {
            Ok(patch) => {
                // Keep it for the process lifetime. ManuallyDrop works on
                // unsupported architectures too, where Rewrite has no Drop.
                let _kept = std::mem::ManuallyDrop::new(patch);
                "zstd level 1".to_owned()
            }
            Err(why) => format!("the game's zstd level ({why})"),
        };
        let buffer = match buffer {
            Ok(patch) => {
                // Keep it for the process lifetime. ManuallyDrop works on
                // unsupported architectures too, where Rewrite has no Drop.
                let _kept = std::mem::ManuallyDrop::new(patch);
                if cfg!(tpf3mp_inline_compressor) {
                    "a 4064-byte buffer".to_owned()
                } else {
                    "a 64 KiB buffer".to_owned()
                }
            }
            Err(why) => format!("the game's 128-byte buffer ({why})"),
        };
        format!("faster saves: {level}, {buffer} ({ENV}=0 keeps the game's)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_rewrites_are_on_by_default_and_explicit_disable_still_wins() {
        assert!(enabled(None), "unset rewrites both sites (the default)");
        for value in ["0", "off", "false", "no", "", "unknown", "2", "  "] {
            assert!(!enabled(Some(value)), "{value} must disable the rewrite");
        }
        for value in ["1", "on", "true", "yes"] {
            assert!(enabled(Some(value)), "{value} must explicitly enable it");
        }
        assert!(
            enabled(Some(" YES ")),
            "explicit values are trimmed and folded"
        );
    }

    #[test]
    fn install_logs_the_switch_when_disabled_without_resolving_sites() {
        // SAFETY: no site is resolved or changed on the disabled path.
        let line = unsafe {
            install_with_setting(Some("0"), &|name| Err(format!("unexpected lookup: {name}")))
        };
        assert_eq!(
            line,
            "faster saves: off (TPF3MP_HOOK_SAVE_FAST says so; unset or 1 enables them)"
        );
    }

    #[cfg(tpf3mp_inline_compressor)]
    #[test]
    fn each_rewrite_changes_both_copies_and_nothing_else() {
        let mut expected = LEVEL_LOAD_BYTES;
        for offset in [6, 80] {
            assert_eq!(expected[offset..offset + 4], 3u32.to_le_bytes());
            expected[offset..offset + 4].copy_from_slice(&1u32.to_le_bytes());
        }
        assert_eq!(expected, LEVEL_ONE_BYTES);
        let mut expected = BUFFER_BYTES;
        for offset in [1, 38] {
            assert_eq!(expected[offset..offset + 4], 128u32.to_le_bytes());
            expected[offset..offset + 4].copy_from_slice(&4064u32.to_le_bytes());
        }
        assert_eq!(expected, BUFFER_FAST_BYTES);
    }

    #[cfg(all(tpf3mp_native_savefast, not(tpf3mp_inline_compressor)))]
    #[test]
    fn the_rewrites_keep_each_instruction_whole() {
        use crate::build_data::native::savefast::BUFFER_64K_BYTES;
        // mov eax,imm32; nop in place of mov eax,[rip+disp32].
        assert_eq!(LEVEL_LOAD_BYTES[..2], [0x8B, 0x05]);
        assert_eq!(LEVEL_ONE_BYTES, [0xB8, 1, 0, 0, 0, 0x90]);
        // mov r8d,imm32, its immediate 0x80 then 0x10000.
        assert_eq!(BUFFER_BYTES[..2], BUFFER_64K_BYTES[..2]);
        assert_eq!(
            u32::from_le_bytes(BUFFER_BYTES[2..].try_into().unwrap()),
            0x80
        );
        assert_eq!(
            u32::from_le_bytes(BUFFER_64K_BYTES[2..].try_into().unwrap()),
            0x1_0000
        );
    }

    #[cfg(tpf3mp_native_savefast)]
    #[test]
    fn missing_sites_leave_the_game_its_own() {
        // Unset (the default) and an explicit 1 both try the sites.
        for setting in [None, Some("1")] {
            // SAFETY: both lookups fail, so no address is written.
            let line = unsafe {
                install_with_setting(setting, &|name| Err(format!("{name} is not in this build")))
            };
            assert!(line.contains("the game's zstd level"), "{line}");
            assert!(line.contains("the game's 128-byte buffer"), "{line}");
        }
    }

    #[cfg(not(tpf3mp_native_savefast))]
    #[test]
    fn unsupported_build_reports_unavailable_without_resolving_sites() {
        // SAFETY: the unsupported build path must return before looking up
        // either site, so this resolver panics if the guard regresses.
        for setting in [None, Some("1")] {
            let line = unsafe {
                install_with_setting(setting, &|name| panic!("unexpected lookup: {name}"))
            };
            assert_eq!(
                line,
                "faster saves: unavailable for this build (no verified save targets; the game's own)"
            );
        }
    }

    #[cfg(tpf3mp_native_savefast)]
    #[test]
    fn the_profile_names_both_sites_with_the_bytes_rewritten() {
        let profile =
            tpf3mp_hookcore::profile::Profile::from_toml(crate::build_data::native::PROFILE_TOML)
                .unwrap();
        for (name, bytes) in [
            (LEVEL_LOAD, &LEVEL_LOAD_BYTES[..]),
            (BUFFER_SIZE, &BUFFER_BYTES[..]),
        ] {
            let target = profile
                .targets
                .iter()
                .find(|target| target.name == name)
                .unwrap_or_else(|| panic!("{name} is in the profile"));
            assert!(!target.required, "{name} is optional");
            assert_eq!(&target.prologue[..], bytes, "{name}");
        }
    }
}
