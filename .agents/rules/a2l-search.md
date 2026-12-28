---
trigger: always_on
description: Prevent catastrophic O(N^2) regex backtracking when searching large .a2l files
---

# Searching Large `.a2l` Files

The OEM `.a2l` files in `reference/` are 58–67 MiB with tens of thousands of `/begin ... /end` blocks.

- **NEVER** run a `re.S` (`DOTALL`) regex of the form `/begin ... .*? <target> .*? /end` across an `.a2l` file. `.*?` crosses `/end` boundaries and causes catastrophic `O(N²)` backtracking that pegs Python at 100% CPU for minutes/hours.
- **DO** locate the target address or symbol first, then extract its enclosing block:
  - **Shell**: `rg -i -B 5 -A 20 "<addr_or_symbol>" reference/<file>.a2l`
  - **Python (targeted)**: match the target with `re.finditer(r"<target>", text, re.I)` or `str.find()`, then slice from `text.rfind("/begin ", 0, pos)` to `text.find("/end ", pos)`.
  - **Python (batch)**: split once (`text.split("/begin ")`) or build a lookup `dict` in a single pass.
