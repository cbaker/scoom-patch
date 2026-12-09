//! Simple Wastegate (`swg`) patch for Continental Simos 18 / 18.10.
//!
//! ## How the Hook Works (`CHRG_Turbocharger_turbine_control`)
//!
//! Right before evaluating the 16x10 wastegate precontrol setpoint map `ip_fac_bpa_sp[0..1]`,
//! stock ASW calls a shared 1D axis-search helper (`SRV_AXIS_LOOKUP_U16`, e.g. `0x80085526`
//! on `SC800S50`) twice—once for the X-axis and once for the Y-axis—followed immediately by
//! the 2D bilinear map lookup helper (`0x80085B20` on `SC800S50`):
//!
//! ```text
//! Stock ECU flow (e.g. SC800S50):
//!   0x80194B80: call 0x80085526(ldp_fac_1_ip_fac_bpa_sp, &x_dist, fac_1_put_ad)  <-- hooked by scoom_swg_axis1
//!   0x80194B94: call 0x80085526(ldp_fac_2_ip_fac_bpa_sp, &y_dist, fac_2_put_ad)  <-- hooked by scoom_swg_axis2
//!   0x80194BB4: call 0x80085B20(ip_fac_bpa_sp[vvl], &x_dist, &y_dist)            <-- untouched 2D interpolation
//! ```
//!
//! We do **not** patch `0x80085526` itself (hundreds of unrelated ECU maps call it). Instead,
//! we replace only those two 4-byte `call` instructions (see `patch.<target>.json`) so they
//! detour into `scoom_swg_axis1` and `scoom_swg_axis2` in `CODE_CAVE`:
//! - **Axis 1 (`ldp_fac_1_ip_fac_bpa_sp`, 16 pts)**: when `SWG_CAL.enable != 0`, replaces
//!   `fac_1_put_ad` (`d4`) with clamped engine speed `n` (`T::read_engine_speed_n()`).
//! - **Axis 2 (`ldp_fac_2_ip_fac_bpa_sp`, 10 pts)**: when `SWG_CAL.enable != 0`, replaces
//!   `fac_2_put_ad` (`d4`) with clamped boost setpoint `put_sp` (`T::read_put_sp()`).
//! - When `SWG_CAL.enable == 0`, both hooks forward the original stock `d4` value unchanged.
//!
//! ## Multi-Target Abstraction
//!
//! All RAM and stock ASW helper addresses are resolved at compile time through
//! `simos18::signals::{EngineSignals, AxisLookupAsw}` on `simos18::targets::ActiveTarget`,
//! so the patch logic has zero hardcoded box-code addresses (`make patch PATCH=swg TARGET=s50`,
//! `TARGET=a05`, etc.).

#![cfg_attr(target_os = "none", no_std)]

use core::ptr;
use simos18::cal::clamp_u16;
use simos18::signals::{AxisLookupAsw, EngineSignals};
use simos18::targets::ActiveTarget;

/// XDF-tunable Simple Wastegate configuration placed in `CAL_CAVE`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwgCal {
    /// `1` = Simple Wastegate active (`n` x `put_sp`), `0` = stock OEM (`fac_1_put_ad` x `fac_2_put_ad`).
    pub enable: u8,
    /// Reserved byte for 16-bit field alignment.
    pub reserved0: u8,
    /// Minimum clamped engine speed `n` passed to Axis 1 (default `0`).
    pub rpm_min: u16,
    /// Maximum clamped engine speed `n` passed to Axis 1 (default `0xFFFF`).
    pub rpm_max: u16,
    /// Minimum clamped boost setpoint `put_sp` passed to Axis 2 (default `0`).
    pub put_sp_min: u16,
    /// Maximum clamped boost setpoint `put_sp` passed to Axis 2 (default `0xFFFF`).
    pub put_sp_max: u16,
    /// Trailing padding so total struct size is a multiple of 4 bytes (12 bytes).
    pub reserved1: u16,
}

impl SwgCal {
    pub const DEFAULT: Self = Self {
        enable: 1,
        reserved0: 0,
        rpm_min: 0,
        rpm_max: u16::MAX,
        put_sp_min: 0,
        put_sp_max: u16::MAX,
        reserved1: 0,
    };
}

