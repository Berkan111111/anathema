// A bool returned by a native x86_64 callee in al only. Apple arm64 callers treat a bool return as a full 32-bit w0
// (`bl _ISProcessIsRoot; cbz w0` in iconservicesagent's listener:shouldAcceptNewConnection:, which therefore rejected
// every client and left the Dock icons empty), so the bridge must zero-extend what the import returns. libnr's x86_64
// slice leaves 0x123456xx in eax; each wrapper below tests the whole of w0 on purpose. Every line must match the
// native run (0 0 / 1 1). Build and run, in a directory with libnr.dylib built from narrow_ret_lib.c:
// clang -arch arm64e -O2 tests/narrow_ret_test.c -L. -lnr -Wl,-rpath,@executable_path -o nrt
// m27aot nrt -o nrt.x86 --work nrt.work; arch -x86_64 ./nrt.x86; ./nrt
#include <stdio.h>

extern void nr_set(int v);
extern int t_cbz(void);
extern int t_cmp1(void);

// t_cbz: 0 when `cbz w0` falls through (callee returned 0), else 1; t_cmp1: 1 only when w0 == 1
__asm__(".text\n.p2align 2\n.globl _t_cbz\n_t_cbz:\n"
        "\tstp x29, x30, [sp, #-16]!\n\tmov x29, sp\n\tbl __ISProcessIsRoot\n"
        "\tcbz w0, 1f\n\tmov w0, #1\n\tb 2f\n1:\tmov w0, #0\n2:\tldp x29, x30, [sp], #16\n\tret\n"
        ".globl _t_cmp1\n_t_cmp1:\n"
        "\tstp x29, x30, [sp, #-16]!\n\tmov x29, sp\n\tbl __ISProcessIsRoot\n"
        "\tcmp w0, #1\n\tcset w0, eq\n\tldp x29, x30, [sp], #16\n\tret\n");

int main(void) {
  nr_set(0);
  printf("false cbz %d cmp %d\n", t_cbz(), t_cmp1());
  nr_set(1);
  printf("true cbz %d cmp %d\n", t_cbz(), t_cmp1());
  return 0;
}
