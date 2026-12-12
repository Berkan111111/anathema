// Helper dylib for narrow_ret_test.c: a private bool function the way each architecture builds it. The arm64e slice
// returns the value zero-extended in w0; the x86_64 slice writes only al and leaves junk in the rest of eax, which is
// what the real x86_64 IconServices does for _ISProcessIsRoot (sete al). Build:
// clang -arch arm64e -arch x86_64 -dynamiclib -O2 tests/narrow_ret_lib.c -install_name @rpath/libnr.dylib -o libnr.dylib
unsigned char nr_val;

void nr_set(int v) { nr_val = (unsigned char)v; }

#if defined(__x86_64__)
__asm__(".text\n.globl __ISProcessIsRoot\n__ISProcessIsRoot:\n"
        "\tmovl $0x12345600, %eax\n\tmovb _nr_val(%rip), %al\n\tretq\n");
#else
unsigned char _ISProcessIsRoot(void) { return nr_val; }
#endif
