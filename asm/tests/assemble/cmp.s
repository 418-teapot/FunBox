# RUN: %fun-as %s -o %t.bin
# RUN: od -An -v -tx1 %t.bin | %FileCheck --match-full-lines %s
# RUN: %fun-disasm %t.bin -o %t.s
# RUN: %fun-as %t.s -o %t.again.bin
# RUN: cmp %t.bin %t.again.bin

# CHECK-NOT: {{.}}
# CHECK: 00 00 00 08 01 40 00 20 ef be ad de c5 00 8d 20
# CHECK-NEXT: 00 00 00 f8 ff c1 23 20 ff 00 00 00 80 01 b2 20
# CHECK-NOT: {{.}}

p0 = cmp.eq r1, r2 : u64
p3 = cmp.lt r5, 0xdeadbeef : s32
pt = cmp.true r63, r62 : f32
p6 = cmp.uno r0, 0xff : f8e8m0fnu
