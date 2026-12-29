//! Simple External (pneumatic) Wastegate (`sewg`) patch for Simos 18 / 18.10.
//!
//! Enables direct RPM x Boost Target (`n`, `put_sp`) pneumatic / MAC-valve wastegate control on
//! ECU **pin A21** (`PWM_WG`) **without** setting `c_conf_pin_var = 1` (which on `S50` would
//! dangerously disable the `RVC` electric coolant rotary valve / thermostat N493) and replaces
//! the stubbed-out `PWM_WG` BSW functions on `A05`.
//!
//! ## Five Collision-Free Hooks (per target)
//!
//! | Hook | Kind | Purpose |
//! | :--- | :---: | :--- |
//! | `scoom_sewg_axis1` | `call` | Pneumatic-branch (`lc_idx_bpa_swi == 0`) X-axis lookup for `ip_fac_bpa_sp[0..1]`, substituting `n` (RPM). |
//! | `scoom_sewg_axis2` | `call` | Pneumatic-branch (`lc_idx_bpa_swi == 0`) Y-axis lookup for `ip_fac_bpa_sp[0..1]`, substituting `put_sp` (boost setpoint). |
//! | `scoom_sewg_pwm_duty` | `j` | Replaces BSW `PWM_WG` duty wrapper; scales `u16` duty to 14-bit (`0..=16384`) and tail-jumps to `bsw_pwm_set_duty(PWM_WG_CHANNEL, duty_14)`. |
//! | `scoom_sewg_pwm_freq` | `j` | Replaces BSW `PWM_WG` reset frequency-init wrapper; clamps `freq_hz` to `10..=1024` Hz, computes timer period ticks, and tail-jumps to `bsw_pwm_set_period(PWM_WG_CHANNEL, ticks)`. |
//! | `scoom_sewg_sav_noop` | `j` | Replaces BSW `SAV` (Secondary Air Valve) wrapper with a bare `ret` so `SAIR` never overwrites pin A21 while `c_conf_pin_var == 0`. |
//!
//! ## Target BSW Channel & Timer Scaling
//!
//! Both targets map pin A21 to GPTA cell `0x1000244` / `0x1000001`:
//! - `s50` (`SC800S50`): channel `21`, timer clock `351_562 Hz` (`90 MHz / 256`; stock 50 Hz = `0x1B77`).
//! - `a05` (`SCGA050`):  channel `22`, timer clock `312_500 Hz` (`80 MHz / 256`; stock 50 Hz = `0x186A`).
//!
//! ## Required Calibration Changes
//!
//! `sewg` is stateless (0 B `.cal_cave`, 0 B `.patch_ram`) and reuses OEM calibration maps:
//! - Set `lc_idx_bpa_swi = 0`, `lc_idx_bpa_typ = 0`, `lc_bpa_ctl_ena = 0`, `lc_bpa_typ_sel_geol = 0`.
//! - Leave `c_conf_pin_var = 0` so `RVC` (coolant rotary valve N493) remains active.
//! - Set `c_pwm_wg_frq` to the solenoid frequency (e.g. `25..=33 Hz` for a 12 V MAC valve; stock `30 Hz`).
//! - Re-axis `ldp_fac_1_ip_fac_bpa_sp` (RPM) and `ldp_fac_2_ip_fac_bpa_sp` (boost `put_sp`) and populate `ip_fac_bpa_sp[0..1]`.
//! - Calibrate `ip_pwm_wg_opl` / `ip_pwm_wg_opl2` (or direct open-loop `ip_pwm_wg_acr_epc_man`) and disable V465/G581 & SAV DTCs.

#![cfg_attr(target_os = "none", no_std)]

use simos18::cal::clamp_u16;
use simos18::signals::{AxisLookupAsw, EngineSignals, PneumaticWastegateBsw};
use simos18::targets::ActiveTarget;

/// Minimum allowed `PWM_WG` frequency in Hz (matches OEM `c_pwm_wg_frq` lower bound).
pub const PWM_WG_FREQ_MIN_HZ: u16 = 10;
/// Maximum allowed `PWM_WG` frequency in Hz (matches OEM `c_pwm_wg_frq` upper bound).
pub const PWM_WG_FREQ_MAX_HZ: u16 = 1024;

