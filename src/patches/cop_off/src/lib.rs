//! `cop_off` patch for Simos 18 / 18.10.
//!
//! Drops torque-based Catalyst Overheating Prevention (`tqi_teg_max_cop`), and on Simos 18.10
//! particulate-filter overheating prevention (`tqi_teg_max_cop_pf_gsl`), from the exhaust OHP
//! torque-limit coordinator (`tqi_max_ohp`). Turbine overheating protection (`tqi_teg_max_tur`)
//! and fuel-enrichment OHP (`lamb_ohp`) stay active.
//!
//! ## Why this matters on Simos 18.1 (`SC800S50`)
//!
//! In `EXTC_Torque_based_catalyst_overheating_prevention` (`0x808EAD58`), `pow_max_cop` (`u16` at
//! `0xD0016E8C`, scaling `1 / 149.207754 kW/LSB`) tops out at `65535` = `439.22 kW` (~589
//! indicated hp). Even when `lv_tqi_cop == 0`, the firmware still computes
//! `tqi_teg_max_cop = (pow_max_cop * 64) / n_32`, which dips below `1023.97 Nm` above `4096 RPM`
//! and clamps `tqi_max_ohp -> tqi_pow_max -> tqi_sp_slow -> m_air_cyl_sp`.
//!
//! On Simos 18.10 (`SCGA050`), `pow_max_cop` (`0xD0008C48`) uses `1 / 50 kW/LSB` (`1310.7 kW`
//! max), and the OHP coordinator also `min`-clamps against GPF COP (`tqi_teg_max_cop_pf_gsl` at
//! `0xB000AFAA`).
//!
//! ## Hook sites (`kind: "j"`)
//!
//! Both targets use a single-caller leaf OHP coordinator with no stack adjustment. Replacing the
//! first torque-limit load with a `j` preserves `%a11`, so returning from
//! [`scoom_cop_off_ohp_limit`] returns straight to the caller while leaving the earlier
//! `lv_tqi_ohp` flag logic untouched.
//!
//! | Target | Coordinator | Hook Site | `tqi_teg_max_tur` | `tqi_max_ohp` |
//! | :--- | :--- | :--- | :--- | :--- |
//! | `s50` (`SC800S50`) | `0x801B1F00` | `0x801B1F14` | `0xD0013458` | `0xD0013456` |
//! | `a05` (`SCGA050`)  | `0x808FE60C` | `0x808FE62A` | `0xB000AFAC` | `0xB000AFA8` |

#![cfg_attr(target_os = "none", no_std)]

use simos18::signals::OhpTorqueLimit;
use simos18::targets::ActiveTarget;

/// Picks the OHP torque limit without catalyst/GPF COP limits.
#[inline(always)]
pub const fn select_ohp_torque_limit(tqi_teg_max_tur: u16) -> u16 {
    tqi_teg_max_tur
}

/// Copies `tqi_teg_max_tur` straight to `tqi_max_ohp`.
#[inline(always)]
pub unsafe fn run_cop_off<T: OhpTorqueLimit>() {
    let tur_limit = unsafe { T::read_tqi_teg_max_tur() };
    unsafe { T::write_tqi_max_ohp(select_ohp_torque_limit(tur_limit)) };
}

/// Hook entry point replacing the COP `ld.hu` in the OHP coordinator.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_cop_off_ohp_limit() {
    unsafe { run_cop_off::<ActiveTarget>() };
}

#[cfg(test)]
mod tests {
    use super::*;
    use simos18::signals::{RoRamVar, RwRamVar};
    use simos18::targets::{A05, S50};
    use std::cell::Cell;

    thread_local! {
        static MOCK_TUR_LIMIT: Cell<u16> = const { Cell::new(0) };
        static MOCK_OHP_OUT: Cell<u16> = const { Cell::new(0) };
    }

    struct MockOhp;

    impl OhpTorqueLimit for MockOhp {
        const TQI_TEG_MAX_TUR: RoRamVar<u16> = RoRamVar::new(0);
        const TQI_MAX_OHP: RwRamVar<u16> = RwRamVar::new(0);

        unsafe fn read_tqi_teg_max_tur() -> u16 {
            MOCK_TUR_LIMIT.with(Cell::get)
        }

        unsafe fn write_tqi_max_ohp(raw_tqi: u16) {
            MOCK_OHP_OUT.with(|c| c.set(raw_tqi));
        }
    }

    #[test]
    fn target_ohp_addresses_match_verified_a2l_symbols() {
        assert_eq!(<S50 as OhpTorqueLimit>::TQI_TEG_MAX_TUR.addr(), 0xD001_3458);
        assert_eq!(<S50 as OhpTorqueLimit>::TQI_MAX_OHP.addr(), 0xD001_3456);

        assert_eq!(<A05 as OhpTorqueLimit>::TQI_TEG_MAX_TUR.addr(), 0xB000_AFAC);
        assert_eq!(<A05 as OhpTorqueLimit>::TQI_MAX_OHP.addr(), 0xB000_AFA8);
    }

    #[test]
    fn passes_through_turbine_ohp_limit_across_boundaries() {
        for raw_tqi in [0u16, 16_000, 32_767, u16::MAX] {
            assert_eq!(select_ohp_torque_limit(raw_tqi), raw_tqi);

            MOCK_TUR_LIMIT.with(|c| c.set(raw_tqi));
            MOCK_OHP_OUT.with(|c| c.set(0xBEEF));
            unsafe { run_cop_off::<MockOhp>() };
            assert_eq!(MOCK_OHP_OUT.with(Cell::get), raw_tqi);
        }
    }

    #[test]
    fn proof_turbine_ohp_limit_preserved_exhaustive() {
        for raw_tqi in 0u16..=u16::MAX {
            assert_eq!(select_ohp_torque_limit(raw_tqi), raw_tqi);
        }
    }
}
