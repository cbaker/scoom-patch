#!/usr/bin/env python3
"""Generate a synthetic 4 MiB TC1791 flash image for CI and offline testing.

The image contains zero OEM bytes: it is filled with 0xA5 and carved with
0x00 blank regions matching the flash-cave layout expected by `stp find-cave`,
`stp pack`, and `stp inject` for Simos 18.1 (S50 / SC800S50) and Simos 18.10
(A05 / SCGA050).
"""

from __future__ import annotations

import argparse
from pathlib import Path

IMAGE_SIZE = 0x0040_0000  # 4 MiB flat TC1791 PFLASH dump
FILL_BYTE = 0xA5

# File-offset (start, end) blank (0x00) cave regions per target.
# Mapping: PFLASH0 0x80000000..0x801FFFFF -> file 0x000000..0x1FFFFF
#          PFLASH1 0x80800000..0x809FFFFF -> file 0x200000..0x3FFFFF
SYNTHETIC_CAVES: dict[str, list[tuple[int, int]]] = {
    "s50": [
        (0x036E00, 0x037E00),  # cbrick pinned CBOOT cave (0x80036E00..0x80037E00)
        (0x131100, 0x13FA00),  # ASW1 trailing cave (0x80131100..0x8013FA00)
        (0x1FE000, 0x1FFA00),  # ASW2 trailing cave (0x801FE000..0x801FFA00, above multimap hook 0x801FB5C2)
        (0x278000, 0x27FA00),  # CAL trailing cave (0x80878000..0x8087FA00)
        (0x2F0000, 0x2FFA00),  # ASW3 trailing cave (0x808F0000..0x808FFA00)
    ],
    "a05": [
        (0x0F0000, 0x0FFA00),  # ASW1 trailing cave (0x800F0000..0x800FFA00)
        (0x1F0000, 0x1FFA00),  # ASW2 trailing cave (0x801F0000..0x801FFA00)
        (0x218D00, 0x219D00),  # cbrick pinned CBOOT cave (0x80818D00..0x80819D00)
        (0x2B0000, 0x2BFA00),  # CAL trailing cave (0x808B0000..0x808BFA00)
        (0x3E0000, 0x3FFA00),  # ASW3 trailing cave (0x809E0000..0x809FFA00)
    ],
}


def build_synthetic_image(target: str) -> bytearray:
    buf = bytearray([FILL_BYTE]) * IMAGE_SIZE
    for start, end in SYNTHETIC_CAVES[target]:
        if not (0 <= start < end <= IMAGE_SIZE):
            raise ValueError(f"Invalid cave range 0x{start:06x}..0x{end:06x} for {target}")
        buf[start:end] = b"\x00" * (end - start)
    return buf


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Generate a synthetic 4 MiB TC1791 dummy stock firmware image."
    )
    parser.add_argument(
        "--target",
        required=True,
        choices=sorted(SYNTHETIC_CAVES.keys()),
        help="Target ECU generation layout (s50 or a05).",
    )
    parser.add_argument(
        "--out",
        required=True,
        type=Path,
        help="Output path for the synthetic .bin image.",
    )
    args = parser.parse_args()

    image = build_synthetic_image(args.target)
    args.out.parent.mkdir(parents=True, exist_ok=True)
    args.out.write_bytes(image)
    print(f"Wrote synthetic {args.target} stock image: {args.out} ({len(image)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
