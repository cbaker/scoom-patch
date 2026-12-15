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

/* `llvm-cbe` emits `UCHAR0`/`USHRT0`/`UINT0`/`ULONG0`/`ULLONG0` for `@llvm.usub.sat.*` */
#ifndef UCHAR0
#define UCHAR0 ((uint8_t)0)
#endif
#ifndef USHRT0
#define USHRT0 ((uint16_t)0)
#endif
#ifndef UINT0
#define UINT0 ((uint32_t)0)
#endif
#ifndef ULONG0
#define ULONG0 (0UL)
#endif
#ifndef ULLONG0
#define ULLONG0 (0ULL)
#endif

/* `llvm-cbe` lowers `@llvm.umul.with.overflow.i*` to `LLVMMul_uov(bits, &a, &b, &res)` */
static inline unsigned char LLVMMul_uov(
    unsigned bits,
    const void *pa,
    const void *pb,
    void *pres
) {
    if (bits == 8) {
        uint16_t full = (uint16_t)(*(const uint8_t *)pa) * (uint16_t)(*(const uint8_t *)pb);
        *(uint8_t *)pres = (uint8_t)full;
        return (unsigned char)(full > 0xFFu);
    } else if (bits == 16) {
        uint32_t full = (uint32_t)(*(const uint16_t *)pa) * (uint32_t)(*(const uint16_t *)pb);
        *(uint16_t *)pres = (uint16_t)full;
        return (unsigned char)(full > 0xFFFFu);
    } else if (bits == 32) {
        uint64_t full = (uint64_t)(*(const uint32_t *)pa) * (uint64_t)(*(const uint32_t *)pb);
        *(uint32_t *)pres = (uint32_t)full;
        return (unsigned char)(full > 0xFFFFFFFFULL);
    } else {
        uint64_t a = *(const uint64_t *)pa;
        uint64_t b = *(const uint64_t *)pb;
        uint64_t r = a * b;
        *(uint64_t *)pres = r;
        return (unsigned char)(a != 0 && (r / a) != b);
    }
}

#endif /* SCOOM_CBE_COMPAT_H */
