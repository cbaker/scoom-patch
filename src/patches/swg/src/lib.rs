//! Simple Wastegate (`swg`) patch for Simos 18 / 18.10.
//!
//! Replaces the X/Y lookup inputs for the stock 16x10 wastegate precontrol map
//! (`ip_fac_bpa_sp[0..1]`) in `CHRG_Turbocharger_turbine_control` with engine speed
//! `n` (RPM) and boost setpoint `put_sp`:
//!
//! ```text
//! Stock flow (e.g. SC800S50):
//!   0x80194B80: call SRV_AXIS_LOOKUP_U16(ldp_fac_1_ip_fac_bpa_sp, &x_dist, fac_1_put_ad)  -> scoom_swg_axis1 (uses n)
//!   0x80194B94: call SRV_AXIS_LOOKUP_U16(ldp_fac_2_ip_fac_bpa_sp, &y_dist, fac_2_put_ad)  -> scoom_swg_axis2 (uses put_sp)
//!   0x80194BB4: call SRV_MAP_2D_LOOKUP_U16(ip_fac_bpa_sp[vvl], &x_dist, &y_dist)          -> untouched
//! ```
//!
//! Stock `SRV_AXIS_LOOKUP_U16` already clamps inputs to the axis endpoints, and downstream WG
//! position control stays untouched, so no extra calibration block is needed. On VVL engines,
//! `ip_fac_bpa_sp[0]` and `ip_fac_bpa_sp[1]` share both axes and keep switching via
//! `lv_state_vvl_tcha` (or `idx_tcha_tur_mdl` on Simos 18.10), so tune both tables for
//! `(n, put_sp)`. Addresses resolve through `ActiveTarget` (`TARGET=s50`, `a05`, ...).

#![cfg_attr(target_os = "none", no_std)]

use simos18::signals::{AxisLookupAsw, EngineSignals};
use simos18::targets::ActiveTarget;

/// Forwards `axis_ptr` (`&ldp_fac_1_ip_fac_bpa_sp`) and `distrib_out`, replacing `fac_1_put_ad` with `n`.
#[inline(always)]
pub unsafe fn run_swg_axis1<T: EngineSignals + AxisLookupAsw>(
    axis_ptr: *const u16,
    distrib_out: *mut u8,
    _stock_fac1_zext: u32,
) {
    let rpm_n = unsafe { T::read_engine_speed_n() };
    unsafe { T::srv_axis_lookup_u16(axis_ptr, distrib_out, rpm_n) };
}

/// Forwards `axis_ptr` (`&ldp_fac_2_ip_fac_bpa_sp`) and `distrib_out`, replacing `fac_2_put_ad` with `put_sp`.
#[inline(always)]
pub unsafe fn run_swg_axis2<T: EngineSignals + AxisLookupAsw>(
    axis_ptr: *const u16,
    distrib_out: *mut u8,
    _stock_fac2_zext: u32,
) {
    let put_sp = unsafe { T::read_put_sp() };
    unsafe { T::srv_axis_lookup_u16(axis_ptr, distrib_out, put_sp) };
}

/// Hook entry point for axis 1 (`ldp_fac_1_ip_fac_bpa_sp`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_swg_axis1(
    axis_ptr: *const u16,
    distrib_out: *mut u8,
    stock_fac1_zext: u32,
) {
    unsafe { run_swg_axis1::<ActiveTarget>(axis_ptr, distrib_out, stock_fac1_zext) };
}

