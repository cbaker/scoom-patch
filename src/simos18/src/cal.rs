//! Calibration math, fixed-point scaling, saturating casts, offset-binary codecs,
//! and volatile lookup-table helpers shared across Simos 18 / 18.10 ECU patches.
//!
//! All functions avoid panics, division-by-zero, and float exceptions so the
//! transpiled C stays compact and deterministic on TC1791.

/// Unity (`1.0x`) weight in Continental Simos 18's standard unsigned Q7 `u8` factor
/// encoding (`0 = 0.0x`, `128 = 1.0x`, `255 ≈ 1.9921875x`).
pub const Q7_UNITY: u8 = 128;

/// Clamp `val` to `[min, max]`.
#[inline]
pub const fn clamp_u8(val: u8, min: u8, max: u8) -> u8 {
    if val < min {
        min
    } else if val > max {
        max
    } else {
        val
    }
}

/// Clamp `val` to `[min, max]`.
#[inline]
pub const fn clamp_u16(val: u16, min: u16, max: u16) -> u16 {
    if val < min {
        min
    } else if val > max {
        max
    } else {
        val
    }
}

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

/// Saturate an `i32` into `u8` (`0..=255`), matching TC1791 `max d, 0` + `sat.bu`.
#[inline(always)]
pub const fn sat_u8(val: i32) -> u8 {
    if val <= 0 {
        0
    } else if val >= u8::MAX as i32 {
        u8::MAX
    } else {
        val as u8
    }
}

/// Saturate an `i32` into `u16` (`0..=65535`), matching TC1791 `max d, 0` + `sat.hu`.
#[inline(always)]
pub const fn sat_u16(val: i32) -> u16 {
    if val <= 0 {
        0
    } else if val >= u16::MAX as i32 {
        u16::MAX
    } else {
        val as u16
    }
}

