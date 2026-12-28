//! Keep the wildlife influence grids consistent with the animal move
//! notifier. See investigation/AI_NETWORKS_1.7.0.md for the two-game
//! reproduction. A byte count of zero could wrap to 255 on removal,
//! changing the next gull's target and eventually vehicle traffic.

#![allow(unsafe_code)]
#![cfg_attr(not(all(windows, target_arch = "x86_64")), allow(dead_code))]

use crate::build_data::native::wildlife as native;
use crate::image::Readable;
use std::sync::atomic::{AtomicU64, Ordering};
use tpf3mp_hookcore::detour::{SavedRegs, Splice};
use tpf3mp_hookcore::profile::ResolvedProfile;

/// # Safety
/// Called once on the verified executable before any world is loaded.
pub(crate) unsafe fn install(resolved: &ResolvedProfile) -> Result<&'static str, String> {
    let site = resolved
        .get(native::SITE)
        .ok_or("wildlife grid: missing rectangle site")?
        .address;
    crate::persons::check_context(site, native::CONTEXT, &crate::persons::read_code)
        .map_err(|why| format!("wildlife grid: {why}"))?;
    // SAFETY: the profile and live context bind this stack frame and
    // register layout. The single LEA has no interior branch targets.
    // The callback never unwinds. Retain the splice for the process.
    let splice = unsafe {
        Splice::install(
            site as usize as *mut u8,
            native::EXPECTED,
            native::EXPECTED.len(),
            align_grid,
        )
    }
    .map_err(|why| format!("wildlife grid: {why}"))?;
    let _kept = std::mem::ManuallyDrop::new(splice);
    Ok("wildlife grid: aligned cell bounds enabled")
}

const SCALE: f32 = 64.0;

/// The move notifier compares floor(centre / 64) in f32. Its grid
/// handler instead floors each of (centre +/- 64) / 64. Near a change
/// of exponent the addition can round up to a cell boundary and add
/// or lose a whole row. No notification follows until the centre
/// changes cells again. A removal then visits different neighbours.
///
/// Use the very same f32 midpoint as the notifier. Only touch a rounded
/// endpoint if the immediately preceding float gives the required cell.
/// Check the native calculation on both axes before returning any change.
fn consistent(bounds: [f32; 6], rect: [f32; 4]) -> Option<[f32; 4]> {
    let mut result = rect;
    for axis in 0..2 {
        let a = bounds[axis];
        let b = bounds[axis + 3];
        let centre = (a + b) * 0.5;
        if !centre.is_finite() || a > b {
            return None;
        }
        let cell = (centre / SCALE).floor();
        for (i, side) in [(axis, -1.0), (axis + 2, 1.0)] {
            let at = rect[i];
            if (centre + side * SCALE).to_bits() != at.to_bits() {
                return None;
            }
            let target = cell + side;
            if (at / SCALE).floor() != target {
                let below = at.next_down();
                if (below / SCALE).floor() != target {
                    return None;
                }
                result[i] = below;
            }
        }
    }
    (rect != result).then_some(result)
}

/// Read the live volume and the temporary rectangle at the pinned
/// instruction. Other collision handlers may have different radii.
fn correction(regs: &SavedRegs, rect_at: u64) -> Option<[f32; 4]> {
    let mut memory = Readable::new();
    let rect = memory.read::<[f32; 4]>(rect_at)?;
    // A rounded-up endpoint can change cells only at an exact boundary.
    if !rect.iter().any(|v| (v / SCALE).fract() == 0.0) {
        return None;
    }
    if memory.read::<f32>(regs.rsi.checked_add(native::SCALE)?)? != SCALE {
        return None;
    }
    let owner = memory.read::<u64>(regs.rsi.checked_add(native::OWNER)?)?;
    let grids = memory.read::<[u64; 2]>(owner.checked_add(native::WILDLIFE_GRIDS)?)?;
    if !grids.contains(&regs.rsi) {
        return None;
    }
    let bounds = memory.read::<[f32; 6]>(regs.r14)?;
    consistent(bounds, rect)
}