/// Hook entry point for axis 2 (`ldp_fac_2_ip_fac_bpa_sp`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_swg_axis2(
    axis_ptr: *const u16,
    distrib_out: *mut u8,
    stock_fac2_zext: u32,
) {
    unsafe { run_swg_axis2::<ActiveTarget>(axis_ptr, distrib_out, stock_fac2_zext) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr;
    use simos18::signals::RoRamVar;
    use simos18::targets::{A05, S50};
    use std::cell::Cell;

    thread_local! {
        static MOCK_LAST_CALL: Cell<(*const u16, *mut u8, u16)> =
            const { Cell::new((ptr::null(), ptr::null_mut(), 0)) };
        static MOCK_RPM: Cell<u16> = const { Cell::new(4250) };
        static MOCK_PUT_SP: Cell<u16> = const { Cell::new(2680) };
    }

    struct MockEcu;

    impl EngineSignals for MockEcu {
        const ENGINE_SPEED_N: RoRamVar<u16> = RoRamVar::new(0);
        const PUT_SP: RoRamVar<u16> = RoRamVar::new(0);

        unsafe fn read_engine_speed_n() -> u16 {
            MOCK_RPM.with(Cell::get)
        }

        unsafe fn read_put_sp() -> u16 {
            MOCK_PUT_SP.with(Cell::get)
        }
    }

    impl AxisLookupAsw for MockEcu {
        const SRV_AXIS_LOOKUP_U16_ADDR: usize = 0;

        unsafe fn srv_axis_lookup_u16(axis_ptr: *const u16, distrib_out: *mut u8, x: u16) {
            MOCK_LAST_CALL.with(|c| c.set((axis_ptr, distrib_out, x)));
        }
    }

    #[test]
    fn target_ram_abstraction_resolves_s50_dspr_and_a05_lmu() {
        // Simos 18.1 S50 stores engine speed & put_sp in DSPR (0xD001xxxx)
        assert_eq!(<S50 as EngineSignals>::ENGINE_SPEED_N.addr(), 0xD001_2400);
        assert_eq!(<S50 as EngineSignals>::PUT_SP.addr(), 0xD001_1EEE);

        // Simos 18.10 A05 stores engine speed & put_sp in LMU_RAM (0xB000xxxx)
        assert_eq!(<A05 as EngineSignals>::ENGINE_SPEED_N.addr(), 0xB000_9C7C);
        assert_eq!(<A05 as EngineSignals>::PUT_SP.addr(), 0xB000_967A);
    }

    #[test]
    fn end_to_end_generic_hooks_forward_stock_axes_and_substitute_signals() {
        let fake_axis1 = [16u16, 1000, 2000];
        let fake_axis2 = [10u16, 500, 1500];
        let mut fake_dist1 = [0u8; 4];
        let mut fake_dist2 = [0u8; 4];

        unsafe {
            run_swg_axis1::<MockEcu>(fake_axis1.as_ptr(), fake_dist1.as_mut_ptr(), 8192);
        }
        MOCK_LAST_CALL.with(|c| {
            assert_eq!(
                c.get(),
                (fake_axis1.as_ptr(), fake_dist1.as_mut_ptr(), 4250)
            );
        });

        unsafe {
            run_swg_axis2::<MockEcu>(fake_axis2.as_ptr(), fake_dist2.as_mut_ptr(), 12288);
        }
        MOCK_LAST_CALL.with(|c| {
            assert_eq!(
                c.get(),
                (fake_axis2.as_ptr(), fake_dist2.as_mut_ptr(), 2680)
            );
        });
    }

    #[test]
    fn proof_swg_forwards_full_u16_range_without_corrupting_ptrs() {
        let fake_axis1 = [16u16, 1000, 2000];
        let fake_axis2 = [10u16, 500, 1500];
        let mut fake_dist1 = [0u8; 4];
        let mut fake_dist2 = [0u8; 4];

        for val in (0u16..=u16::MAX).step_by(257).chain([u16::MAX]) {
            MOCK_RPM.with(|c| c.set(val));
            MOCK_PUT_SP.with(|c| c.set(val));

            unsafe {
                run_swg_axis1::<MockEcu>(fake_axis1.as_ptr(), fake_dist1.as_mut_ptr(), 0xDEAD_BEEF);
            }
            MOCK_LAST_CALL.with(|c| {
                assert_eq!(c.get(), (fake_axis1.as_ptr(), fake_dist1.as_mut_ptr(), val));
            });

            unsafe {
                run_swg_axis2::<MockEcu>(fake_axis2.as_ptr(), fake_dist2.as_mut_ptr(), 0xCAFE_BABE);
            }
            MOCK_LAST_CALL.with(|c| {
                assert_eq!(c.get(), (fake_axis2.as_ptr(), fake_dist2.as_mut_ptr(), val));
            });
        }
    }
}
