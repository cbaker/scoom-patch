# Scoom-Patch Catalog (`src/patches/`)

This document covers every clean-room `#![no_std]` Rust patch crate in [`src/patches/`](src/patches/), targeting **Continental Simos 18.1** (`s50` / `SC800S50` / `5G0906259L__0002`) and **Simos 18.10** (`a05` / `SCGA050` / `8V0906259Q__0002`).

> **New to ECU patching jargon?** See [glossary.md](glossary.md) for plain-English definitions of code caves, cal caves, hooks, hunks, `DSPR`/`LMU`, `UDS`, `Q7`/`Q8` fixed-point math, and our Rust-to-TriCore pipeline.

---

## Why `scoom-patch` Beats the Public Freeware Patches

Every patch here was written from scratch in `#![no_std]` Rust and compiled into relocatable **Scoom Patch (`.stp` v2)** artifacts. Compared to the older public freeware binary patches floating around the community, this suite gives you:

- **Auditable source code & 71 host unit tests:** Zero mystery binary blobs. Core math, target tables, state machines, and boundary checks are tested natively (`16` tests in `simos18`, `24` in `stp`, and `31` across the 7 patch crates).
- **True relocatable `.stp` v2 & conflict-free stacking:** Preserved ELF relocation tables (`-Wl,--gc-sections,-q`) let `stp inject` dynamically place and stack multiple patches into one binary without colliding on hardcoded flash caves. `stp` also guards partition signature/CRC trailers (`0xXXFA00–0xXXFFFF`), checks install state (`stp check`), and cleanly uninstalls individual patches (`stp remove`) without disturbing others.
- **Embedded `cal_defs` & auto-generated TunerPro `.xdf` / `.xml`:** No mismatched community XDFs or manual offset math when caves move. Whenever a patch includes calibration data, `stp inject` emits ready-to-tune definitions synced directly to the relocated `CAL_CAVE`.
- **One codebase for Simos 18.1 & Simos 18.10 (`ActiveTarget`):** Each crate resolves verified target addresses, RAM domains (`DSPR` vs. `LMU`), and OEM table dimensions (`16×16` vs. `18×16`) at compile time from `src/simos18/`.
- **Protected community logger RAM:** `stp` blacklists the SimosTools / `VW_Flash` high-speed logger descriptor buffer (`0xB001E700–0xB001FF00` and cached mirror `0x9001E700–0x9001FF00`) so stateful patches can never stomp on live OBD logging.
- **Stock-byte verification & CRC32 integrity:** Every hunk records expected stock bytes and every `.stp` carries an IEEE CRC32 payload checksum, so `stp` refuses to corrupt the wrong software edition or a partially modified file.

---

## At a Glance

| Patch Crate | Targets | Hooks | Total Patched Bytes (Code + Cal) | `CAL_CAVE` | `PATCH_RAM` | Relocation | Artifacts |
| :--- | :--- | :--- | :--- | :--- | :--- | :--- | :--- |
| **`multimap`** | `s50`, `a05` | 20 (`call`, `ptr32`) | `8,204 B` S50 / `8,256 B` A05 (22 hunks; `~6.2 KiB` code, `~1.9 KiB` cal) | Yes (`88` XDF defs) | `0xD000F900` (`0x300` B) | Auto-relocatable (`323` relocs) | `patches/multimap.stp`, `patches/multimap_a05.stp` |
| **`hsl`** | `s50`, `a05` | 1 (`ptr32`) | `600 B` S50 (`596 B` code) / `608 B` A05 (`604 B` code) (2 hunks) | None | None | Auto-relocatable (`37` relocs) | `patches/hsl.stp`, `patches/hsl_a05.stp` |
| **`swg`** | `s50`, `a05` | 2 (`call`) | `44 B` S50 (`36 B` code) / `40 B` A05 (`32 B` code) (3 hunks) | None | None | Auto-relocatable | `patches/swg.stp`, `patches/swg_a05.stp` |
| **`cbrick`** | `s50`, `a05` | 1 (`call`) | `24 B` S50 (`20 B` code) / `32 B` A05 (`28 B` code) (2 hunks) | None | None | Pinned in CBOOT (`0x80036E00` / `0x80818D00`) | `patches/cbrick.stp`, `patches/cbrick_a05.stp` |
| **`cop_off`** | `s50`, `a05` | 1 (`j`) | `28 B` (`24 B` code) (2 hunks) | None | None | Auto-relocatable | `patches/cop_off.stp`, `patches/cop_off_a05.stp` |
| **`free_sap`** | `s50`, `a05` | 1 (`j`) | `8 B` (`4 B` cave; `2 B` `ret`) (2 hunks) | None | None | Auto-relocatable | `patches/free_sap.stp`, `patches/free_sap_a05.stp` |
| **`immo_off`** | `s50`, `a05`* | 1 (`j`) | `12 B` (`8 B` cave) (2 hunks) | None | None | Auto-relocatable | `patches/immo_off.stp`, `patches/immo_off_a05.stp` |

