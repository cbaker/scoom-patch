//! Fixed-point Q7/Q8 constants, scaling, and ramp-step helpers shared across ECU patches.

/// Unity (`1.0x`) weight in Continental Simos 18's standard unsigned Q7 `u8` factor
/// encoding (`0 = 0.0x`, `128 = 1.0x`, `255 ≈ 1.9921875x`).
pub const Q7_UNITY: u8 = 128;

/// Full (`100%`) weight in unsigned Q8 (`0..=255`) blend encoding.
pub const Q8_UNITY: u8 = 255;

/// Scale a signed delta by an unsigned Q7 weight (`0..=255`, `Q7_UNITY = 128 = 1.0x`),
/// truncating toward zero.
#[inline(always)]
pub const fn scale_signed_q7(delta: i32, weight_q7: u8) -> i32 {
    (delta * (weight_q7 as i32)) / (Q7_UNITY as i32)
}

/// Scale an unsigned value by an unsigned Q7 weight (`0..=255`, `Q7_UNITY = 128 = 1.0x`).
#[inline(always)]
pub const fn scale_unsigned_q7(val: u32, weight_q7: u8) -> u32 {
    (val * (weight_q7 as u32)) >> 7
}

/// Compute the per-tick Q8 (`0..=255`) step required to traverse a full ramp in `ticks` ticks.
///
/// `ticks == 0` produces an instant full-scale step (`Q8_UNITY = 255`); otherwise returns
/// `max(1, 255 / ticks)` so the ramp always makes forward progress.
#[inline(always)]
pub const fn ramp_step_q8(ticks: u8) -> u8 {
    if ticks == 0 {
        Q8_UNITY
    } else {
        let step = (Q8_UNITY as u16) / (ticks as u16);
        if step == 0 { 1 } else { step as u8 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_q7_scaling() {
        assert_eq!(scale_signed_q7(400, Q7_UNITY), 400);
        assert_eq!(scale_signed_q7(400, 64), 200);
        assert_eq!(scale_signed_q7(-200, 64), -100);
        // Truncates toward zero on negative odd fractions.
        assert_eq!(scale_signed_q7(-3, 64), -1);
        assert_eq!(scale_unsigned_q7(1000, 64), 500);
    }

    #[test]
    fn test_ramp_step_q8() {
        assert_eq!(ramp_step_q8(0), Q8_UNITY);
        assert_eq!(ramp_step_q8(1), Q8_UNITY);
        assert_eq!(ramp_step_q8(10), 25);
        assert_eq!(ramp_step_q8(15), 17);
        assert_eq!(ramp_step_q8(255), 1);
    }
}
