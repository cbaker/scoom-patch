# Safety Proof Dossier — `immo_off` (Software Immobilizer Bypass)

- **Source:** [src/patches/immo_off/src/lib.rs](../../src/patches/immo_off/src/lib.rs)
- **Manifests:** [patch.s50.json](../../src/patches/immo_off/patch.s50.json) · [patch.a05.json](../../src/patches/immo_off/patch.a05.json)
- **Tracked Patches:** `patches/immo_off.stp` (`0xab5fa45b`) · `patches/immo_off_a05.stp` (`0x295f3852`)
- **Automated Verifier:** **PASS** (`ir`, `elf`, `stp`, `manifest` on `s50` and `a05`)

> [!WARNING]
> On **Simos 18.10 (`A05` / `SCGA050`)**, hook site `0x800BC6E8` and accessor RAM byte `0xD00116BA` are **structurally matched** against `S50` and have **not yet been verified on physical hardware**.

## 1. Safety Scope & Preserved OEM Protections

`immo_off` replaces a single `ld.bu d2,[a15]off` instruction inside an ASW immobilizer status-byte getter with a `j` to `scoom_immo_off_const`, returning the constant `0x58` (`88`) in `%d2`.

**Preserved OEM protections:**
- No other ASW logic, memory, or calibration is modified.
- Intended solely for bench ECUs, engine swaps, and dedicated motorsport builds where immobilizer matching is unavailable.

## 2. Hook-Site & TriCore EABI Proof

| Target | Hook Site (`ld.bu`) | Kind | Align | Stock Accessor RAM Byte | Status |
| :--- | :--- | :---: | :---: | :--- | :--- |
| `s50` (`SC800S50`) | `0x8011BC60` | `j` | 2 B | `0xD00107F6` | Address verified in `SC8S5031` |
| `a05` (`SCGA050`) | `0x800BC6E8` | `j` | 2 B | `0xD00116BA` | **Structurally matched; unverified physically** |

- `verify_proofs.py --mode=elf` proves `scoom_immo_off_const` is a **0-byte-stack leaf function** with **0 call instructions** ending in `ret`, preserving caller `%a11` and setting only `%d2 = 0x58`.

## 3. Machine-Code, Stack, & Memory Proof

| Target | `.text` | `.cal_cave` | `.patch_ram` | Max Stack | Internal CSA | Div (IR / TC) | FP / Panic / Traps |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `s50` | 8 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |
| `a05` | 8 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |

Verified disassembly (identical on `s50` and `a05`, 2 instructions + 2 B section padding):

```text
80131200 <scoom_immo_off_const>:
80131200: 3b 80 05 20  mov %d2,88  ; 0x58
80131204: 00 90        ret
```

## 4. Control-Logic & Interlock Proofs

| Invariant | Verification Test |
| :--- | :--- |
| Constant equals `0x58` (`88`) in both pure helper and `extern "C"` hook | `immo_off::tests::returns_immo_off_constant` |
| Leaf function, 0 B stack, 0 calls, `%a11` preserved | `tools/verify_proofs.py --mode=elf` |

## 5. Failure-Mode Analysis (FMEA) & Residual Risks

| Failure Mode | Effect | Mitigation / Residual Risk |
| :--- | :--- | :--- |
| `A05` hook site mismatch on physical hardware | Immobilizer remains active or wrong getter overridden | Explicitly flagged in docs & [Physical Test Inventory](../../README.md#physical-test-inventory); test on bench ECU before on-car use. |
| Anti-theft disabled | Engine starts without matched immobilizer key | **Intentional behavior** for bench/swap/motorsport ECUs only. |
