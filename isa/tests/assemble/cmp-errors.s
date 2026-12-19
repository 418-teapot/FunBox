# RUN: printf 'p0 = cmp.oeq r1, r2 : u64 # expected-error {{the condition "oeq" is not supported here}}\n' > %t.1.s
# RUN: %fun-as --verify-diagnostics %t.1.s -o %t.1.bin
# RUN: test ! -e %t.1.bin

# RUN: printf 'p0 = cmp.uno r1, 0x10 : s32 # expected-error {{the condition "uno" is not supported here}}\n' > %t.2.s
# RUN: %fun-as --verify-diagnostics %t.2.s -o %t.2.bin
# RUN: test ! -e %t.2.bin

# RUN: printf 'p0 = cmp.eq r1, r2 : f32 # expected-error {{the condition "eq" is not supported here}}\n' > %t.3.s
# RUN: %fun-as --verify-diagnostics %t.3.s -o %t.3.bin
# RUN: test ! -e %t.3.bin

# RUN: printf 'p0 = cmp.lt r1, 0x10 : f8e8m0fnu # expected-error {{the condition "lt" is not supported here}}\n' > %t.4.s
# RUN: %fun-as --verify-diagnostics %t.4.s -o %t.4.bin
# RUN: test ! -e %t.4.bin

# RUN: printf 'p0 = cmp.eq r1, r2 : bool # expected-error {{the type "bool" is not supported here}}\n' > %t.5.s
# RUN: %fun-as --verify-diagnostics %t.5.s -o %t.5.bin
# RUN: test ! -e %t.5.bin

# RUN: printf 'p0 = cmp.bogus r1, r2 : u64 # expected-error {{the ISA has no condition "bogus"}}\n' > %t.6.s
# RUN: %fun-as --verify-diagnostics %t.6.s -o %t.6.bin
# RUN: test ! -e %t.6.bin

# RUN: printf 'p0 = cmp.oeq r1, 0x10 : u64\n' > %t.col.s
# RUN: %not %fun-as %t.col.s -o %t.col.bin 2>&1 | %FileCheck %s
# CHECK: 1:10: the condition "oeq" is not supported here
