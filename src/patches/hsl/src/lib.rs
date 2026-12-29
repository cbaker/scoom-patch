//! High-Speed Logger (`hsl`) UDS service `0x3E` handler patch for Simos 18 / 18.10.
//!
//! Replaces the UDS `0x3E` (`TesterPresent`)
//! function-pointer slot in the service dispatch table:
//!
//! | Target | Dispatch Slot (`ptr32`) | Stock Handler | Engine RPM (`n`) | Prog Magic (`0xE2`/`0x1D`) | SW Reset (`0x0D01`) |
//! | :--- | :--- | :--- | :--- | :--- | :--- |
//! | `s50` (`SC800S50`) | `0x80056240` | `0x801C0D50` | `0xD0012400` | `0xB00001B8` / `0xB00001B9` | `0x8010F034` |
//! | `a05` (`SCGA050`)  | `0x80035104` | `0x80910AD0` | `0xB0009C7C` | `0xB0003EB8` / `0xB0003EB9` | `0x809E1DE0` |
//!
//! Supported UDS `0x3E` request shapes:
//! - `len < 2`: NRC `0x13` (`incorrectMessageLengthOrInvalidFormat`).
//! - `len == 2`: standard `TesterPresent` (`subfn == 0x00` -> positive response, else NRC `0x12`).
//! - `len >= 3`:
//!   - `0x01`: query max UDS PDU buffer length (`[0x3E, 0x01, max_hi, max_lo]`, len `4`).
//!   - `0x02`: write memory (`[0x3E, 0x02, addr_be32, len_be16, data...]`).
//!   - `0x03`: read memory (`[0x3E, 0x03, addr_be32, len_be16]`).
//!   - `0x04`: scatter/gather high-speed list read (`[0x3E, 0x04, list_addr_be32, max_entries_be16]`).
//!     Each descriptor entry is 5 bytes: `[size: u8, addr_be32]`, terminated by `size == 0` or `max_entries`.
//!   - `0x10 0x02`: reboot into CBOOT programming session (only when engine speed `n == 0`).
//!   - Any other subfunction: NRC `0x13`.

#![cfg_attr(target_os = "none", no_std)]

use core::marker::PhantomData;
use core::ptr;
use simos18::mmio;
use simos18::signals::{EngineSignals, UdsBootControl};
use simos18::targets::ActiveTarget;

/// UDS negative response code: `subFunctionNotSupported` (`0x12` = 18).
pub const NRC_SUBFUNCTION_NOT_SUPPORTED: u8 = 0x12;
/// UDS negative response code: `incorrectMessageLengthOrInvalidFormat` (`0x13` = 19).
pub const NRC_INVALID_LENGTH_OR_FORMAT: u8 = 0x13;
/// Internal error code returned on out-of-bounds or invalid lengths (`0xFF`).
pub const NRC_HSL_ERROR: u8 = 0xFF;

/// Custom `0x3E` subfunction: query maximum UDS PDU buffer length.
pub const SUBFN_QUERY_MAX_LEN: u8 = 0x01;
/// Custom `0x3E` subfunction: write memory block.
pub const SUBFN_WRITE_MEM: u8 = 0x02;
/// Custom `0x3E` subfunction: read memory block.
pub const SUBFN_READ_MEM: u8 = 0x03;
/// Custom `0x3E` subfunction: scatter/gather high-speed list read.
pub const SUBFN_READ_LIST: u8 = 0x04;
/// Custom `0x3E` subfunction: enter CBOOT programming session via SW reset.
pub const SUBFN_BOOT_CONTROL: u8 = 0x10;
/// Sub-argument for [`SUBFN_BOOT_CONTROL`] selecting programming session.
pub const BOOT_SESSION_PROGRAMMING: u8 = 0x02;

/// First magic byte written to LMU RAM before SW reset into CBOOT programming mode.
pub const PROG_MAGIC_BYTE_0: u8 = 0xE2;
/// Second magic byte written to LMU RAM before SW reset into CBOOT programming mode.
pub const PROG_MAGIC_BYTE_1: u8 = 0x1D;
/// Reset code passed to stock ASW SW-reset routine for programming-session reboot.
pub const SW_RESET_CODE_PROG_SESSION: u32 = 0x0D01;