/// Converts a 16-bit `PWM_WG` duty cycle (`0..=65535`) to the 14-bit BSW range (`0..=16384`).
///
/// Matches OEM `S50` `0x800A54BC..0x800A54BE` (`add %d5, 1; sh %d5, -2`).
#[inline(always)]
pub const fn pwm_duty_u16_to_14bit(duty_u16: u32) -> u32 {
    ((duty_u16 & 0xFFFF) + 1) >> 2
}

/// Clamps `freq_hz` to `[10, 1024]` Hz and computes the 16-bit GPTA period tick count.
#[inline(always)]
pub const fn pwm_period_ticks(timer_hz: u32, freq_hz: u32) -> u32 {
    let clamped = clamp_u16(
        (freq_hz & 0xFFFF) as u16,
        PWM_WG_FREQ_MIN_HZ,
        PWM_WG_FREQ_MAX_HZ,
    ) as u32;
    (timer_hz / clamped) & 0xFFFF
}

/// Pneumatic-branch axis 1 hook helper: forwards `axis_ptr` and `distrib_out`, replacing `fac_1_put_ad` with `n`.
#[inline(always)]
pub unsafe fn run_sewg_axis1<T: EngineSignals + AxisLookupAsw>(
    axis_ptr: *const u16,
    distrib_out: *mut u8,
    _stock_fac1_zext: u32,
) {
    let rpm_n = unsafe { T::read_engine_speed_n() };
    unsafe { T::srv_axis_lookup_u16(axis_ptr, distrib_out, rpm_n) };
}

/// Pneumatic-branch axis 2 hook helper: forwards `axis_ptr` and `distrib_out`, replacing `fac_2_put_ad` with `put_sp`.
#[inline(always)]
pub unsafe fn run_sewg_axis2<T: EngineSignals + AxisLookupAsw>(
    axis_ptr: *const u16,
    distrib_out: *mut u8,
    _stock_fac2_zext: u32,
) {
    let put_sp = unsafe { T::read_put_sp() };
    unsafe { T::srv_axis_lookup_u16(axis_ptr, distrib_out, put_sp) };
}

/// BSW `PWM_WG` duty hook helper: writes scaled 14-bit duty to `T::PWM_WG_CHANNEL` when `index == 0`.
#[inline(always)]
pub unsafe fn run_sewg_pwm_duty<T: PneumaticWastegateBsw>(index: u32, duty_u16: u32) {
    if index == 0 {
        let duty_14 = pwm_duty_u16_to_14bit(duty_u16);
        unsafe { T::bsw_pwm_set_duty(T::PWM_WG_CHANNEL, duty_14) };
    }
}

/// BSW `PWM_WG` reset frequency-init hook helper: writes clamped GPTA period ticks to `T::PWM_WG_CHANNEL` when `index == 0`.
#[inline(always)]
pub unsafe fn run_sewg_pwm_freq<T: PneumaticWastegateBsw>(index: u32, freq_hz: u32) {
    if index == 0 {
        let period_ticks = pwm_period_ticks(T::PWM_WG_TIMER_HZ, freq_hz);
        unsafe { T::bsw_pwm_set_period(T::PWM_WG_CHANNEL, period_ticks) };
    }
}

/// Hook entry point for pneumatic-branch axis 1 (`ldp_fac_1_ip_fac_bpa_sp`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_sewg_axis1(
    axis_ptr: *const u16,
    distrib_out: *mut u8,
    stock_fac1_zext: u32,
) {
    unsafe { run_sewg_axis1::<ActiveTarget>(axis_ptr, distrib_out, stock_fac1_zext) };
}

/// Hook entry point for pneumatic-branch axis 2 (`ldp_fac_2_ip_fac_bpa_sp`).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_sewg_axis2(
    axis_ptr: *const u16,
    distrib_out: *mut u8,
    stock_fac2_zext: u32,
) {
    unsafe { run_sewg_axis2::<ActiveTarget>(axis_ptr, distrib_out, stock_fac2_zext) };
}