/// Saturate an `i32` into `i8` (`-128..=127`), matching TC1791 `sat.b`.
#[inline(always)]
pub const fn sat_i8(val: i32) -> i8 {
    if val <= i8::MIN as i32 {
        i8::MIN
    } else if val >= i8::MAX as i32 {
        i8::MAX
    } else {
        val as i8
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

/// Decode an offset-binary `u8` calibration value (e.g. ignition `zero = 95` or factor `zero = 128`)
/// into a signed `i32` delta.
#[inline(always)]
pub const fn decode_offset_u8(raw: u8, zero_offset: u8) -> i32 {
    (raw as i32) - (zero_offset as i32)
}

/// Encode a signed `i32` delta back into an offset-binary `u8` with `0..=255` saturation.
#[inline(always)]
pub const fn encode_offset_u8(delta: i32, zero_offset: u8) -> u8 {
    sat_u8(delta + (zero_offset as i32))
}

/// Decode an offset-binary `u16` calibration value (e.g. `zero = 0x8000`) into a signed `i32` delta.
#[inline(always)]
pub const fn decode_offset_u16(raw: u16, zero_offset: u16) -> i32 {
    (raw as i32) - (zero_offset as i32)
}

/// Encode a signed `i32` delta back into an offset-binary `u16` with `0..=65535` saturation.
#[inline(always)]
pub const fn encode_offset_u16(delta: i32, zero_offset: u16) -> u16 {
    sat_u16(delta + (zero_offset as i32))
}

/// Linear 1D table interpolation over a monotonically non-decreasing `u8` axis.
///
/// Out-of-range inputs saturate to the first or last table entry.
pub fn lookup_1d_u8<const N: usize>(axis: &[u8; N], values: &[u8; N], x: u8) -> u8 {
    lookup_1d_u8_volatile(&raw const *axis, &raw const *values, x)
}

/// Volatile 1D table interpolation over `u8` flash calibration arrays (`CAL_CAVE`).
///
/// Reads axis and table elements with `read_volatile` so LLVM fat-LTO cannot constant-fold
/// default compile-time values that tuners later modify in flash (`.xdf` / WinOLS).
pub fn lookup_1d_u8_volatile<const N: usize>(
    axis: *const [u8; N],
    values: *const [u8; N],
    x: u8,
) -> u8 {
    if N == 0 {
        return 0;
    }
    let axis_ptr = axis as *const u8;
    let val_ptr = values as *const u8;

    let first_x = unsafe { core::ptr::read_volatile(axis_ptr) };
    if x <= first_x || N == 1 {
        return unsafe { core::ptr::read_volatile(val_ptr) };
    }
    let last_x = unsafe { core::ptr::read_volatile(axis_ptr.add(N - 1)) };
    if x >= last_x {
        return unsafe { core::ptr::read_volatile(val_ptr.add(N - 1)) };
    }

    let mut i = 0;
    let mut x0 = first_x;
    while i + 1 < N {
        let x1 = unsafe { core::ptr::read_volatile(axis_ptr.add(i + 1)) };
        if x <= x1 {
            let y0 = unsafe { core::ptr::read_volatile(val_ptr.add(i)) } as i32;
            let span = x1.saturating_sub(x0) as i32;
            if span == 0 {
                return y0 as u8;
            }
            let pos = (x - x0) as i32;
            let y1 = unsafe { core::ptr::read_volatile(val_ptr.add(i + 1)) } as i32;
            let interp = y0 + (((y1 - y0) * pos) / span);
            return interp as u8;
        }
        x0 = x1;
        i += 1;
    }

    unsafe { core::ptr::read_volatile(val_ptr.add(N - 1)) }
}

/// Linear 1D table interpolation over a monotonically non-decreasing `u16` axis.
///
/// Out-of-range inputs saturate to the first or last table entry.
pub fn lookup_1d_u16<const N: usize>(axis: &[u16; N], values: &[u16; N], x: u16) -> u16 {
    lookup_1d_u16_volatile(&raw const *axis, &raw const *values, x)
}

/// Volatile 1D table interpolation over `u16` flash calibration arrays (`CAL_CAVE`).
///
/// Reads axis and table elements with `read_volatile` so LLVM fat-LTO cannot constant-fold
/// default compile-time values that tuners later modify in flash (`.xdf` / WinOLS).
pub fn lookup_1d_u16_volatile<const N: usize>(
    axis: *const [u16; N],
    values: *const [u16; N],
    x: u16,
) -> u16 {
    if N == 0 {
        return 0;
    }
    let axis_ptr = axis as *const u16;
    let val_ptr = values as *const u16;

    let first_x = unsafe { core::ptr::read_volatile(axis_ptr) };
    if x <= first_x || N == 1 {
        return unsafe { core::ptr::read_volatile(val_ptr) };
    }
    let last_x = unsafe { core::ptr::read_volatile(axis_ptr.add(N - 1)) };
    if x >= last_x {
        return unsafe { core::ptr::read_volatile(val_ptr.add(N - 1)) };
    }

    let mut i = 0;
    let mut x0 = first_x;
    while i + 1 < N {
        let x1 = unsafe { core::ptr::read_volatile(axis_ptr.add(i + 1)) };
        if x <= x1 {
            let y0 = unsafe { core::ptr::read_volatile(val_ptr.add(i)) } as i32;
            let span = x1.saturating_sub(x0) as u32;
            if span == 0 {
                return y0 as u16;
            }
            let pos = (x - x0) as u32;
            let y1 = unsafe { core::ptr::read_volatile(val_ptr.add(i + 1)) } as i32;
            let interp = y0 + (((y1 - y0) * (pos as i32)) / (span as i32));
            return interp as u16;
        }
        x0 = x1;
        i += 1;
    }

    unsafe { core::ptr::read_volatile(val_ptr.add(N - 1)) }
}

/// Linear 1D table interpolation over a monotonically non-decreasing `u16` axis to `u8` values.
///
/// Out-of-range inputs saturate to the first or last table entry.
pub fn lookup_1d_u16_to_u8<const N: usize>(axis: &[u16; N], values: &[u8; N], x: u16) -> u8 {
    lookup_1d_u16_to_u8_volatile(&raw const *axis, &raw const *values, x)
}

/// Volatile 1D table interpolation over a `u16` X-axis and `u8` flash calibration values (`CAL_CAVE`).
///
/// Useful for mixed-width curves such as EGT (`u16`) -> ignition timing (`u8`).
pub fn lookup_1d_u16_to_u8_volatile<const N: usize>(
    axis: *const [u16; N],
    values: *const [u8; N],
    x: u16,
) -> u8 {
    if N == 0 {
        return 0;
    }
    let axis_ptr = axis as *const u16;
    let val_ptr = values as *const u8;

    let first_x = unsafe { core::ptr::read_volatile(axis_ptr) };
    if x <= first_x || N == 1 {
        return unsafe { core::ptr::read_volatile(val_ptr) };
    }
    let last_x = unsafe { core::ptr::read_volatile(axis_ptr.add(N - 1)) };
    if x >= last_x {
        return unsafe { core::ptr::read_volatile(val_ptr.add(N - 1)) };
    }

    let mut i = 0;
    let mut x0 = first_x;
    while i + 1 < N {
        let x1 = unsafe { core::ptr::read_volatile(axis_ptr.add(i + 1)) };
        if x <= x1 {
            let y0 = unsafe { core::ptr::read_volatile(val_ptr.add(i)) } as i32;
            let span = x1.saturating_sub(x0) as i32;
            if span == 0 {
                return y0 as u8;
            }
            let pos = (x - x0) as i32;
            let y1 = unsafe { core::ptr::read_volatile(val_ptr.add(i + 1)) } as i32;
            let interp = y0 + (((y1 - y0) * pos) / span);
            return sat_u8(interp);
        }
        x0 = x1;
        i += 1;
    }

    unsafe { core::ptr::read_volatile(val_ptr.add(N - 1)) }
}

/// Bilinear 2D `u8` table interpolation over monotonically non-decreasing `u8` axes.
///
/// Storage layout is row-major `map[y_index][x_index]` (`NY` rows of `NX` columns).
pub fn lookup_2d_u8<const NX: usize, const NY: usize>(
    x_axis: &[u8; NX],
    y_axis: &[u8; NY],
    map: &[[u8; NX]; NY],
    x: u8,
    y: u8,
) -> u8 {
    lookup_2d_u8_volatile(
        &raw const *x_axis,
        &raw const *y_axis,
        &raw const *map,
        x,
        y,
    )
}

/// Volatile bilinear 2D `u8` table interpolation for flash-resident `CAL_CAVE` tables.
pub fn lookup_2d_u8_volatile<const NX: usize, const NY: usize>(
    x_axis: *const [u8; NX],
    y_axis: *const [u8; NY],
    map: *const [[u8; NX]; NY],
    x: u8,
    y: u8,
) -> u8 {
    if NX == 0 || NY == 0 {
        return 0;
    }
    let y_ptr = y_axis as *const u8;
    let row_base = map as *const [u8; NX];

    let first_y = unsafe { core::ptr::read_volatile(y_ptr) };
    if y <= first_y || NY == 1 {
        return lookup_1d_u8_volatile(x_axis, row_base, x);
    }
    let last_y = unsafe { core::ptr::read_volatile(y_ptr.add(NY - 1)) };
    if y >= last_y {
        return lookup_1d_u8_volatile(x_axis, unsafe { row_base.add(NY - 1) }, x);
    }

    let mut iy = 0;
    let mut y0 = first_y;
    while iy + 1 < NY {
        let y1 = unsafe { core::ptr::read_volatile(y_ptr.add(iy + 1)) };
        if y <= y1 {
            if y == y0 || y1 <= y0 {
                return lookup_1d_u8_volatile(x_axis, unsafe { row_base.add(iy) }, x);
            }
            if y == y1 {
                return lookup_1d_u8_volatile(x_axis, unsafe { row_base.add(iy + 1) }, x);
            }
            let z0 = lookup_1d_u8_volatile(x_axis, unsafe { row_base.add(iy) }, x) as i32;
            let z1 = lookup_1d_u8_volatile(x_axis, unsafe { row_base.add(iy + 1) }, x) as i32;
            let span = (y1 - y0) as i32;
            let pos = (y - y0) as i32;
            return (z0 + (((z1 - z0) * pos) / span)) as u8;
        }
        y0 = y1;
        iy += 1;
    }

    lookup_1d_u8_volatile(x_axis, unsafe { row_base.add(NY - 1) }, x)
}

/// Bilinear 2D table interpolation over monotonically non-decreasing `x_axis` and `y_axis`.
///
/// Storage layout is row-major `map[y_index][x_index]` (`NY` rows of `NX` columns), matching
/// standard TunerPro `.xdf` row/column conventions. Out-of-range inputs saturate to endpoints.
pub fn lookup_2d_u16<const NX: usize, const NY: usize>(
    x_axis: &[u16; NX],
    y_axis: &[u16; NY],
    map: &[[u16; NX]; NY],
    x: u16,
    y: u16,
) -> u16 {
    lookup_2d_u16_volatile(
        &raw const *x_axis,
        &raw const *y_axis,
        &raw const *map,
        x,
        y,
    )
}

/// Volatile bilinear 2D table interpolation for flash-resident `CAL_CAVE` tables.
///
/// Fast-paths exact Y-axis hits (such as integer gears `0..=7`) to a single 1D X lookup.
pub fn lookup_2d_u16_volatile<const NX: usize, const NY: usize>(
    x_axis: *const [u16; NX],
    y_axis: *const [u16; NY],
    map: *const [[u16; NX]; NY],
    x: u16,
    y: u16,
) -> u16 {
    if NX == 0 || NY == 0 {
        return 0;
    }
    let y_ptr = y_axis as *const u16;
    let row_base = map as *const [u16; NX];

    let first_y = unsafe { core::ptr::read_volatile(y_ptr) };
    if y <= first_y || NY == 1 {
        return lookup_1d_u16_volatile(x_axis, row_base, x);
    }
    let last_y = unsafe { core::ptr::read_volatile(y_ptr.add(NY - 1)) };
    if y >= last_y {
        return lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(NY - 1) }, x);
    }

    let mut iy = 0;
    let mut y0 = first_y;
    while iy + 1 < NY {
        let y1 = unsafe { core::ptr::read_volatile(y_ptr.add(iy + 1)) };
        if y <= y1 {
            if y == y0 || y1 <= y0 {
                return lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(iy) }, x);
            }
            if y == y1 {
                return lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(iy + 1) }, x);
            }
            let z0 = lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(iy) }, x) as i32;
            let z1 = lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(iy + 1) }, x) as i32;
            let span = (y1 - y0) as i32;
            let pos = (y - y0) as i32;
            return (z0 + (((z1 - z0) * pos) / span)) as u16;
        }
        y0 = y1;
        iy += 1;
    }

    lookup_1d_u16_volatile(x_axis, unsafe { row_base.add(NY - 1) }, x)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_saturating_casts_and_clamps() {
        assert_eq!(clamp_u8(5, 10, 20), 10);
        assert_eq!(clamp_u8(25, 10, 20), 20);
        assert_eq!(clamp_u8(15, 10, 20), 15);

        assert_eq!(sat_u8(-50), 0);
        assert_eq!(sat_u8(128), 128);
        assert_eq!(sat_u8(300), 255);

        assert_eq!(sat_u16(-1), 0);
        assert_eq!(sat_u16(48_241), 48_241);
        assert_eq!(sat_u16(100_000), 65_535);

        assert_eq!(sat_i8(-200), -128);
        assert_eq!(sat_i8(200), 127);
        assert_eq!(sat_i16(-40_000), -32_768);
        assert_eq!(sat_i16(40_000), 32_767);
    }

    #[test]
    fn test_q7_scaling_and_offset_binary_codecs() {
        assert_eq!(scale_signed_q7(400, Q7_UNITY), 400);
        assert_eq!(scale_signed_q7(400, 64), 200);
        assert_eq!(scale_signed_q7(-200, 64), -100);
        // Truncates toward zero on negative odd fractions.
        assert_eq!(scale_signed_q7(-3, 64), -1);
        assert_eq!(scale_unsigned_q7(1000, 64), 500);

        assert_eq!(decode_offset_u8(111, 95), 16);
        assert_eq!(encode_offset_u8(16, 95), 111);
        assert_eq!(encode_offset_u8(500, 95), 255);

        assert_eq!(decode_offset_u16(32_568, 0x8000), -200);
        assert_eq!(encode_offset_u16(-200, 0x8000), 32_568);
    }

    #[test]
    fn test_lookup_1d_and_2d_u8() {
        let axis = [0u8, 64, 128];
        let vals = [10u8, 50, 90];
        assert_eq!(lookup_1d_u8(&axis, &vals, 32), 30);
        assert_eq!(lookup_1d_u8(&axis, &vals, 200), 90);

        let y_axis = [0u8, 100];
        let map = [[10u8, 50, 90], [30u8, 70, 110]];
        assert_eq!(lookup_2d_u8(&axis, &y_axis, &map, 32, 50), 40);
    }

    #[test]
    fn test_lookup_1d_u16_basic() {
        let axis = [1000u16, 2000, 4000, 6000];
        let vals = [100u16, 200, 400, 300];

        assert_eq!(lookup_1d_u16(&axis, &vals, 500), 100);
        assert_eq!(lookup_1d_u16(&axis, &vals, 1000), 100);
        assert_eq!(lookup_1d_u16(&axis, &vals, 1500), 150);
        assert_eq!(lookup_1d_u16(&axis, &vals, 3000), 300);
        assert_eq!(lookup_1d_u16(&axis, &vals, 5000), 350);
        assert_eq!(lookup_1d_u16(&axis, &vals, 7000), 300);
    }

    #[test]
    fn test_lookup_1d_u16_to_u8() {
        let egt_axis = [31_141u16, 34_981, 37_541, 39_141];
        let ign_vals = [47u8, 55, 65, 79];

        assert_eq!(lookup_1d_u16_to_u8(&egt_axis, &ign_vals, 20_000), 47);
        assert_eq!(lookup_1d_u16_to_u8(&egt_axis, &ign_vals, 31_141), 47);
        assert_eq!(lookup_1d_u16_to_u8(&egt_axis, &ign_vals, 33_061), 51);
        assert_eq!(lookup_1d_u16_to_u8(&egt_axis, &ign_vals, 36_261), 60);
        assert_eq!(lookup_1d_u16_to_u8(&egt_axis, &ign_vals, 45_000), 79);

        // Duplicate X breakpoints must not divide by zero.
        let dup_axis = [100u16, 200, 200, 300];
        let dup_vals = [10u8, 20, 40, 60];
        assert_eq!(lookup_1d_u16_to_u8(&dup_axis, &dup_vals, 200), 20);
        assert_eq!(lookup_1d_u16_to_u8(&dup_axis, &dup_vals, 250), 50);
    }

    #[test]
    fn test_lookup_2d_u16_rpm_by_gear_and_bilinear() {
        let x_rpm = [2000u16, 4000, 6000];
        let y_gear = [0u16, 1, 2, 3];
        let map = [
            [12000u16, 14000, 14000], // gear 0 (neutral)
            [18000u16, 22000, 20000], // gear 1
            [20000u16, 26000, 24000], // gear 2
            [22000u16, 30000, 28000], // gear 3+
        ];

        // Exact gear row + interpolated RPM
        assert_eq!(lookup_2d_u16(&x_rpm, &y_gear, &map, 3000, 1), 20000);
        assert_eq!(lookup_2d_u16(&x_rpm, &y_gear, &map, 5000, 2), 25000);

        // Out-of-range gear and RPM clamp safely
        assert_eq!(lookup_2d_u16(&x_rpm, &y_gear, &map, 1000, 0), 12000);
        assert_eq!(lookup_2d_u16(&x_rpm, &y_gear, &map, 9000, 7), 28000);

        // Non-unit Y axis bilinear interpolation
        let sparse_gear = [1u16, 3];
        let sparse_map = [[20000u16, 24000, 24000], [24000u16, 32000, 32000]];
        assert_eq!(
            lookup_2d_u16(&x_rpm, &sparse_gear, &sparse_map, 3000, 2),
            25000
        );
    }
}