/// Minimum request header length for memory read/write/list commands.
const MEM_CMD_HEADER_LEN: u16 = 8;
/// Size in bytes of a single scatter/gather descriptor (`[size: u8, addr_be32]`).
const LIST_ENTRY_SIZE: u32 = 5;

/// Stock Simos 18 / 18.10 UDS message descriptor (`ctx + 28`).
#[repr(C)]
pub struct UdsMsg {
    _pad0: [usize; 2],
    /// Output NRC byte pointer (`msg + 8`).
    pub nrc: *mut u8,
    _pad1: [usize; 4],
    /// Maximum UDS PDU buffer length pointer (`msg + 28`).
    pub max_len: *const u16,
    /// Input/output PDU length pointer (`msg + 32`).
    pub pdu_len: *mut u16,
    _pad2: usize,
    /// Double pointer to UDS request/response buffer (`msg + 40`).
    pub pdu_buf: *const *mut u8,
}

/// Stock Simos 18 / 18.10 UDS service handler context (`%a4`).
#[repr(C)]
pub struct UdsContext {
    _pad0: [usize; 7],
    /// Pointer to the active [`UdsMsg`] descriptor (`ctx + 28`).
    pub msg: *mut UdsMsg,
}

// Zero-cost compile-time check guaranteeing field offsets match the stock 32-bit UDS structs.
// Fails the build immediately if padding changes would shift a pointer offset and trap or corrupt
// memory on the ECU. Gated to 32-bit targets since 64-bit host tests double `usize`/pointer sizes
// and construct the structs by field name rather than mapping raw ECU memory.
#[cfg(target_pointer_width = "32")]
const _: () = {
    assert!(core::mem::offset_of!(UdsMsg, nrc) == 8);
    assert!(core::mem::offset_of!(UdsMsg, max_len) == 28);
    assert!(core::mem::offset_of!(UdsMsg, pdu_len) == 32);
    assert!(core::mem::offset_of!(UdsMsg, pdu_buf) == 40);
    assert!(core::mem::offset_of!(UdsContext, msg) == 28);
};

/// Abstract backend for raw memory access, engine-speed safety interlock, and boot control.
pub trait HslBackend {
    unsafe fn read_byte(addr: u32) -> u8;
    unsafe fn write_byte(addr: u32, val: u8);
    unsafe fn engine_speed_n() -> u16;
    unsafe fn reboot_to_programming();
}

/// Zero-sized ECU backend wired to a verified `simos18::targets` implementation.
pub struct EcuHslBackend<T>(PhantomData<T>);

impl<T: EngineSignals + UdsBootControl> HslBackend for EcuHslBackend<T> {
    #[inline(always)]
    unsafe fn read_byte(addr: u32) -> u8 {
        unsafe { mmio::read_u8(addr as usize) }
    }

    #[inline(always)]
    unsafe fn write_byte(addr: u32, val: u8) {
        unsafe { mmio::write_u8(addr as usize, val) }
    }

    #[inline(always)]
    unsafe fn engine_speed_n() -> u16 {
        unsafe { T::read_engine_speed_n() }
    }

    #[inline(always)]
    unsafe fn reboot_to_programming() {
        unsafe {
            T::write_prog_session_magic(PROG_MAGIC_BYTE_0, PROG_MAGIC_BYTE_1);
            T::call_stock_sw_reset(SW_RESET_CODE_PROG_SESSION);
        }
    }
}

#[inline(always)]
unsafe fn buf_read_u8(buf: *const u8, offset: usize) -> u8 {
    unsafe { ptr::read_volatile(buf.add(offset)) }
}

#[inline(always)]
unsafe fn buf_write_u8(buf: *mut u8, offset: usize, val: u8) {
    unsafe { ptr::write_volatile(buf.add(offset), val) };
}

