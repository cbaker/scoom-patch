//! Unsigned `u16` calibration helpers: clamps, saturating casts, offset-binary codecs,
//! Q8 blending, and volatile 1D/2D/`u16->u8` flash lookup tables.

use super::u8_ops::sat_u8;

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

/// Division-free Q8 (`0..=255`) blend from `stock` toward `target` (exact at `0` and `255`).
#[inline(always)]
pub const fn blend_u16_q8(stock: u16, target: u16, weight: u8) -> u16 {
    if weight == 0 {
        stock
    } else if weight == 255 {
        target
    } else if target >= stock {
        let diff = (target - stock) as u32;
        stock + (((diff * (weight as u32)) + 128) >> 8) as u16
    } else {
        let diff = (stock - target) as u32;
        stock - (((diff * (weight as u32)) + 128) >> 8) as u16
    }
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
    fn test_u16_clamp_sat_and_offset_codec() {
        assert_eq!(clamp_u16(50, 100, 200), 100);
        assert_eq!(clamp_u16(250, 100, 200), 200);
        assert_eq!(clamp_u16(150, 100, 200), 150);

        assert_eq!(sat_u16(-1), 0);
        assert_eq!(sat_u16(48_241), 48_241);
        assert_eq!(sat_u16(100_000), 65_535);

        assert_eq!(decode_offset_u16(32_568, 0x8000), -200);
        assert_eq!(encode_offset_u16(-200, 0x8000), 32_568);
    }

    #[test]
    fn test_blend_u16_q8() {
        assert_eq!(blend_u16_q8(10_000, 20_000, 0), 10_000);
        assert_eq!(blend_u16_q8(10_000, 20_000, 128), 15_000);
        assert_eq!(blend_u16_q8(10_000, 20_000, 255), 20_000);
        assert_eq!(blend_u16_q8(20_000, 10_000, 128), 15_000);
        assert_eq!(blend_u16_q8(1024, 819, 255), 819);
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

    #[test]
    fn proof_blend_u16_q8_convex_hull_and_endpoints() {
        let samples = [0u16, 1, 1024, 32_767, 32_768, 48_241, 65_534, 65_535];
        for stock in samples {
            for target in samples {
                let lo = stock.min(target);
                let hi = stock.max(target);
                assert_eq!(blend_u16_q8(stock, target, 0), stock);
                assert_eq!(blend_u16_q8(stock, target, 255), target);
                for w in 0u8..=u8::MAX {
                    let out = blend_u16_q8(stock, target, w);
                    assert!(out >= lo && out <= hi);
                }
            }
        }
    }

    #[test]
    fn proof_offset_u16_codec_roundtrip_exhaustive() {
        for raw in 0u16..=u16::MAX {
            assert_eq!(
                encode_offset_u16(decode_offset_u16(raw, 0x8000), 0x8000),
                raw
            );
        }
    }

    #[test]
    fn proof_lookup_1d_and_2d_u16_dup_safe_and_bounded() {
        let dup_x = [1000u16, 2000, 2000, 6000];
        let dup_y = [0u16, 2, 2, 6];
        let vals_1d = [12_000u16, 48_241, 18_000, 36_000];
        let map_2d = [
            [12_000u16, 24_000, 28_000, 30_000],
            [18_000u16, 36_000, 32_000, 48_241],
            [20_000u16, 40_000, 34_000, 45_000],
            [15_000u16, 26_000, 22_000, 40_000],
        ];
        let min_1d = *vals_1d.iter().min().unwrap();
        let max_1d = *vals_1d.iter().max().unwrap();
        let min_2d = map_2d.iter().flatten().copied().min().unwrap();
        let max_2d = map_2d.iter().flatten().copied().max().unwrap();

        let probe_x = [0u16, 1000, 1500, 2000, 2001, 4000, 6000, 9000];
        let probe_y = [0u16, 1, 2, 3, 4, 6, 7];
        for x in probe_x {
            let v1 = lookup_1d_u16(&dup_x, &vals_1d, x);
            assert!(v1 >= min_1d && v1 <= max_1d);
            for y in probe_y {
                let v2 = lookup_2d_u16(&dup_x, &dup_y, &map_2d, x, y);
                assert!(v2 >= min_2d && v2 <= max_2d);
            }
        }
    }
}
