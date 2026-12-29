# Safety Proof Dossier — `free_sap` (Secondary Air Pump Disable)

- **Source:** [src/patches/free_sap/src/lib.rs](../../src/patches/free_sap/src/lib.rs)
- **Manifests:** [patch.s50.json](../../src/patches/free_sap/patch.s50.json) · [patch.a05.json](../../src/patches/free_sap/patch.a05.json)
- **Tracked Patches:** `patches/free_sap.stp` (`0x0d88337b`) · `patches/free_sap_a05.stp` (`0x3db91e5e`)
- **Automated Verifier:** **PASS** (`ir`, `elf`, `stp`, `manifest` on `s50` and `a05`)

## 1. Safety Scope & Preserved OEM Protections

`free_sap` replaces the Secondary Air Pump (SAP) output wrapper entry with a bare `ret` so `SAIR` logic never commands MSC1 DIO channel `0x2003` (`MSC1_DD` bit 3) on.

**Preserved OEM protections:**
- BSW initialization still calls the low-level DIO writer directly with `(0x2003, 0)`, keeping the SAP relay forced **off** at boot.
- Secondary Air Valve (`SAV`, via `lv_sav[0]`) is untouched.
- ASW state flags (`lv_sap`) and secondary air flow/pressure diagnostics and DTCs remain active.

## 2. Hook-Site & TriCore EABI Proof

| Target | Wrapper / Hook Site | Kind | Align | BSW Writer | Direct Callers (`SAIR`) | BSW Init Call |
| :--- | :--- | :---: | :---: | :--- | :--- | :--- |
| `s50` (`SC800S50`) | `0x800A6738` | `j` | 2 B | `0x800A7ADC` | `0x80107F02`, `0x808F8F20`, `0x808F9A30` | `0x800E0616` |
| `a05` (`SCGA050`) | `0x80096710` | `j` | 2 B | `0x8009978C` | `0x80987D06`, `0x809D9866` | `0x809A84DA` |

- `verify_proofs.py --mode=elf` proves `scoom_free_sap_noop` is a **0-byte-stack leaf function** with **0 call instructions** containing `ret` (`00 90`).
- Wrapper returns `void` (no caller inspects `%d2`), and neither wrapper has mid-function branch targets.

## 3. Machine-Code, Stack, & Memory Proof

| Target | `.text` | `.cal_cave` | `.patch_ram` | Max Stack | Internal CSA | Div (IR / TC) | FP / Panic / Traps |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :---: |
| `s50` | 4 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |
| `a05` | 4 B | 0 B | 0 B | 0 B | 0 | 0 / 0 | 0 / 0 / 0 |

Verified disassembly (identical on `s50` and `a05`, 1 instruction + 2 B section padding):

```text
80131200 <scoom_free_sap_noop>:
80131200: 00 90        ret
```

## 4. Control-Logic & Interlock Proofs

| Invariant | Verification Test |
| :--- | :--- |
| No-op accepts both off (`0`) and on (`1`) enable arguments without side effects | `free_sap::tests::noop_accepts_off_and_on_states` |
| Machine code reduces strictly to `ret` (`00 90`) with 0 B stack / 0 calls | `tools/verify_proofs.py --mode=elf` |

## 5. Failure-Mode Analysis (FMEA) & Residual Risks

| Failure Mode | Effect | Mitigation / Residual Risk |
| :--- | :--- | :--- |
| SAP DTCs triggered on pump-deleted vehicle | MIL / fault codes set | Expected; this patch only disables the relay command, not secondary air diagnostics. |
| Used on vehicle with intact emissions hardware | No secondary air injection during cold start | **Intended for pump-deleted setups.** Do not install where SAP operation is required. |
| Output left floating at boot | Unintended relay activation | BSW init writes `(0x2003, 0)` directly, bypassing the patched wrapper. |