#[inline(always)]
unsafe fn buf_read_u16_be(buf: *const u8, offset: usize) -> u16 {
    let hi = unsafe { buf_read_u8(buf, offset) } as u16;
    let lo = unsafe { buf_read_u8(buf, offset + 1) } as u16;
    (hi << 8) | lo
}

#[inline(always)]
unsafe fn buf_read_u32_be(buf: *const u8, offset: usize) -> u32 {
    let b0 = unsafe { buf_read_u8(buf, offset) } as u32;
    let b1 = unsafe { buf_read_u8(buf, offset + 1) } as u32;
    let b2 = unsafe { buf_read_u8(buf, offset + 2) } as u32;
    let b3 = unsafe { buf_read_u8(buf, offset + 3) } as u32;
    (b0 << 24) | (b1 << 16) | (b2 << 8) | b3
}

#[inline(always)]
unsafe fn backend_read_u32_be<B: HslBackend>(addr: u32) -> u32 {
    let b0 = unsafe { B::read_byte(addr) } as u32;
    let b1 = unsafe { B::read_byte(addr.wrapping_add(1)) } as u32;
    let b2 = unsafe { B::read_byte(addr.wrapping_add(2)) } as u32;
    let b3 = unsafe { B::read_byte(addr.wrapping_add(3)) } as u32;
    (b0 << 24) | (b1 << 16) | (b2 << 8) | b3
}

#[inline(always)]
unsafe fn handle_query_max_len(buf: *mut u8, pdu_len: *mut u16, nrc: *mut u8, max_len: u16) {
    unsafe {
        buf_write_u8(buf, 1, SUBFN_QUERY_MAX_LEN);
        buf_write_u8(buf, 2, (max_len >> 8) as u8);
        buf_write_u8(buf, 3, max_len as u8);
        ptr::write_volatile(pdu_len, 4);
        ptr::write_volatile(nrc, 0x00);
    }
}

#[inline(always)]
unsafe fn handle_write_memory<B: HslBackend>(
    buf: *mut u8,
    pdu_len: *mut u16,
    nrc: *mut u8,
    req_len: u16,
    max_len: u16,
) {
    if req_len < MEM_CMD_HEADER_LEN {
        unsafe { ptr::write_volatile(nrc, NRC_INVALID_LENGTH_OR_FORMAT) };
        return;
    }

    let write_len = unsafe { buf_read_u16_be(buf, 6) };
    if write_len == 0 || (req_len - MEM_CMD_HEADER_LEN) != write_len || req_len >= max_len {
        unsafe { ptr::write_volatile(nrc, NRC_HSL_ERROR) };
        return;
    }

    let dst_addr = unsafe { buf_read_u32_be(buf, 2) };
    let mut i: u16 = 0;
    while i < write_len {
        let byte = unsafe { buf_read_u8(buf, (MEM_CMD_HEADER_LEN + i) as usize) };
        unsafe { B::write_byte(dst_addr.wrapping_add(i as u32), byte) };
        i += 1;
    }

    unsafe {
        buf_write_u8(buf, 1, (write_len >> 8) as u8);
        buf_write_u8(buf, 2, write_len as u8);
        ptr::write_volatile(pdu_len, 3);
        ptr::write_volatile(nrc, 0x00);
    }
}

#[inline(always)]
unsafe fn handle_read_memory<B: HslBackend>(
    buf: *mut u8,
    pdu_len: *mut u16,
    nrc: *mut u8,
    req_len: u16,
    max_len: u16,
) {
    if req_len != MEM_CMD_HEADER_LEN {
        unsafe { ptr::write_volatile(nrc, NRC_INVALID_LENGTH_OR_FORMAT) };
        return;
    }

    let read_len = unsafe { buf_read_u16_be(buf, 6) };
    let resp_len = (read_len as u32) + 1;
    if resp_len > (max_len as u32) {
        unsafe { ptr::write_volatile(nrc, NRC_HSL_ERROR) };
        return;
    }

    let src_addr = unsafe { buf_read_u32_be(buf, 2) };
    let mut i: u16 = 0;
    while i < read_len {
        let byte = unsafe { B::read_byte(src_addr.wrapping_add(i as u32)) };
        unsafe { buf_write_u8(buf, (1 + i) as usize, byte) };
        i += 1;
    }

    unsafe {
        ptr::write_volatile(pdu_len, resp_len as u16);
        ptr::write_volatile(nrc, 0x00);
    }
}

