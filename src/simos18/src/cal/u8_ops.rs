//! Unsigned `u8` calibration helpers: clamps, saturating casts, offset-binary codecs,
//! Q8 blending, and volatile 1D/2D flash lookup tables.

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

/// Division-free Q8 (`0..=255`) blend from `stock` toward `target` (exact at `0` and `255`).
#[inline(always)]
pub const fn blend_u8_q8(stock: u8, target: u8, weight: u8) -> u8 {
    if weight == 0 {
        stock
    } else if weight == 255 {
        target
    } else if target >= stock {
        let diff = (target - stock) as u32;
        stock + (((diff * (weight as u32)) + 128) >> 8) as u8
    } else {
        let diff = (stock - target) as u32;
        stock - (((diff * (weight as u32)) + 128) >> 8) as u8
    }
}

/// Division-free Q8 (`0..=255`) downward-only blend (`target < stock`, never increases `stock`).
///
/// Useful for fail-safe ceiling/retard overlays such as ignition timing retard where the patch
/// must never advance beyond the stock value.
#[inline(always)]
pub const fn blend_u8_min_q8(stock: u8, target: u8, weight: u8) -> u8 {
    if weight == 0 || target >= stock {
        stock
    } else if weight == 255 {
        target
    } else {
        let diff = (stock - target) as u32;
        let pull = (((diff * (weight as u32)) + 128) >> 8) as u8;
        stock.saturating_sub(pull)
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_u8_clamp_sat_and_offset_codec() {
        assert_eq!(clamp_u8(5, 10, 20), 10);
        assert_eq!(clamp_u8(25, 10, 20), 20);
        assert_eq!(clamp_u8(15, 10, 20), 15);

        assert_eq!(sat_u8(-50), 0);
        assert_eq!(sat_u8(128), 128);
        assert_eq!(sat_u8(300), 255);

        assert_eq!(decode_offset_u8(111, 95), 16);
        assert_eq!(encode_offset_u8(16, 95), 111);
        assert_eq!(encode_offset_u8(500, 95), 255);
    }

    #[test]
    fn test_u8_q8_blends() {
        assert_eq!(blend_u8_q8(100, 200, 0), 100);
        assert_eq!(blend_u8_q8(100, 200, 128), 150);
        assert_eq!(blend_u8_q8(100, 200, 255), 200);
        assert_eq!(blend_u8_q8(200, 100, 128), 150);

        assert_eq!(blend_u8_min_q8(127, 47, 0), 127);
        assert_eq!(blend_u8_min_q8(127, 47, 128), 87);
        assert_eq!(blend_u8_min_q8(127, 47, 255), 47);
        // Never increases above stock.
        assert_eq!(blend_u8_min_q8(40, 127, 255), 40);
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
    fn proof_offset_u8_codec_roundtrip_exhaustive() {
        for z in 0u8..=u8::MAX {
            for raw in 0u8..=u8::MAX {
                assert_eq!(encode_offset_u8(decode_offset_u8(raw, z), z), raw);
            }
        }
    }

    #[test]
    fn proof_blend_u8_min_q8_never_exceeds_stock() {
        let weights = [0u8, 1, 2, 64, 127, 128, 192, 254, 255];
        for stock in 0u8..=u8::MAX {
            for target in 0u8..=u8::MAX {
                let lo = stock.min(target);
                assert_eq!(blend_u8_min_q8(stock, target, 0), stock);
                assert_eq!(blend_u8_min_q8(stock, target, 255), lo);
                for w in weights {
                    let out = blend_u8_min_q8(stock, target, w);
                    assert!(out <= stock);
                    assert!(out >= lo);
                }
            }
        }
    }

    #[test]
    fn proof_blend_u8_q8_convex_hull_and_endpoints() {
        let weights = [0u8, 1, 2, 64, 127, 128, 192, 254, 255];
        for stock in 0u8..=u8::MAX {
            for target in 0u8..=u8::MAX {
                let lo = stock.min(target);
                let hi = stock.max(target);
                assert_eq!(blend_u8_q8(stock, target, 0), stock);
                assert_eq!(blend_u8_q8(stock, target, 255), target);
                for w in weights {
                    let out = blend_u8_q8(stock, target, w);
                    assert!(out >= lo && out <= hi);
                }
            }
        }
    }

    #[test]
    fn proof_lookup_1d_u8_bounded_and_dup_safe() {
        let normal_axis = [0u8, 32, 96, 128, 255];
        let dup_axis = [10u8, 50, 50, 128, 128];
        let vals = [12u8, 240, 5, 199, 88];
        let min_v = *vals.iter().min().unwrap();
        let max_v = *vals.iter().max().unwrap();

        for x in 0u8..=u8::MAX {
            let out_norm = lookup_1d_u8(&normal_axis, &vals, x);
            assert!(out_norm >= min_v && out_norm <= max_v);
            let out_dup = lookup_1d_u8(&dup_axis, &vals, x);
            assert!(out_dup >= min_v && out_dup <= max_v);
        }
    }
}
