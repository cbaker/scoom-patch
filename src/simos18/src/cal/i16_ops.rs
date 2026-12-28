//! Signed `i16` calibration helpers (clamps and saturating casts).

/// Clamp `val` to `[min, max]`.
#[inline]
pub const fn clamp_i16(val: i16, min: i16, max: i16) -> i16 {
    if val < min {
        min
    } else if val > max {
        max
    } else {
        val
    }
}

/// Saturate an `i32` into `i16` (`-32768..=32767`), matching TC1791 `sat.h`.
#[inline(always)]
pub const fn sat_i16(val: i32) -> i16 {
    if val <= i16::MIN as i32 {
        i16::MIN
    } else if val >= i16::MAX as i32 {
        i16::MAX
    } else {
        val as i16
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_i16_clamp_and_sat() {
        assert_eq!(clamp_i16(-500, -100, 100), -100);
        assert_eq!(clamp_i16(500, -100, 100), 100);
        assert_eq!(clamp_i16(42, -100, 100), 42);

        assert_eq!(sat_i16(-40_000), -32_768);
        assert_eq!(sat_i16(1_234), 1_234);
        assert_eq!(sat_i16(40_000), 32_767);
    }
}