/// # Safety
/// Called only at the verified stack site with the game's register block.
unsafe extern "system" fn align_grid(saved: *mut SavedRegs) {
    // The splice must never unwind into the game.
    let _ = std::panic::catch_unwind(|| {
        // SAFETY: the splice owns the saved registers for this call.
        let regs = unsafe { &*saved };
        let Some(at) = SavedRegs::rsp(saved).checked_add(native::RECT_AT_RSP) else {
            return;
        };
        let Some(after) = correction(regs, at) else {
            return;
        };
        // SAFETY: the two stores immediately before this instruction
        // filled these exact 16 writable bytes of this thread's frame.
        // No pointer survives the call. Neither the volume nor the grid
        // is written by the mod.
        unsafe { std::ptr::write_unaligned(at as *mut [f32; 4], after) };
        static ALIGNED: AtomicU64 = AtomicU64::new(0);
        let count = ALIGNED.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        if count.is_power_of_two() {
            crate::log::line(&format!(
                "wildlife grid: aligned {count} rounded rectangle(s)"
            ));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn native(x: f32, y: f32) -> [f32; 4] {
        [x - SCALE, y - SCALE, x + SCALE, y + SCALE]
    }
    fn cells(rect: [f32; 4]) -> [i32; 4] {
        rect.map(|v| (v / SCALE).floor() as i32)
    }
    fn place(x: f32, y: f32) -> [f32; 4] {
        let rect = native(x, y);
        consistent([x, y, 1., x, y, 2.], rect).unwrap_or(rect)
    }

    #[test]
    fn crossing_the_negative_edge_registers_the_same_three_rows_it_later_leaves() {
        // Observed at steps 6732 and 6738 on the 1960 map. In between,
        // the centre stayed in row -64 and the game sent no notification.
        let y = (-4032.0_f32).next_down();
        assert_eq!(cells(native(259.94272, y)), [3, -64, 5, -63]);
        let entering = cells(place(259.94272, y));
        let leaving = cells(place(256.48157, -4034.0059));
        assert_eq!(entering, [3, -65, 5, -63]);
        assert_eq!(entering, leaving);
    }

    #[test]
    fn leaving_the_positive_edge_cannot_leave_a_ghost_row_behind() {
        // Steps 12181 and 12197 on the same pair of games.
        let y = 4096.0_f32.next_down();
        assert_eq!(cells(native(2179.9731, y)), [33, 62, 35, 65]);
        let entering = cells(place(2179.9731, y));
        let leaving = cells(place(2179.917, 4095.9934));
        assert_eq!(entering, [33, 62, 35, 64]);
        assert_eq!(entering, leaving);
    }

    #[test]
    fn each_neighbour_is_one_cell_from_the_centre_even_at_exponent_changes() {
        for i in -2048..=2048 {
            let at = i as f32 * SCALE;
            for x in [at.next_down(), at, at.next_up()] {
                // Both the move notifier and the reader divide in f32.
                let y = -x;
                let [a, b] = [x, y].map(|v| (v / SCALE).floor() as i32);
                let actual = place(x, y);
                let wanted = [a - 1, b - 1, a + 1, b + 1];
                assert_eq!(cells(actual), wanted, "{x} {y}");
                if cells(native(x, y)) == wanted {
                    assert_eq!(actual.map(f32::to_bits), native(x, y).map(f32::to_bits));
                }
            }
        }
    }

    #[test]
    fn mismatched_boxes_radii_and_nonfinite_coordinates_are_untouched() {
        let x = 4096.0_f32.next_down();
        let bounds = [x, -2., 0., x, 2., 0.];
        assert!(consistent(bounds, native(x, 0.)).is_some());
        assert_eq!(consistent(bounds, native(x, 1.)), None);
        assert_eq!(consistent(bounds, [x - 32., -32., x + 32., 32.]), None);
        assert_eq!(consistent([x, 1., 0., x, -1., 0.], native(x, 0.)), None);
        assert_eq!(
            consistent([x, f32::NAN, 0., x, 0., 0.], native(x, 0.)),
            None
        );
        assert_eq!(consistent([f32::INFINITY; 6], [f32::INFINITY; 4]), None);
    }

    #[test]
    fn a_missing_site_refuses_the_installation() {
        let missing = ResolvedProfile {
            name: "empty".into(),
            targets: Vec::new(),
            absent_optional: Vec::new(),
        };
        // SAFETY: no site is supplied. No splice can be attempted.
        assert!(unsafe { install(&missing) }.is_err());
    }

    #[cfg(all(windows, target_arch = "x86_64"))]
    #[test]
    fn the_splice_only_corrects_the_temporary_box_for_the_two_known_grids() {
        #[repr(C)]
        struct Frame {
            saved: SavedRegs,
            shadow: [u8; 32],
            rect: [f32; 4],
            cookie: u64,
        }
        let x = 4096.0_f32.next_down();
        let bounds = [x, -1., 0., x, 1., 2.];
        let mut owner = [0_u64; 9];
        let mut grid = [0_u64; 4];
        grid[1] = owner.as_mut_ptr() as u64;
        grid[3] = u64::from(SCALE.to_bits());
        let addr = grid.as_mut_ptr() as u64;
        // SAFETY: SavedRegs consists entirely of u64 fields.
        let mut saved: SavedRegs = unsafe { std::mem::zeroed() };
        saved.rsi = addr;
        saved.r14 = bounds.as_ptr() as u64;
        let mut frame = Frame {
            saved,
            shadow: [0xA5; 32],
            rect: native(x, 0.),
            cookie: 0xc001cafe,
        };
        assert_eq!(
            SavedRegs::rsp(&frame.saved) + native::RECT_AT_RSP,
            frame.rect.as_ptr() as u64
        );
        let apply = |frame: &mut Frame| {
            // SAFETY: our frame, volume, grid and owner have exactly
            // the verified offsets and outlive the call.
            unsafe { align_grid(std::ptr::addr_of_mut!(frame.saved)) };
            assert_eq!(frame.saved, saved);
            assert_eq!(frame.shadow, [0xA5; 32]);
            assert_eq!(frame.cookie, 0xc001cafe);
        };
        apply(&mut frame);
        assert_eq!(frame.rect, native(x, 0.));
        for offset in [7, 8] {
            owner[offset] = addr;
            grid[3] = u64::from(32_f32.to_bits());
            apply(&mut frame);
            assert_eq!(frame.rect, native(x, 0.));
            grid[3] = u64::from(SCALE.to_bits());
            apply(&mut frame);
            assert_eq!(frame.rect, place(x, 0.));
            assert_ne!(frame.rect, native(x, 0.));
            owner[offset] = 0;
            frame.rect = native(x, 0.);
        }
        std::hint::black_box((&grid, &owner));
        assert_eq!(bounds, [x, -1., 0., x, 1., 2.]);
    }
}
