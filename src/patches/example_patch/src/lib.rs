//! Example `#![no_std]` Simos 18 custom patch crate compiled via Rust-to-C transpilation.
//!
//! Pipeline:
//!   Rust (`#![no_std]`) -> `rustc --emit=llvm-bc` (32-bit LE) -> `llvm-cbe` (C)
//!   -> `tricore-elf-gcc -mcpu=tc1791` -> `tricore-elf-ld -T tricore/simos18_s50.ld`
//!   -> `stp pack` -> `.stp` + patched `.bin`

#![cfg_attr(target_os = "none", no_std)]

use simos18::cal::{clamp_u16, lookup_1d_u16};

/// Calibration parameters placed in PFLASH1's calibration cave (`.cal_cave`) so
/// tuning tools / XDF definitions can adjust them without recompiling code.
#[repr(C)]
pub struct ExampleCal {
    /// Enable flag (0 = bypass/stock, non-zero = active).
    pub enabled: u16,
    /// Minimum allowed output clamp (mbar, scaled x10).
    pub min_limit: u16,
    /// Maximum allowed output clamp (mbar, scaled x10).
    pub max_limit: u16,
    /// Reserved alignment padding.
    pub _pad: u16,
    /// RPM breakpoints (4-point 1D axis).
    pub rpm_axis: [u16; 4],
    /// Target limit values corresponding to `rpm_axis`.
    pub limit_values: [u16; 4],
}

#[cfg_attr(target_os = "none", unsafe(link_section = ".cal_cave"))]
#[unsafe(no_mangle)]
pub static EXAMPLE_CAL: ExampleCal = ExampleCal {
    enabled: 1,
    min_limit: 1000,
    max_limit: 2600,
    _pad: 0,
    rpm_axis: [2000, 3500, 5000, 6500],
    limit_values: [2000, 2450, 2350, 2100],
};

/// Example patch entry point callable from a TriCore hook trampoline.
///
/// Using `extern "C"` with scalar `u16`/`u32` arguments keeps the TriCore EABI
/// calling convention (`d4`, `d5`, ... -> return in `d2`) trivial to invoke from
/// stock ASW hooks or a tiny TriCore assembly trampoline.
#[unsafe(no_mangle)]
pub extern "C" fn scoom_example_limit(rpm: u16, stock_target: u16) -> u16 {
    if EXAMPLE_CAL.enabled == 0 {
        return stock_target;
    }

    let cal_limit = lookup_1d_u16(&EXAMPLE_CAL.rpm_axis, &EXAMPLE_CAL.limit_values, rpm);
    let bounded = clamp_u16(cal_limit, EXAMPLE_CAL.min_limit, EXAMPLE_CAL.max_limit);

    if stock_target < bounded {
        stock_target
    } else {
        bounded
    }
}

#[cfg(target_os = "none")]
#[panic_handler]
fn panic(_info: &core::panic::PanicInfo) -> ! {
    // In production patches, keep code panic-free so this handler is dead-code
    // eliminated by LTO. If ever reached, spin safely (watchdog will reset).
    loop {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_example_limit_clamps_above_curve() {
        // At 3500 RPM, curve target is 2450; stock request of 2600 should clamp to 2450.
        assert_eq!(scoom_example_limit(3500, 2600), 2450);
    }

    #[test]
    fn test_example_limit_passes_lower_stock_request() {
        // Stock request of 1800 is below the 2450 ceiling, so pass it through.
        assert_eq!(scoom_example_limit(3500, 1800), 1800);
    }

    #[test]
    fn test_example_limit_interpolates_midpoints() {
        // Midpoint between 2000 RPM (2000) and 3500 RPM (2450) is 2750 RPM -> 2225.
        assert_eq!(scoom_example_limit(2750, 2500), 2225);
    }
}