*\*`immo_off` on `a05` is structurally matched from `s50` and has not yet been verified on-car.*

---

## Patch Details

### 1. `multimap` — Multi-Map Switching, Flex Fuel, & Quiet Non-SCC Rolling Antilag
**Path:** [`src/patches/multimap/`](src/patches/multimap/) · **Tests:** `14`

- **What it does:**
  - **5-slot map switching:** Cruise-control stalk menu (`CANCEL/OFF` or `RESUME` hold trigger, debounced `UP`/`DOWN`/`SET`, auto-commit timeout) with cluster tachometer needle slot readout (`NDispOptm_n_VW`) and persistent NVM storage in spare halfword `+40` of the stock 104-byte NVM block (tagged `0xA500 | slot`).
  - **5-channel ethanol flex fuel:** Reads ethanol content (`fac_afu_ratio`, `0..=128`) every 10 ms through five independent 8-point Q7 weight curves feeding signed offset-binary adders for `put_sp` (`N × gear` boost ceiling + adder), `ign` (`ip_iga_bas` / `ip_iga_bas_cmb_mod_cor`), `lambda` (`ip_lamb_bas_hpdi` / `ip_lamb_bas_mpi`), `mpi` (`ip_fac_opp_mpi_2_pls_1(_max)`), and `ign_temp_pos_fac` (`ip_iga_bas_temp_pos_fac` IAT ignition pull multiplier), each gated by per-map enable flags (`25` named toggles).
  - **Quiet dual-loop non-SCC rolling antilag (RAL):** No spark or cylinder cuts. Combines a 10 ms slow PI throttle loop (`tqi_sp_slow`, clearing the forced-WOT bypass gate `lv_prs_thr_sp_1_ena` so the throttle blade modulates boost) with a crank-sync fast ignition-retard loop (`iga_av` vs. turbine-inlet EGT `teg_tur_up` + proportional RPM-error trim), RPM-indexed `put_sp` pre-spool, optional rich `lambda_ceiling`, misfire-detection inhibit (`lv_inh_app_det_mis`), optional 2.5 Hz MIL blink (`lv_mil`), and full safety/thermal/timeout/cooldown interlocks. Disabled by default and enableable per map slot.
- **How it beats the public freeware multi-map / flex-fuel patch:**
  - **~30% smaller and far less fragmented:** `22` clean hunks (`8,204 B` S50 / `8,256 B` A05) with a single contiguous code cave and single contiguous cal cave—compared to **38–40 scattered hunks (`~11.4–11.7 KiB`)** across the public freeware multi-map/flex-fuel patch, which sprays tiny cal fragments across `PFLASH1` and breaks easily when stacked.
  - **Includes real dual-loop rolling antilag:** Not only matches core map switching and flex blending, it adds a quiet non-SCC RAL controller hardened specifically for max-boost / mooned-torque tunes (bumpless slow-PI init from physical `tqi_bas`, WOT bypass-gate override, and asymmetric downward slew limiting to keep the diverter valve seated).
  - **Zero XDF drift:** Embeds **`88` TunerPro `cal_defs`** per target—wired to stock OEM RPM/MAF axes, explicit `<rangelow>`/`<rangehigh>` bounds, organized categories (`Switching`, `Flex Fuel`, `Map 1–5`), and per-map flex toggles—automatically relocated whenever `CAL_CAVE` moves.
  - **Hardened state & cross-generation correctness:** Guards uninitialized `(NOLOAD)` DSPR RAM with `STATE_MAGIC` (`"SCMM"`), tags NVM writes with `0xA500`, automatically sizes `ign_adder` to `16×16` (`s50`) or `18×16` (`a05`), and ships with `14` unit tests covering switching, NVM, flex blending, and RAL state transitions.

---

### 2. `hsl` — High-Speed Logger over UDS `0x3E`
**Path:** [`src/patches/hsl/`](src/patches/hsl/) · **Tests:** `7`