#[unsafe(no_mangle)]
#[used]
#[cfg_attr(target_os = "none", unsafe(link_section = ".cal_cave"))]
pub static SWG_CAL: SwgCal = SwgCal::DEFAULT;

/// Pure selection helper for Axis 1 (`ldp_fac_1_ip_fac_bpa_sp`):
/// substitutes clamped `rpm_n` when `cal.enable != 0`, otherwise preserves `stock_fac1`.
#[inline]
pub const fn select_axis1_input(cal: &SwgCal, rpm_n: u16, stock_fac1: u16) -> u16 {
    if cal.enable != 0 {
        let max = if cal.rpm_max < cal.rpm_min {
            cal.rpm_min
        } else {
            cal.rpm_max
        };
        clamp_u16(rpm_n, cal.rpm_min, max)
    } else {
        stock_fac1
    }
}

/// Pure selection helper for Axis 2 (`ldp_fac_2_ip_fac_bpa_sp`):
/// substitutes clamped `put_sp` when `cal.enable != 0`, otherwise preserves `stock_fac2`.
#[inline]
pub const fn select_axis2_input(cal: &SwgCal, put_sp: u16, stock_fac2: u16) -> u16 {
    if cal.enable != 0 {
        let max = if cal.put_sp_max < cal.put_sp_min {
            cal.put_sp_min
        } else {
            cal.put_sp_max
        };
        clamp_u16(put_sp, cal.put_sp_min, max)
    } else {
        stock_fac2
    }
}

/// Target-generic Axis 1 hook implementation over any Simos 18 / 18.10 `T`.
#[inline(always)]
pub unsafe fn run_swg_axis1<T: EngineSignals + AxisLookupAsw>(
    axis_ptr: *const u16,
    distrib_out: *mut u8,
    stock_fac1_zext: u32,
) {
    let enable = unsafe { ptr::read_volatile(&raw const SWG_CAL.enable) };
    let chosen = if enable != 0 {
        let rpm_n = unsafe { T::read_engine_speed_n() };
        let rpm_min = unsafe { ptr::read_volatile(&raw const SWG_CAL.rpm_min) };
        let rpm_max = unsafe { ptr::read_volatile(&raw const SWG_CAL.rpm_max) };
        let cal = SwgCal {
            enable,
            rpm_min,
            rpm_max,
            ..SwgCal::DEFAULT
        };
        select_axis1_input(&cal, rpm_n, stock_fac1_zext as u16)
    } else {
        stock_fac1_zext as u16
    };
    unsafe { T::srv_axis_lookup_u16(axis_ptr, distrib_out, chosen) };
}

/// Target-generic Axis 2 hook implementation over any Simos 18 / 18.10 `T`.
#[inline(always)]
pub unsafe fn run_swg_axis2<T: EngineSignals + AxisLookupAsw>(
    axis_ptr: *const u16,
    distrib_out: *mut u8,
    stock_fac2_zext: u32,
) {
    let enable = unsafe { ptr::read_volatile(&raw const SWG_CAL.enable) };
    let chosen = if enable != 0 {
        let put_sp = unsafe { T::read_put_sp() };
        let put_sp_min = unsafe { ptr::read_volatile(&raw const SWG_CAL.put_sp_min) };
        let put_sp_max = unsafe { ptr::read_volatile(&raw const SWG_CAL.put_sp_max) };
        let cal = SwgCal {
            enable,
            put_sp_min,
            put_sp_max,
            ..SwgCal::DEFAULT
        };
        select_axis2_input(&cal, put_sp, stock_fac2_zext as u16)
    } else {
        stock_fac2_zext as u16
    };
    unsafe { T::srv_axis_lookup_u16(axis_ptr, distrib_out, chosen) };
}

/// TriCore `extern "C"` hook entry point for Axis 1 (`ldp_fac_1_ip_fac_bpa_sp`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_swg_axis1(
    axis_ptr: *const u16,
    distrib_out: *mut u8,
    stock_fac1_zext: u32,
) {
    unsafe { run_swg_axis1::<ActiveTarget>(axis_ptr, distrib_out, stock_fac1_zext) };
}