/// Hook entry point replacing the BSW `PWM_WG` duty wrapper (`j` tail-jump leaf).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_sewg_pwm_duty(index: u32, duty_u16: u32) {
    unsafe { run_sewg_pwm_duty::<ActiveTarget>(index, duty_u16) };
}

/// Hook entry point replacing the BSW `PWM_WG` reset frequency-init wrapper (`j` tail-jump leaf).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_sewg_pwm_freq(index: u32, freq_hz: u32) {
    unsafe { run_sewg_pwm_freq::<ActiveTarget>(index, freq_hz) };
}

/// No-op hook replacing the BSW `SAV` (Secondary Air Valve) output wrapper so `SAIR`
/// never overwrites pin A21 while `c_conf_pin_var == 0`.
#[unsafe(no_mangle)]
pub extern "C" fn scoom_sewg_sav_noop(_index: u32, _duty_u16: u32) {}

#[cfg(test)]
mod tests {
    use super::*;
    use core::ptr;
    use simos18::signals::RoRamVar;
    use simos18::targets::{A05, S50};
    use std::cell::Cell;

    thread_local! {
        static MOCK_AXIS_CALL: Cell<(*const u16, *mut u8, u16)> =
            const { Cell::new((ptr::null(), ptr::null_mut(), 0)) };
        static MOCK_RPM: Cell<u16> = const { Cell::new(4250) };
        static MOCK_PUT_SP: Cell<u16> = const { Cell::new(2680) };
        static MOCK_DUTY_CALL: Cell<Option<(u32, u32)>> = const { Cell::new(None) };
        static MOCK_PERIOD_CALL: Cell<Option<(u32, u32)>> = const { Cell::new(None) };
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
            MOCK_AXIS_CALL.with(|c| c.set((axis_ptr, distrib_out, x)));
        }
    }

    impl PneumaticWastegateBsw for MockEcu {
        const PWM_WG_CHANNEL: u32 = 21;
        const PWM_WG_TIMER_HZ: u32 = 351_562;
        const BSW_PWM_SET_DUTY_ADDR: usize = 0;
        const BSW_PWM_SET_PERIOD_ADDR: usize = 0;

        unsafe fn bsw_pwm_set_duty(channel: u32, duty_14: u32) {
            MOCK_DUTY_CALL.with(|c| c.set(Some((channel, duty_14))));
        }

        unsafe fn bsw_pwm_set_period(channel: u32, period_ticks: u32) {
            MOCK_PERIOD_CALL.with(|c| c.set(Some((channel, period_ticks))));
        }
    }

    #[test]
    fn target_bsw_constants_match_s50_and_a05() {
        assert_eq!(<S50 as PneumaticWastegateBsw>::PWM_WG_CHANNEL, 21);
        assert_eq!(<S50 as PneumaticWastegateBsw>::PWM_WG_TIMER_HZ, 351_562);
        assert_eq!(
            <S50 as PneumaticWastegateBsw>::BSW_PWM_SET_PERIOD_ADDR,
            0x800A_8728
        );
        assert_eq!(
            <S50 as PneumaticWastegateBsw>::BSW_PWM_SET_DUTY_ADDR,
            0x800A_8758
        );

        assert_eq!(<A05 as PneumaticWastegateBsw>::PWM_WG_CHANNEL, 22);
        assert_eq!(<A05 as PneumaticWastegateBsw>::PWM_WG_TIMER_HZ, 312_500);
        assert_eq!(
            <A05 as PneumaticWastegateBsw>::BSW_PWM_SET_PERIOD_ADDR,
            0x8009_A41C
        );
        assert_eq!(
            <A05 as PneumaticWastegateBsw>::BSW_PWM_SET_DUTY_ADDR,
            0x8009_A44C
        );
    }

    #[test]
    fn proof_duty_u16_to_14bit_exhaustive() {
        for raw in 0u32..=0xFFFF {
            let duty_14 = pwm_duty_u16_to_14bit(raw);
            assert!(duty_14 <= 16_384, "raw={raw} -> duty_14={duty_14}");
            // Upper bits above 16 bits must be ignored (matching ld.hu / extr.u 0,16).
            assert_eq!(pwm_duty_u16_to_14bit(raw | 0xDEAD_0000), duty_14);
        }
        assert_eq!(pwm_duty_u16_to_14bit(0), 0);
        assert_eq!(pwm_duty_u16_to_14bit(32_768), 8_192);
        assert_eq!(pwm_duty_u16_to_14bit(65_535), 16_384);
    }

    #[test]
    fn proof_period_ticks_clamps_and_matches_oem_50hz_exhaustive() {
        let s50_hz = <S50 as PneumaticWastegateBsw>::PWM_WG_TIMER_HZ;
        let a05_hz = <A05 as PneumaticWastegateBsw>::PWM_WG_TIMER_HZ;

        assert_eq!(pwm_period_ticks(s50_hz, 50), 0x1B77);
        assert_eq!(pwm_period_ticks(a05_hz, 50), 0x186A);
        assert_eq!(pwm_period_ticks(s50_hz, 30), 11_718);
        assert_eq!(pwm_period_ticks(a05_hz, 30), 10_416);

        for raw in 0u32..=0xFFFF {
            let clamped = raw.clamp(PWM_WG_FREQ_MIN_HZ as u32, PWM_WG_FREQ_MAX_HZ as u32);
            let s50_ticks = pwm_period_ticks(s50_hz, raw);
            let a05_ticks = pwm_period_ticks(a05_hz, raw);

            assert_eq!(s50_ticks, s50_hz / clamped);
            assert_eq!(a05_ticks, a05_hz / clamped);
            assert!(s50_ticks > 0 && s50_ticks <= u16::MAX as u32);
            assert!(a05_ticks > 0 && a05_ticks <= u16::MAX as u32);
            assert_eq!(pwm_period_ticks(s50_hz, raw | 0xBEEF_0000), s50_ticks);
        }
    }

    #[test]
    fn pwm_hooks_gate_on_index_zero_and_sav_is_noop() {
        MOCK_DUTY_CALL.with(|c| c.set(None));
        MOCK_PERIOD_CALL.with(|c| c.set(None));

        unsafe {
            run_sewg_pwm_duty::<MockEcu>(1, 32_768);
            run_sewg_pwm_freq::<MockEcu>(1, 30);
        }
        assert_eq!(MOCK_DUTY_CALL.with(Cell::get), None);
        assert_eq!(MOCK_PERIOD_CALL.with(Cell::get), None);

        unsafe {
            run_sewg_pwm_duty::<MockEcu>(0, 32_768);
            run_sewg_pwm_freq::<MockEcu>(0, 50);
        }
        assert_eq!(MOCK_DUTY_CALL.with(Cell::get), Some((21, 8_192)));
        assert_eq!(MOCK_PERIOD_CALL.with(Cell::get), Some((21, 0x1B77)));

        scoom_sewg_sav_noop(0, 0);
        scoom_sewg_sav_noop(0, 65_535);
    }

    #[test]
    fn proof_sewg_axis_hooks_forward_full_u16_range() {
        let fake_axis1 = [16u16, 1000, 2000];
        let fake_axis2 = [10u16, 500, 1500];
        let mut fake_dist1 = [0u8; 4];
        let mut fake_dist2 = [0u8; 4];

        for val in (0u16..=u16::MAX).step_by(257).chain([u16::MAX]) {
            MOCK_RPM.with(|c| c.set(val));
            MOCK_PUT_SP.with(|c| c.set(val));

            unsafe {
                run_sewg_axis1::<MockEcu>(
                    fake_axis1.as_ptr(),
                    fake_dist1.as_mut_ptr(),
                    0xDEAD_BEEF,
                );
            }
            MOCK_AXIS_CALL.with(|c| {
                assert_eq!(c.get(), (fake_axis1.as_ptr(), fake_dist1.as_mut_ptr(), val));
            });

            unsafe {
                run_sewg_axis2::<MockEcu>(
                    fake_axis2.as_ptr(),
                    fake_dist2.as_mut_ptr(),
                    0xCAFE_BABE,
                );
            }
            MOCK_AXIS_CALL.with(|c| {
                assert_eq!(c.get(), (fake_axis2.as_ptr(), fake_dist2.as_mut_ptr(), val));
            });
        }
    }
}