- **What it does:**
  - Replaces the UDS `0x3E` (`TesterPresent`) dispatch-table `ptr32` (`0x80056240` on `s50`, `0x80035104` on `a05`).
  - Preserves standard `TesterPresent` (`len == 2`, `subfn == 0x00` → positive response, else NRC `0x12`) and implements custom subfunctions:
    - `0x01`: query max UDS PDU buffer length.
    - `0x02`: write memory block.
    - `0x03`: read memory block.
    - `0x04`: scatter/gather list read using 5-byte `[size: u8, addr_be32]` descriptors (compatible with SimosTools / `VW_Flash`).
    - `0x10 0x02`: write CBOOT programming-session magic (`0xE2` / `0x1D`) to LMU RAM and invoke stock SW reset (`0x0D01`), safety-interlocked to `n == 0` RPM.
- **How it beats the public freeware high-speed logger patch:**
  - **Auto-relocatable instead of tail-pinned:** Ships with `37` preserved relocations so `stp inject` can slide it into any free ASW cave without colliding with other patches—unlike the public freeware high-speed logger patch, which hardcodes a fixed address near the end of `PFLASH0`.
  - **Overflow & ABI hardened:** Uses explicit `u32` arithmetic to prevent `0xFFFF` read-length wraparound overflows, enforces strict PDU buffer bounds checks, and asserts `UdsContext` / `UdsMsg` struct field offsets at compile time on 32-bit targets with `offset_of!`.
  - **Ecosystem-safe by design:** Paired with `stp`'s reserved-RAM blacklist for `0xB001E700–0xB001FF00` (and cached mirror `0x9001E700–0x9001FF00`) so stacking stateful patches can never corrupt live logger descriptor lists.

---

### 3. `swg` — Simple Wastegate (`RPM × put_sp`)
**Path:** [`src/patches/swg/`](src/patches/swg/) · **Tests:** `2`

- **What it does:**
  - Hooks the two `SRV_AXIS_LOOKUP_U16` calls feeding the stock 16×10 wastegate precontrol map (`ip_fac_bpa_sp[0..1]`) in `CHRG_Turbocharger_turbine_control`.
  - Replaces the modeled turbine mass-flow inputs (`fac_1_put_ad` and `fac_2_put_ad`) directly with engine speed `n` (RPM) and boost setpoint `put_sp`.
  - Leaves stock axis clamping, downstream WG position control, and VVL dual-table switching (`ip_fac_bpa_sp[0]` / `[1]`) completely untouched. Requires zero `CAL_CAVE` and zero `PATCH_RAM`.
- **How it beats the public freeware simple wastegate patch:**
  - **Portable, zero-overhead tail-call stubs:** Uses clean `call` hooks into relocatable Rust stubs compiled with `-foptimize-sibling-calls`, producing tight `ja` tail-jumps into `SRV_AXIS_LOOKUP_U16` (`36 B` S50 / `32 B` A05) with **zero extra CSA stack frames**.
  - **No fragile raw-instruction edits:** Avoids hand-patched register/displacement opcodes tied to one specific stock layout; `ActiveTarget` cleanly handles both S50 `DSPR` (`0xD001xxxx`) and A05 `LMU` (`0xB000xxxx`) signal addresses.

---

### 4. `cbrick` — CBOOT Anti-Brick Crash Recovery
**Path:** [`src/patches/cbrick/`](src/patches/cbrick/) · **Tests:** `4`

- **What it does:**
  - Hooks CBOOT's app/cal block-validity check (`0x8001E58C` on `s50`, `0x80801A3C` on `a05`) and reads the persistent boot-shared reset-reason byte in uncached LMU RAM (`0xB000003D` on `s50`, `0xB0003D3D` on `a05`).
  - Normal power-on and controlled SW resets (`< 0xA4`) pass the stock validity result straight through.
  - Abnormal/fatal resets (`>= 0xA4`, covering CPU traps `0xA4`, HW/SCU/watchdog traps `0xA5`, and fatal SW resets `0xA6`/`0xA7`/`0xF0`) force `0`, keeping the ECU safely in CBOOT bootloader mode for OBD/UDS recovery instead of boot-looping into a broken ASW.
- **How it beats the public freeware anti-brick recovery patch:**
  - **Clean aligned hook & cave:** Uses a standard 4-byte `call` hook and a 4-byte-aligned pinned CBOOT cave (`20 B` S50 at `0x80036E00` / `28 B` A05 at `0x80818D00`) instead of a 2-byte partial displacement overwrite jumping into an unaligned cave.
  - **Self-contained CBOOT placement:** Deliberately pinned inside blank CBOOT flash so recovery still runs even if ASW is completely erased.
  - **Exhaustively tested:** Unit tests verify all 256 possible `u8` reset-reason values (`0x00..=0xFF`) across both valid and invalid stock block states.

---

### 5. `cop_off` — Catalyst Overheating Prevention Torque-Limit Bypass
**Path:** [`src/patches/cop_off/`](src/patches/cop_off/) · **Tests:** `2`