#[inline(always)]
unsafe fn handle_read_list<B: HslBackend>(
    buf: *mut u8,
    pdu_len: *mut u16,
    nrc: *mut u8,
    req_len: u16,
    max_len: u16,
) {
    if req_len != MEM_CMD_HEADER_LEN {
        unsafe { ptr::write_volatile(nrc, NRC_INVALID_LENGTH_OR_FORMAT) };
        return;
    }

    let mut entry_addr = unsafe { buf_read_u32_be(buf, 2) };
    let max_entries = unsafe { buf_read_u16_be(buf, 6) };
    let mut out_offset: u32 = 1;
    let mut idx: u16 = 0;

    while idx < max_entries {
        let size = unsafe { B::read_byte(entry_addr) };
        if size == 0 {
            break;
        }

        let next_len = out_offset + (size as u32);
        if next_len > (max_len as u32) {
            unsafe { ptr::write_volatile(nrc, NRC_HSL_ERROR) };
            return;
        }

        let src_addr = unsafe { backend_read_u32_be::<B>(entry_addr.wrapping_add(1)) };
        let mut j: u8 = 0;
        while j < size {
            let byte = unsafe { B::read_byte(src_addr.wrapping_add(j as u32)) };
            unsafe { buf_write_u8(buf, (out_offset + (j as u32)) as usize, byte) };
            j += 1;
        }

        out_offset = next_len;
        entry_addr = entry_addr.wrapping_add(LIST_ENTRY_SIZE);
        idx += 1;
    }

    unsafe {
        ptr::write_volatile(pdu_len, out_offset as u16);
        ptr::write_volatile(nrc, 0x00);
    }
}

#[inline(always)]
unsafe fn handle_boot_control<B: HslBackend>(buf: *const u8, nrc: *mut u8) {
    let session = unsafe { buf_read_u8(buf, 2) };
    if session != BOOT_SESSION_PROGRAMMING || unsafe { B::engine_speed_n() } != 0 {
        unsafe { ptr::write_volatile(nrc, NRC_INVALID_LENGTH_OR_FORMAT) };
        return;
    }

    unsafe {
        ptr::write_volatile(nrc, NRC_SUBFUNCTION_NOT_SUPPORTED);
        B::reboot_to_programming();
    }
}

/// Core UDS `0x3E` dispatcher parameterized over [`HslBackend`] for host unit testing.
#[inline(always)]
pub unsafe fn handle_hsl_context<B: HslBackend>(ctx: *mut UdsContext) -> u32 {
    let msg = unsafe { ptr::read_volatile(&(*ctx).msg) };
    let nrc = unsafe { ptr::read_volatile(&(*msg).nrc) };
    let max_len_ptr = unsafe { ptr::read_volatile(&(*msg).max_len) };
    let pdu_len = unsafe { ptr::read_volatile(&(*msg).pdu_len) };
    let buf = unsafe { ptr::read_volatile(ptr::read_volatile(&(*msg).pdu_buf)) };

    let req_len = unsafe { ptr::read_volatile(pdu_len) };
    let max_len = unsafe { ptr::read_volatile(max_len_ptr) };
    let subfn = unsafe { buf_read_u8(buf, 1) };

    if req_len < 2 {
        unsafe { ptr::write_volatile(nrc, NRC_INVALID_LENGTH_OR_FORMAT) };
        return 0;
    }

    if req_len == 2 {
        if subfn == 0x00 {
            unsafe {
                ptr::write_volatile(nrc, 0x00);
                ptr::write_volatile(pdu_len, 2);
            }
        } else {
            unsafe { ptr::write_volatile(nrc, NRC_SUBFUNCTION_NOT_SUPPORTED) };
        }
        return 0;
    }

    match subfn {
        SUBFN_QUERY_MAX_LEN => unsafe { handle_query_max_len(buf, pdu_len, nrc, max_len) },
        SUBFN_WRITE_MEM => unsafe { handle_write_memory::<B>(buf, pdu_len, nrc, req_len, max_len) },
        SUBFN_READ_MEM => unsafe { handle_read_memory::<B>(buf, pdu_len, nrc, req_len, max_len) },
        SUBFN_READ_LIST => unsafe { handle_read_list::<B>(buf, pdu_len, nrc, req_len, max_len) },
        SUBFN_BOOT_CONTROL => unsafe { handle_boot_control::<B>(buf, nrc) },
        _ => unsafe { ptr::write_volatile(nrc, NRC_INVALID_LENGTH_OR_FORMAT) },
    }

    0
}

