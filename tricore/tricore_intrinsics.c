/* Freestanding TriCore TC1791 runtime helpers & intrinsics for Rust->C patches.
 *
 * Compiled alongside the transpiled C file with:
 *   tricore-elf-gcc -mcpu=tc1791 -ffreestanding -nostdlib -Os ...
 */

#include <stddef.h>
#include <stdint.h>

/* Minimal freestanding memory builtins in case GCC emits libcalls under -nostdlib */
void *memcpy(void *dst, const void *src, size_t n) {
    uint8_t *d = (uint8_t *)dst;
    const uint8_t *s = (const uint8_t *)src;
    for (size_t i = 0; i < n; ++i) {
        d[i] = s[i];
    }
    return dst;
}

void *memset(void *dst, int c, size_t n) {
    uint8_t *d = (uint8_t *)dst;
    uint8_t v = (uint8_t)c;
    for (size_t i = 0; i < n; ++i) {
        d[i] = v;
    }
    return dst;
}

int memcmp(const void *a, const void *b, size_t n) {
    const uint8_t *pa = (const uint8_t *)a;
    const uint8_t *pb = (const uint8_t *)b;
    for (size_t i = 0; i < n; ++i) {
        if (pa[i] != pb[i]) {
            return (int)pa[i] - (int)pb[i];
        }
    }
    return 0;
}

#ifdef __TRICORE__
/* TriCore-specific synchronization / interrupt helpers callable via `extern "C"` from Rust */
void simos18_isync(void) {
    __asm__ volatile("isync" ::: "memory");
}

void simos18_dsync(void) {
    __asm__ volatile("dsync" ::: "memory");
}

void simos18_disable_irq(void) {
    __asm__ volatile("disable" ::: "memory");
}

void simos18_enable_irq(void) {
    __asm__ volatile("enable" ::: "memory");
}
#endif