- **What it does:**
  - Drops torque-based Catalyst Overheating Prevention (`tqi_teg_max_cop`)—and on Simos 18.10, particulate-filter overheating prevention (`tqi_teg_max_cop_pf_gsl`)—from the exhaust OHP torque-limit coordinator (`tqi_max_ohp`).
  - Leaves turbine overheating protection (`tqi_teg_max_tur`), fuel-enrichment OHP (`lamb_ohp`), and the earlier `lv_tqi_ohp` flag logic fully active.
  - Eliminates the Simos 18.1 (`s50`) `pow_max_cop` `u16` ceiling (`65535` = `439.22 kW` / ~589 indicated hp), which silently clamps torque above ~4096 RPM even when `lv_tqi_cop == 0`.
- **How it beats the public freeware catalyst OHP bypass:**
  - **Surgical 4-byte `j` tail-jump vs. 14-byte inline overwrite:** Redirects cleanly into a `24 B` relocatable Rust function that copies `tqi_teg_max_tur` → `tqi_max_ohp` and returns directly to the coordinator's caller via preserved `a11`, instead of overwriting 14 bytes inline with NOPs.
  - **Verifiable & cleanly removable:** Packaged as `.stp` v2 with full stock-byte checking, CRC32 integrity, `stp check`, and `stp remove` support across both `s50` and `a05`.

---

### 6. `free_sap` — Secondary Air Pump Output Detach
**Path:** [`src/patches/free_sap/`](src/patches/free_sap/) · **Tests:** `1`

- **What it does:**
  - Replaces the Secondary Air Pump (SAP) output wrapper entry (`0x800A6738` on `s50`, `0x80096710` on `a05`) with a `j` hook to a bare `ret` no-op (`00 90`).
  - Disconnects `SAIR` logic from the low-level BSW DIO/MSC smart power-stage writer for channel `0x2003` (`MSC1_DD` bit 3). Because BSW init drives channel `0x2003` low directly at boot, the SAP relay stays off permanently.
  - Leaves ASW RAM flag `lv_sap`, the Secondary Air Valve (`SAV`, `lv_sav[0]`), and secondary air diagnostics/DTCs untouched.
- **How it beats the public freeware secondary air pump disable:**
  - **Proper `.stp` v2 packaging & auditability:** Instead of an unverified 2-byte raw hex poke in the middle of ASW, `free_sap` is a documented Rust crate built into an 8-byte relocatable `.stp` v2 patch (`j` hook + `4 B` cave holding `2 B` `ret`) with stock-byte verification, CRC32 checksum, unified `s50`/`a05` support, and one-command `stp check` / `stp remove`.

---

### 7. `immo_off` — Immobilizer Bypass
**Path:** [`src/patches/immo_off/`](src/patches/immo_off/) · **Tests:** `1`

- **What it does:**
  - Hooks an ASW RAM-byte getter that feeds immobilizer status checks (`0x8011BC60` on `s50` reading `0xD00107F6`; `0x800BC6E8` on `a05` reading `0xD00116BA`, structurally matched and unverified on-car).
  - Replaces the `ld.bu` instruction with a `j` tail-jump returning the constant `0x58` (`88`) in `d2` via preserved `a11`. Intended for bench testing, engine swaps, and motorsport ECUs.
- **How it beats the public freeware immobilizer bypass:**
  - **Clean, inspectable, reversible:** Replaces an opaque 4-byte inline hex edit with an auditable `#![no_std]` Rust crate and a `12 B` relocatable `.stp` v2 patch (`j` hook + `8 B` cave) backed by stock-byte verification, CRC32 integrity, and clean `stp remove`.

---

## Quick Usage (`stp` CLI)

```bash
# Inspect any patch and verify it matches stock firmware
cargo run --release -p stp -- inspect patches/multimap.stp

# Stack multiple patches into one binary with dynamic cave relocation + auto-generated XDF
cargo run --release -p stp -- inject \
  patches/cbrick.stp \
  patches/hsl.stp \
  patches/swg.stp \
  patches/cop_off.stp \
  patches/multimap.stp \
  -o build/patched.bin \
  --emit-xml build/patched.xml \
  --emit-cal-map build/cal_map.json

# Verify which patches are installed in a binary (handles relocated .stp v2)
cargo run --release -p stp -- check patches/hsl.stp patches/multimap.stp --bin build/patched.bin

# Cleanly remove a single patch without disturbing the rest of the stack
cargo run --release -p stp -- remove patches/cop_off.stp --bin build/patched.bin -o build/unpatched.bin
```