/// TriCore `extern "C"` hook entry point for Axis 2 (`ldp_fac_2_ip_fac_bpa_sp`).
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
    use core::mem::size_of;
    use simos18::signals::RoRamVar;
    use simos18::targets::{A05, S50};
    use std::cell::Cell;

    thread_local! {
        static MOCK_LAST_CALL: Cell<(*const u16, *mut u8, u16)> =
            const { Cell::new((ptr::null(), ptr::null_mut(), 0)) };
    }

    struct MockEcu;

    impl EngineSignals for MockEcu {
        const ENGINE_SPEED_N: RoRamVar<u16> = RoRamVar::new(0);
        const PUT_SP: RoRamVar<u16> = RoRamVar::new(0);
        const AMP: RoRamVar<u16> = RoRamVar::new(0);

        unsafe fn read_engine_speed_n() -> u16 {
            4250
        }

        unsafe fn read_put_sp() -> u16 {
            2680
        }
    }

    impl AxisLookupAsw for MockEcu {
        const SRV_AXIS_LOOKUP_U16_ADDR: usize = 0;

        unsafe fn srv_axis_lookup_u16(axis_ptr: *const u16, distrib_out: *mut u8, x: u16) {
            MOCK_LAST_CALL.with(|c| c.set((axis_ptr, distrib_out, x)));
        }
    }

    #[test]
    fn swg_cal_layout_is_compact_and_aligned() {
        assert_eq!(size_of::<SwgCal>(), 12);
        assert_eq!(SWG_CAL.enable, 1);
        assert_eq!(SWG_CAL.rpm_min, 0);
        assert_eq!(SWG_CAL.rpm_max, u16::MAX);
        assert_eq!(SWG_CAL.put_sp_min, 0);
        assert_eq!(SWG_CAL.put_sp_max, u16::MAX);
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
    fn end_to_end_generic_hooks_forward_pointers_and_substitute_signals() {
        let fake_axis = [16u16, 1000, 2000];
        let mut fake_dist = [0u8; 4];

        unsafe {
            run_swg_axis1::<MockEcu>(fake_axis.as_ptr(), fake_dist.as_mut_ptr(), 8192);
        }
        MOCK_LAST_CALL.with(|c| {
            assert_eq!(c.get(), (fake_axis.as_ptr(), fake_dist.as_mut_ptr(), 4250));
        });

        unsafe {
            run_swg_axis2::<MockEcu>(fake_axis.as_ptr(), fake_dist.as_mut_ptr(), 12288);
        }
        MOCK_LAST_CALL.with(|c| {
            assert_eq!(c.get(), (fake_axis.as_ptr(), fake_dist.as_mut_ptr(), 2680));
        });
    }

    #[test]
    fn axis_selection_and_clamping_are_panic_free() {
        let mut cal_off = SwgCal::DEFAULT;
        cal_off.enable = 0;
        assert_eq!(select_axis1_input(&cal_off, 3500, 8192), 8192);
        assert_eq!(select_axis2_input(&cal_off, 2450, 12288), 12288);

        let cal_clamped = SwgCal {
            enable: 1,
            reserved0: 0,
            rpm_min: 1000,
            rpm_max: 7000,
            put_sp_min: 500,
            put_sp_max: 3200,
            reserved1: 0,
        };
        assert_eq!(select_axis1_input(&cal_clamped, 750, 9999), 1000);
        assert_eq!(select_axis1_input(&cal_clamped, 7800, 9999), 7000);
        assert_eq!(select_axis2_input(&cal_clamped, 200, 9999), 500);
        assert_eq!(select_axis2_input(&cal_clamped, 4000, 9999), 3200);

        let cal_inverted = SwgCal {
            rpm_min: 5000,
            rpm_max: 2000,
            put_sp_min: 3000,
            put_sp_max: 1000,
            ..SwgCal::DEFAULT
        };
        assert_eq!(select_axis1_input(&cal_inverted, 6000, 0), 5000);
        assert_eq!(select_axis2_input(&cal_inverted, 500, 0), 3000);
    }
}
