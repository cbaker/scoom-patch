//! Clean-room CBOOT anti-brick crash-recovery (`cbrick`) patch for Continental Simos 18 / 18.10.
//!
//! Hooks CBOOT's application/calibration block-validity check and inspects the persistent
//! reset-reason byte at offset `+5` of the boot-shared reset-info struct in uncached LMU RAM:
//!
//! | Target | Hook Site | Stock Callee | Reset Reason | Threshold | Pinned CBOOT Cave |
//! | :--- | :--- | :--- | :--- | :--- | :--- |
//! | `s50` (`SC800S50`) | `0x8001E58C` | `0x8001E9C4` | `0xB000003D` | `>= 0xA4` | `0x80036E00` |
//! | `a05` (`SCGA050`)  | `0x80801A3C` | `0x80801E4C` | `0xB0003D3D` | `>= 0xA4` | `0x80818D00` |
//!
//! If the previous reset was abnormal/fatal (`reset_reason >= 0xA4` / `164`, covering CPU
//! traps `0xA4`, HW/SCU/watchdog traps `0xA5`, and fatal SW resets `0xA6`/`0xA7`/`0xF0`),
//! this hook forces the validity check to return `0`, keeping the ECU in CBOOT bootloader /
//! programming mode so it can be recovered over OBD/UDS without bench/boot-pin opening.
//! Normal power-on and controlled SW resets (`< 0xA4`, e.g. `0x02`, `0x12`, `0xA2`) pass
//! through the stock validity result untouched.
//!
//! **CBOOT Pinning Requirement**: The `code_cave` in `patch.<target>.json` MUST be pinned inside
//! blank CBOOT flash (`0x8001C000..0x80040000` on `s50`, `0x80800000..0x80820000` on `a05`),
//! never auto-placed into ASW flash, so CBOOT remains 100% self-contained even if ASW is
//! erased or corrupted.

#![cfg_attr(target_os = "none", no_std)]

use simos18::signals::CbootRecovery;
use simos18::targets::ActiveTarget;

/// Return `true` if `reset_reason` represents a fatal/abnormal reset that should hold
/// the ECU in CBOOT recovery mode.
#[inline(always)]
pub const fn should_force_cboot_recovery(reset_reason: u8, fatal_min: u8) -> bool {
    reset_reason >= fatal_min
}

/// Target-generic CBOOT block-validation wrapper over any Simos 18 target `T`.
///
/// Always invokes stock block validation first (forwarding `boot_arg`), then overrides
/// the return value to `0` when the persistent reset-reason byte indicates a fatal reset.
#[inline(always)]
pub unsafe fn run_cbrick_validate_blocks<T: CbootRecovery>(boot_arg: u32) -> u32 {
    let valid = unsafe { T::call_stock_cboot_validate_blocks(boot_arg) };
    let reset_reason = unsafe { T::read_reset_reason() };
    if should_force_cboot_recovery(reset_reason, T::FATAL_RESET_MIN) {
        0
    } else {
        valid
    }
}

/// TriCore `extern "C"` hook entry point replacing CBOOT's stock block-validation call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_cbrick_validate_blocks(boot_arg: u32) -> u32 {
    unsafe { run_cbrick_validate_blocks::<ActiveTarget>(boot_arg) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use simos18::signals::RoRamVar;
    use simos18::targets::{A05, S50};
    use std::cell::Cell;

    thread_local! {
        static MOCK_RESET_REASON: Cell<u8> = const { Cell::new(0) };
        static MOCK_STOCK_VALID: Cell<u32> = const { Cell::new(0) };
        static MOCK_LAST_ARG: Cell<u32> = const { Cell::new(0) };
    }

    struct MockCboot;

    impl CbootRecovery for MockCboot {
        const RESET_REASON: RoRamVar<u8> = RoRamVar::new(0);
        const FATAL_RESET_MIN: u8 = 0xA4;
        const STOCK_CBOOT_VALIDATE_BLOCKS_ADDR: usize = 0;

        unsafe fn read_reset_reason() -> u8 {
            MOCK_RESET_REASON.with(Cell::get)
        }

        unsafe fn call_stock_cboot_validate_blocks(boot_arg: u32) -> u32 {
            MOCK_LAST_ARG.with(|c| c.set(boot_arg));
            MOCK_STOCK_VALID.with(Cell::get)
        }
    }

    #[test]
    fn target_cboot_constants_match_verified_addresses() {
        assert_eq!(<S50 as CbootRecovery>::RESET_REASON.addr(), 0xB000_003D);
        assert_eq!(<S50 as CbootRecovery>::FATAL_RESET_MIN, 0xA4);
        assert_eq!(
            <S50 as CbootRecovery>::STOCK_CBOOT_VALIDATE_BLOCKS_ADDR,
            0x8001_E9C4
        );

        assert_eq!(<A05 as CbootRecovery>::RESET_REASON.addr(), 0xB000_3D3D);
        assert_eq!(<A05 as CbootRecovery>::FATAL_RESET_MIN, 0xA4);
        assert_eq!(
            <A05 as CbootRecovery>::STOCK_CBOOT_VALIDATE_BLOCKS_ADDR,
            0x8080_1E4C
        );
    }

    #[test]
    fn threshold_boundary_exhaustive() {
        for r in 0u8..=u8::MAX {
            assert_eq!(should_force_cboot_recovery(r, 0xA4), r >= 0xA4);
        }
    }

    #[test]
    fn normal_resets_preserve_stock_validation_and_forward_boot_arg() {
        for reason in [0x00u8, 0x02, 0x12, 0xA2, 0xA3] {
            for stock_valid in [0u32, 1] {
                MOCK_RESET_REASON.with(|c| c.set(reason));
                MOCK_STOCK_VALID.with(|c| c.set(stock_valid));
                MOCK_LAST_ARG.with(|c| c.set(0xFFFF_FFFF));

                let out = unsafe { run_cbrick_validate_blocks::<MockCboot>(0x1200) };
                assert_eq!(MOCK_LAST_ARG.with(Cell::get), 0x1200);
                assert_eq!(
                    out, stock_valid,
                    "reason=0x{reason:02X}, stock_valid={stock_valid}"
                );
            }
        }
    }

    #[test]
    fn fatal_resets_force_invalid_even_when_blocks_are_valid() {
        for reason in [0xA4u8, 0xA5, 0xA6, 0xA7, 0xF0, 0xFF] {
            for stock_valid in [0u32, 1] {
                MOCK_RESET_REASON.with(|c| c.set(reason));
                MOCK_STOCK_VALID.with(|c| c.set(stock_valid));
                MOCK_LAST_ARG.with(|c| c.set(0xFFFF_FFFF));

                let out = unsafe { run_cbrick_validate_blocks::<MockCboot>(0x1200) };
                assert_eq!(MOCK_LAST_ARG.with(Cell::get), 0x1200);
                assert_eq!(out, 0, "reason=0x{reason:02X}, stock_valid={stock_valid}");
            }
        }
    }
}
