# RUN: printf '\000\000\000\010\001\100\200\002\357\276\255\336\305\000\015\003\000\000\000\370\377\301\243\002\377\000\000\000\200\001\062\003\000\000\000\010\001\000\202\002' > %t.bin
# RUN: %fun-disasm %t.bin -o %t.s
# RUN: %FileCheck --match-full-lines %s < %t.s

# CHECK-NOT: {{.}}
# CHECK: p0 = cmp.eq r1, r2 : u64
# CHECK-NEXT: p3 = cmp.lt r5, 0xdeadbeef : s32
# CHECK-NEXT: pt = cmp.true r63, r62 : f32
# CHECK-NEXT: p6 = cmp.uno r0, 0x000000ff : f8e8m0fnu
# CHECK-NEXT: p0 = cmp.uno r1, r2 : u64
# CHECK-NOT: {{.}}
