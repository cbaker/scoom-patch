/* Force-included compatibility header for compiling llvm-cbe generated C
 * with `tricore-elf-gcc -ffreestanding -nostdlib -mcpu=tc1791`.
 */
#ifndef SCOOM_CBE_COMPAT_H
#define SCOOM_CBE_COMPAT_H

#include <stdint.h>
#include <stddef.h>
/* Note: <stdbool.h> is intentionally omitted because llvm-cbe emits its own
 * `typedef unsigned char bool;` under C99/C11 (`-std=gnu11`).
 */

/* llvm-cbe occasionally emits __builtin_alloca or expects alloca() */
#ifndef alloca
#define alloca(size) __builtin_alloca(size)
#endif

/* TriCore GCC freestanding builds do not provide POSIX/hosted <stdlib.h> */
#ifndef __TRICORE_FREESTANDING_COMPAT__
#define __TRICORE_FREESTANDING_COMPAT__
#endif

#endif /* SCOOM_CBE_COMPAT_H */
