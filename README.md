# simos-says

> *"Simos says: switch maps, hold boost, don't melt a piston."*

A clean-room reverse-engineering and custom-patch workspace for **Continental Simos 18** ECUs (starting with `5G0906259L__0002`, S50 box code), aimed at authoring custom ECU patches.

## Repository Layout

- `firmware/stock/` — Unmodified stock ECU binary (`5G0906259L__0002.bin`) used as the Ghidra analysis baseline and patch target.
- `ghidra/` — Ghidra scripts, notes, memory maps, and analysis exports (`.gpr`/`.rep` project files are gitignored).
- `src/` — Custom TriCore code / assembly for injected routines.
- `patches/` — Generated custom patch files and definitions.
