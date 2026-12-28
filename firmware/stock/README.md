# Stock ECU Firmware (`firmware/stock/`)

OEM stock ECU firmware binaries are **not distributed** in this repository and are gitignored (`firmware/stock/*.bin`).

## Placement

To build, inspect, or inject patches for real ECUs (or bootstrap the Ghidra project), place your own unmodified flat 4 MiB Infineon TriCore TC1791 dumps here:

- `firmware/stock/5G0906259L__0002.bin` — Simos 18.1 (`SC800S50`, 4 MiB)
- `firmware/stock/8V0906259Q__0002.bin` — Simos 18.10 (`SCGA050`, 4 MiB)

You can also pass a different path explicitly without placing files here:

- `./tools/build_patch.sh <patch> --target=<s50|a05> --stock=<path/to/stock.bin>`
- `cargo run --release -p stp -- <command> --stock <path/to/stock.bin> ...`

## Offline / CI Testing Without OEM Firmware

To generate a synthetic 4 MiB dummy image (containing zero OEM bytes) for build and `stp` testing:

```bash
python3 tools/make_synthetic_stock.py --target s50 --out build/synthetic_s50.bin
python3 tools/make_synthetic_stock.py --target a05 --out build/synthetic_a05.bin
```
