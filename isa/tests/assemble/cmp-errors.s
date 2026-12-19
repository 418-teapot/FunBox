# RUN: %fun-as --verify-diagnostics %s -o %t.bin
# RUN: test ! -e %t.bin
# RUN: %not %fun-as %s -o %t.bin 2>&1 | %FileCheck %s

p0 = cmp.eq r1, r2 : u64
p1 = cmp.oeq r1, r2 : f32
p0 = cmp.oeq r1, r2 : u64 # expected-error {{the condition "oeq" is not supported here}}

# CHECK: 7:10: the condition "oeq" is not supported here
