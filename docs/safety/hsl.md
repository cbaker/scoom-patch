# Safety Proof Dossier — `hsl` (High-Speed Logger UDS `0x3E`)

- **Source:** [src/patches/hsl/src/lib.rs](../../src/patches/hsl/src/lib.rs)
- **Manifests:** [patch.s50.json](../../src/patches/hsl/patch.s50.json) · [patch.a05.json](../../src/patches/hsl/patch.a05.json)
- **Tracked Patches:** `patches/hsl.stp` (`0x01db6c3a`) · `patches/hsl_a05.stp` (`0x5e8b480c`)
- **Automated Verifier:** **PASS** (`ir`, `elf`, `stp`, `manifest` on `s50` and `a05`)

## 1. Safety Scope & Preserved OEM Protections

`hsl` replaces the UDS `0x3E` (`TesterPresent`) dispatch-table pointer to support **SimosTools** and **VW_Flash** high-speed memory logging and programming-session entry, while auto-relocating cleanly alongside other `.stp` v2 patches.

**Preserved OEM protections & hardening:**
- Standard 2-byte `TesterPresent` (`[0x3E, 0x00]`) behaves per UDS spec; unsupported subfunctions return `NRC 0x12`/`0x13`.
- Programming-session reboot (`[0x3E, 0x10, 0x02]`) enforces a strict **engine-off interlock (`n == 0`)**; any nonzero RPM (`1..=65535`) returns `NRC 0x13` and does not write magic bytes or reset.
- Read (`0x03`), write (`0x02`), and scatter/gather list read (`0x04`) enforce `u32` overflow-safe PDU bounds checks against `max_len` (fixing `0xFFFF + 1` wraparound).
- `stp` blacklists SimosTools/VW_Flash HSL RAM (`0xB001E700..0xB001FF00` and cached `0x9001E700..0x9001FF00`) from any patch's `.patch_ram`.

## 2. Hook-Site & TriCore EABI Proof

| Target | Dispatch Slot (`ptr32`) | Align | Stock Handler | Engine RPM (`n`) | Prog Magic (`0xE2`/`0x1D`) | SW Reset (`0x0D01`) |
| :--- | :--- | :---: | :--- | :--- | :--- | :--- |
| `s50` (`SC800S50`) | `0x80056240` | 4 B | `0x801C0D50` | `0xD0012400` | `0xB00001B8` / `0xB00001B9` | `0x8010F034` |
| `a05` (`SCGA050`) | `0x80035104` | 4 B | `0x80910AD0` | `0xB0009C7C` | `0xB0003EB8` / `0xB0003EB9` | `0x809E1DE0` |

- Compile-time 32-bit layout proof in `src/patches/hsl/src/lib.rs`:
  - `offset_of!(UdsMsg, nrc) == 8`
  - `offset_of!(UdsMsg, max_len) == 28`
  - `offset_of!(UdsMsg, pdu_len) == 32`
  - `offset_of!(UdsMsg, pdu_buf) == 40`
  - `offset_of!(UdsContext, msg) == 28`
  Any struct padding drift fails compilation on 32-bit targets immediately.

## 3. Machine-Code, Stack, & Memory Proof

| Target | `.text` | `.cal_cave` | `.patch_ram` | Max Stack | Internal CSA | Div (IR / TC) | FP / Panic / Traps |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `s50` | 596 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |
| `a05` | 604 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |

- Single function (`scoom_hsl_handler`), 0-byte stack frame, 0 internal CSA calls, 0 division ops, 0 floating-point ops.
- Uses one dense jump table (`ji %a4`) for subfunctions `0x02..=0x04` (bounds-checked via `add %d3,-2` + `jge.u %d3,3`) and one call strictly to `STOCK_SW_RESET_ADDR` inside the `n == 0` guard (`calla 0x8010F034` on `s50`, `calli %a2` to `0x809E1DE0` on `a05`).

## 4. Control-Logic & Interlock Proofs

| Invariant | Verification Test |
| :--- | :--- |
| Verified `s50`/`a05` RPM, magic, and SW-reset addresses match | `hsl::tests::target_constants_match_verified_addresses` |
| Short requests (`len < 2`) & standard `TesterPresent` (`0x3E 0x00`) | `hsl::tests::standard_tester_present_and_short_requests` |
| Subfunction `0x01` returns exact `max_len` big-endian | `hsl::tests::subfn_01_query_max_len` |
| Subfunction `0x02` write memory length checks & strict `< max_len` bound | `hsl::tests::subfn_02_write_memory_and_errors` |
| Subfunction `0x03` read memory & `0xFFFF` `u32` wraparound guard | `hsl::tests::subfn_03_read_memory_and_overflow_guard` |
| Subfunction `0x04` sentinel, `max_entries` cap, & overflow abort | `hsl::tests::subfn_04_read_list_sentinel_cap_and_bounds` |
| Subfunction `0x10 0x02` session check & RPM interlock | `hsl::tests::subfn_10_boot_control_and_rpm_interlock` |
| **Exhaustive:** all `65,535` nonzero RPMs (`1..=65535`) refuse reboot (`NRC 0x13`) | `hsl::tests::proof_subfn_10_rpm_interlock_exhaustive` |
| Canary-guarded adversarial matrix across `0x02`/`0x03`/`0x04` never writes past `max_len` | `hsl::tests::proof_mem_subfns_never_overflow_pdu_buffer` |

## 5. Failure-Mode Analysis (FMEA) & Residual Risks

| Failure Mode | Effect | Mitigation / Residual Risk |
| :--- | :--- | :--- |
| Malformed/untrusted `0x02` write to critical RAM over OBD | ECU crash or unintended actuator command | **Intentional capability** required by SimosTools/VW_Flash. Do not expose OBD port to untrusted diagnostics. |
| Large `0x04` list or `0x03` read overflowing UDS PDU buffer | Memory corruption in UDS stack | Prevented by `u32` widened arithmetic and canary-verified bounds checks; returns `NRC 0xFF`. |
| Reboot requested while engine running | Engine stall in motion | Blocked by `engine_speed_n() != 0` check (exhaustively tested for all `1..=65535`). |
| Unaligned/invalid address in `0x02`/`0x03`/`0x04` | TriCore bus/access trap on host request | Caller (SimosTools/VW_Flash) is responsible for supplying valid readable/writable addresses; byte-granular access prevents alignment traps. |
| Physical CAN/UDS timing & logger compatibility | Dropped frames or timeouts | Requires physical bench/on-car testing with SimosTools & VW_Flash (see [Physical Test Inventory](../../README.md#physical-test-inventory)). |