/// Hook entry point replacing the stock UDS `0x3E` dispatch-table pointer.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn scoom_hsl_handler(ctx: *mut UdsContext) -> u32 {
    unsafe { handle_hsl_context::<EcuHslBackend<ActiveTarget>>(ctx) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use simos18::signals::{EngineSignals, UdsBootControl};
    use simos18::targets::{A05, S50};
    use std::cell::RefCell;

    struct MockState {
        mem: Vec<u8>,
        engine_speed: u16,
        reboot_count: u32,
    }

    thread_local! {
        static MOCK: RefCell<MockState> = RefCell::new(MockState {
            mem: vec![0u8; 4096],
            engine_speed: 0,
            reboot_count: 0,
        });
    }

    struct MockBackend;

    impl HslBackend for MockBackend {
        unsafe fn read_byte(addr: u32) -> u8 {
            MOCK.with(|s| s.borrow().mem[addr as usize])
        }

        unsafe fn write_byte(addr: u32, val: u8) {
            MOCK.with(|s| s.borrow_mut().mem[addr as usize] = val);
        }

        unsafe fn engine_speed_n() -> u16 {
            MOCK.with(|s| s.borrow().engine_speed)
        }

        unsafe fn reboot_to_programming() {
            MOCK.with(|s| s.borrow_mut().reboot_count += 1);
        }
    }

    fn reset_mock() {
        MOCK.with(|s| {
            let mut st = s.borrow_mut();
            st.mem.fill(0);
            st.engine_speed = 0;
            st.reboot_count = 0;
        });
    }

    fn call_hsl(req: &[u8], max_len: u16) -> (u32, u8, u16, Vec<u8>) {
        let mut buf = vec![0u8; max_len.max(req.len() as u16).max(64) as usize];
        buf[..req.len()].copy_from_slice(req);
        let mut nrc: u8 = 0xAA;
        let max_len_val: u16 = max_len;
        let mut pdu_len: u16 = req.len() as u16;
        let mut buf_ptr: *mut u8 = buf.as_mut_ptr();
        let mut msg = UdsMsg {
            _pad0: [0; 2],
            nrc: &raw mut nrc,
            _pad1: [0; 4],
            max_len: &raw const max_len_val,
            pdu_len: &raw mut pdu_len,
            _pad2: 0,
            pdu_buf: &raw mut buf_ptr,
        };
        let mut ctx = UdsContext {
            _pad0: [0; 7],
            msg: &raw mut msg,
        };
        let ret = unsafe { handle_hsl_context::<MockBackend>(&raw mut ctx) };
        let resp_len = pdu_len as usize;
        let out = buf[..resp_len.min(buf.len())].to_vec();
        (ret, nrc, pdu_len, out)
    }

    #[test]
    fn target_constants_match_verified_addresses() {
        assert_eq!(<S50 as EngineSignals>::ENGINE_SPEED_N.addr(), 0xD001_2400);
        assert_eq!(
            <S50 as UdsBootControl>::PROG_SESSION_MAGIC_0.addr(),
            0xB000_01B8
        );
        assert_eq!(
            <S50 as UdsBootControl>::PROG_SESSION_MAGIC_1.addr(),
            0xB000_01B9
        );
        assert_eq!(<S50 as UdsBootControl>::STOCK_SW_RESET_ADDR, 0x8010_F034);

        assert_eq!(<A05 as EngineSignals>::ENGINE_SPEED_N.addr(), 0xB000_9C7C);
        assert_eq!(
            <A05 as UdsBootControl>::PROG_SESSION_MAGIC_0.addr(),
            0xB000_3EB8
        );
        assert_eq!(
            <A05 as UdsBootControl>::PROG_SESSION_MAGIC_1.addr(),
            0xB000_3EB9
        );
        assert_eq!(<A05 as UdsBootControl>::STOCK_SW_RESET_ADDR, 0x809E_1DE0);
    }

    #[test]
    fn standard_tester_present_and_short_requests() {
        reset_mock();

        // len < 2 -> NRC 0x13
        let (ret, nrc, len, _) = call_hsl(&[0x3E], 256);
        assert_eq!((ret, nrc, len), (0, 0x13, 1));

        // len == 2, subfn 0x00 -> positive
        let (ret, nrc, len, out) = call_hsl(&[0x3E, 0x00], 256);
        assert_eq!((ret, nrc, len), (0, 0x00, 2));
        assert_eq!(out, [0x3E, 0x00]);

        // len == 2, subfn != 0x00 -> NRC 0x12
        let (ret, nrc, len, _) = call_hsl(&[0x3E, 0x01], 256);
        assert_eq!((ret, nrc, len), (0, 0x12, 2));
    }

    #[test]
    fn subfn_01_query_max_len() {
        reset_mock();
        let (ret, nrc, len, out) = call_hsl(&[0x3E, 0x01, 0x00], 0x03F5);
        assert_eq!((ret, nrc, len), (0, 0x00, 4));
        assert_eq!(out, [0x3E, 0x01, 0x03, 0xF5]);
    }

    #[test]
    fn subfn_02_write_memory_and_errors() {
        reset_mock();

        // Valid write of 4 bytes to addr 0x0100
        let req = [
            0x3E, 0x02, 0x00, 0x00, 0x01, 0x00, 0x00, 0x04, 0xDE, 0xAD, 0xBE, 0xEF,
        ];
        let (ret, nrc, len, out) = call_hsl(&req, 256);
        assert_eq!((ret, nrc, len), (0, 0x00, 3));
        assert_eq!(out, [0x3E, 0x00, 0x04]);
        MOCK.with(|s| {
            assert_eq!(&s.borrow().mem[0x100..0x104], &[0xDE, 0xAD, 0xBE, 0xEF]);
        });

        // Too short (< 8) -> NRC 0x13
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x02, 0x00, 0x00, 0x01, 0x00, 0x00], 256);
        assert_eq!(nrc, 0x13);

        // Zero write_len -> NRC 0xFF
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x02, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00], 256);
        assert_eq!(nrc, 0xFF);

        // Mismatched write_len vs payload -> NRC 0xFF
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x02, 0x00, 0x00, 0x01, 0x00, 0x00, 0x02, 0xAA], 256);
        assert_eq!(nrc, 0xFF);

        // req_len >= max_len (strict < bound) -> NRC 0xFF
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x02, 0x00, 0x00, 0x01, 0x00, 0x00, 0x01, 0xAA], 9);
        assert_eq!(nrc, 0xFF);
    }

    #[test]
    fn subfn_03_read_memory_and_overflow_guard() {
        reset_mock();
        MOCK.with(|s| {
            s.borrow_mut().mem[0x200..0x205].copy_from_slice(&[0x11, 0x22, 0x33, 0x44, 0x55]);
        });

        // Valid read of 5 bytes
        let (ret, nrc, len, out) = call_hsl(&[0x3E, 0x03, 0x00, 0x00, 0x02, 0x00, 0x00, 0x05], 64);
        assert_eq!((ret, nrc, len), (0, 0x00, 6));
        assert_eq!(out, [0x3E, 0x11, 0x22, 0x33, 0x44, 0x55]);

        // Zero-length read (resp_len = 1)
        let (ret, nrc, len, out) = call_hsl(&[0x3E, 0x03, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00], 64);
        assert_eq!((ret, nrc, len), (0, 0x00, 1));
        assert_eq!(out, [0x3E]);

        // Wrong request length -> NRC 0x13
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x03, 0x00, 0x00, 0x02, 0x00, 0x00, 0x01, 0x00], 64);
        assert_eq!(nrc, 0x13);

        // Exceeds max_len -> NRC 0xFF
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x03, 0x00, 0x00, 0x02, 0x00, 0x00, 0x05], 5);
        assert_eq!(nrc, 0xFF);

        // 0xFFFF wraparound guard (u32 addition prevents wrapping to 0 <= max_len)
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x03, 0x00, 0x00, 0x02, 0x00, 0xFF, 0xFF], 64);
        assert_eq!(nrc, 0xFF);
    }

    #[test]
    fn subfn_04_read_list_sentinel_cap_and_bounds() {
        reset_mock();
        MOCK.with(|s| {
            let mut st = s.borrow_mut();
            // Data sources
            st.mem[0x300..0x302].copy_from_slice(&[0xAA, 0xBB]);
            st.mem[0x310..0x313].copy_from_slice(&[0x01, 0x02, 0x03]);
            st.mem[0x320] = 0xCC;

            // Descriptor list at 0x400: 2 entries + sentinel 0
            st.mem[0x400..0x405].copy_from_slice(&[2, 0x00, 0x00, 0x03, 0x00]);
            st.mem[0x405..0x40A].copy_from_slice(&[3, 0x00, 0x00, 0x03, 0x10]);
            st.mem[0x40A] = 0;
        });

        // Sentinel stops after 2 entries even though max_entries = 10
        let (ret, nrc, len, out) = call_hsl(&[0x3E, 0x04, 0x00, 0x00, 0x04, 0x00, 0x00, 0x0A], 64);
        assert_eq!((ret, nrc, len), (0, 0x00, 6));
        assert_eq!(out, [0x3E, 0xAA, 0xBB, 0x01, 0x02, 0x03]);

        // max_entries = 1 caps after first entry
        let (ret, nrc, len, out) = call_hsl(&[0x3E, 0x04, 0x00, 0x00, 0x04, 0x00, 0x00, 0x01], 64);
        assert_eq!((ret, nrc, len), (0, 0x00, 3));
        assert_eq!(out, [0x3E, 0xAA, 0xBB]);

        // max_entries = 0 returns just SID byte
        let (ret, nrc, len, out) = call_hsl(&[0x3E, 0x04, 0x00, 0x00, 0x04, 0x00, 0x00, 0x00], 64);
        assert_eq!((ret, nrc, len), (0, 0x00, 1));
        assert_eq!(out, [0x3E]);

        // Output overflow on second entry (1 + 2 + 3 = 6 > 5) -> NRC 0xFF
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x04, 0x00, 0x00, 0x04, 0x00, 0x00, 0x0A], 5);
        assert_eq!(nrc, 0xFF);

        // Wrong length -> NRC 0x13
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x04, 0x00, 0x00, 0x04, 0x00, 0x00], 64);
        assert_eq!(nrc, 0x13);
    }

    #[test]
    fn subfn_10_boot_control_and_rpm_interlock() {
        reset_mock();

        // Wrong session byte -> NRC 0x13, no reboot
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x10, 0x01], 64);
        assert_eq!(nrc, 0x13);
        assert_eq!(MOCK.with(|s| s.borrow().reboot_count), 0);

        // Engine running (n != 0) -> NRC 0x13, no reboot
        MOCK.with(|s| s.borrow_mut().engine_speed = 850);
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x10, 0x02], 64);
        assert_eq!(nrc, 0x13);
        assert_eq!(MOCK.with(|s| s.borrow().reboot_count), 0);

        // Engine stopped (n == 0), session 0x02 -> NRC 0x12 and reboot called
        MOCK.with(|s| s.borrow_mut().engine_speed = 0);
        let (ret, nrc, _, _) = call_hsl(&[0x3E, 0x10, 0x02], 64);
        assert_eq!((ret, nrc), (0, 0x12));
        assert_eq!(MOCK.with(|s| s.borrow().reboot_count), 1);

        // Unknown subfunction -> NRC 0x13
        let (_, nrc, _, _) = call_hsl(&[0x3E, 0x99, 0x00], 64);
        assert_eq!(nrc, 0x13);
    }

    #[test]
    fn proof_subfn_10_rpm_interlock_exhaustive() {
        reset_mock();
        for rpm in 1u16..=u16::MAX {
            MOCK.with(|s| s.borrow_mut().engine_speed = rpm);
            let (_, nrc, _, _) = call_hsl(&[0x3E, 0x10, 0x02], 64);
            assert_eq!(nrc, NRC_INVALID_LENGTH_OR_FORMAT, "rpm={rpm}");
        }
        assert_eq!(MOCK.with(|s| s.borrow().reboot_count), 0);
    }

    #[test]
    fn proof_mem_subfns_never_overflow_pdu_buffer() {
        const CANARY: u8 = 0x5A;
        let max_lens = [1u16, 2, 8, 9, 16, 32];
        let lens = [0u16, 1, 7, 8, 15, 16, 31, 32, 0xFFFE, 0xFFFF];

        let run_guarded = |req: &[u8], max_len: u16| -> (u8, u16) {
            let guard_start = max_len as usize;
            let buf_size = guard_start.max(req.len()) + 64;
            let mut buf = vec![CANARY; buf_size];
            buf[..req.len()].copy_from_slice(req);

            let mut nrc: u8 = 0xAA;
            let max_len_val = max_len;
            let mut pdu_len = req.len() as u16;
            let mut buf_ptr: *mut u8 = buf.as_mut_ptr();
            let mut msg = UdsMsg {
                _pad0: [0; 2],
                nrc: &raw mut nrc,
                _pad1: [0; 4],
                max_len: &raw const max_len_val,
                pdu_len: &raw mut pdu_len,
                _pad2: 0,
                pdu_buf: &raw mut buf_ptr,
            };
            let mut ctx = UdsContext {
                _pad0: [0; 7],
                msg: &raw mut msg,
            };
            unsafe { handle_hsl_context::<MockBackend>(&raw mut ctx) };
            for (i, &b) in buf[guard_start..].iter().enumerate() {
                if i >= req.len().saturating_sub(guard_start) {
                    assert_eq!(b, CANARY, "overflow past max_len={max_len} at offset +{i}");
                }
            }
            if nrc == 0x00 {
                assert!(
                    pdu_len <= max_len,
                    "positive response pdu_len={pdu_len} > max_len={max_len}"
                );
            }
            (nrc, pdu_len)
        };

        for max_len in max_lens {
            for len in lens {
                reset_mock();
                let hi = (len >> 8) as u8;
                let lo = len as u8;

                // subfn 0x03 read memory
                let read_req = [0x3E, 0x03, 0x00, 0x00, 0x01, 0x00, hi, lo];
                run_guarded(&read_req, max_len);

                // subfn 0x02 write memory with matching & mismatched small payloads
                for payload_len in [0usize, 1, 4, 8] {
                    let mut write_req = vec![0x3E, 0x02, 0x00, 0x00, 0x01, 0x00, hi, lo];
                    write_req.resize(8 + payload_len, 0x33);
                    run_guarded(&write_req, max_len);
                }

                // subfn 0x04 scatter/gather list read whose cumulative bytes exceed max_len
                MOCK.with(|s| {
                    let mut st = s.borrow_mut();
                    let mut addr = 0x0400usize;
                    for _ in 0..8 {
                        st.mem[addr..addr + 5].copy_from_slice(&[6, 0x00, 0x00, 0x02, 0x00]);
                        addr += 5;
                    }
                    st.mem[addr] = 0;
                });
                let list_req = [0x3E, 0x04, 0x00, 0x00, 0x04, 0x00, hi, lo];
                run_guarded(&list_req, max_len);
            }
        }
    }
}
