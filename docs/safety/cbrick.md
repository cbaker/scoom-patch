# Safety Proof Dossier — `cbrick` (CBOOT Anti-Brick Crash Recovery)

- **Source:** [src/patches/cbrick/src/lib.rs](../../src/patches/cbrick/src/lib.rs)
- **Manifests:** [patch.s50.json](../../src/patches/cbrick/patch.s50.json) · [patch.a05.json](../../src/patches/cbrick/patch.a05.json)
- **Tracked Patches:** `patches/cbrick.stp` (`0x2085c51b`) · `patches/cbrick_a05.stp` (`0x22a18a6b`)
- **Automated Verifier:** **PASS** (`ir`, `elf`, `stp`, `manifest` on `s50` and `a05`)

## 1. Safety Scope & Preserved OEM Protections

`cbrick` intercepts CBOOT's application/calibration block-validity check and reads the persistent reset-reason byte at offset `+5` of the boot-shared reset-info struct in uncached LMU RAM. If the previous reset was abnormal (`reset_reason >= 0xA4`), it forces the validity return value to `0` so the ECU stays in OBD/UDS-recoverable bootloader mode instead of boot-looping into a crashing ASW.

**Preserved OEM protections:**
- Always executes the stock block-validity routine (`STOCK_CBOOT_VALIDATE_BLOCKS_ADDR`) with the original `boot_arg` before inspecting `reset_reason`.
- Normal power-on and controlled software resets (`0x00..=0xA3`, including `0x02`, `0x12`, `0xA2`) pass the stock return value straight through unmodified.
- Code cave is **explicitly pinned inside blank CBOOT flash** so bootloader recovery remains completely self-contained even if ASW flash is erased or corrupted.

## 2. Hook-Site & TriCore EABI Proof

| Target | Hook Site | Kind | Align | Stock Callee | Reset Reason (`LMU_RAM`) | Fatal Min | Pinned CBOOT Cave |
| :--- | :--- | :---: | :---: | :--- | :--- | :---: | :--- |
| `s50` (`SC800S50`) | `0x8001E58C` | `call` | 2 B | `0x8001E9C4` | `0xB000003D` | `>= 0xA4` | `0x80036E00` (`max 0x1000`) |
| `a05` (`SCGA050`) | `0x80801A3C` | `call` | 2 B | `0x80801E4C` | `0xB0003D3D` | `>= 0xA4` | `0x80818D00` (`max 0x1000`) |

- Signature: `extern "C" fn scoom_cbrick_validate_blocks(boot_arg: u32) -> u32` matches stock TriCore EABI `(d4) -> d2`.
- `verify_proofs.py --mode=stp` confirms `cbrick` is the **only** patch permitted inside CBOOT and reports `CODE=pinned` on both targets.
- Both caves sit well clear of CBOOT's `0x600`-byte signature trailer (`0x8003FA00..0x80040000` on `s50`, `0x8081FA00..0x80820000` on `a05`).

## 3. Machine-Code, Stack, & Memory Proof

| Target | `.text` | `.cal_cave` | `.patch_ram` | Max Stack | Internal CSA | Div (IR / TC) | FP / Panic / Traps |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `s50` | 20 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |
| `a05` | 28 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |

Verified `s50` disassembly (`scoom_cbrick_validate_blocks`, 5 instructions):

```text
80036e00 <scoom_cbrick_validate_blocks>:
80036e00: ed 80 e2 f4  calla 8001e9c4     ; stock block validation (boot_arg in d4 -> d2)
80036e04: 05 b3 3d 04  ld.bu %d3,b000003d ; read uncached LMU reset-reason byte
80036e08: 8b 43 6a 32  lt.u  %d3,%d3,164  ; d3 = (reset_reason < 0xA4)
80036e0c: ab 02 80 23  sel   %d2,%d3,%d2,0; return stock result if normal, else 0
80036e10: 00 90        ret
```

On `a05`, GCC emits `movh.a %a2` + `lea %a2` + `calli %a2` to call `0x80801E4C`, followed by the same branchless `ld.bu` / `lt.u` / `sel` / `ret` sequence.

## 4. Control-Logic & Interlock Proofs

| Invariant | Verification Test |
| :--- | :--- |
| Verified `s50`/`a05` CBOOT addresses & threshold match | `cbrick::tests::target_cboot_constants_match_verified_addresses` |
| `should_force_cboot_recovery(r, 0xA4) == (r >= 0xA4)` for all `r in 0..=255` | `cbrick::tests::threshold_boundary_exhaustive` |
| Normal resets (`0x00, 0x02, 0x12, 0xA2, 0xA3`) forward `boot_arg` & preserve stock `0`/`1` | `cbrick::tests::normal_resets_preserve_stock_validation_and_forward_boot_arg` |
| Fatal resets (`0xA4, 0xA5, 0xA6, 0xA7, 0xF0, 0xFF`) force `0` even if blocks valid | `cbrick::tests::fatal_resets_force_invalid_even_when_blocks_are_valid` |

## 5. Failure-Mode Analysis (FMEA) & Residual Risks

| Failure Mode | Effect | Mitigation / Residual Risk |
| :--- | :--- | :--- |
| ASW flash erased or corrupt | Standard recovery path unreachable | CBOOT cave is pinned inside CBOOT (`CODE=pinned`), so `cbrick` remains intact and runnable. |
| Transient abnormal reset (`>= 0xA4`) | ECU holds in CBOOT instead of auto-starting | Intended fail-safe behavior; clear via OBD/UDS or power cycle once fault is resolved. |
| Unverified LMU reset-reason semantics on a different SW variant | False hold-in-boot or missed recovery | Tracked `.stp` files are restricted to `SC800S50` / `SCGA050`; requires bench reset-injection testing (see [Physical Test Inventory](../../README.md#physical-test-inventory)). |
