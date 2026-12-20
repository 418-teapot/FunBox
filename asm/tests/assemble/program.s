# RUN: %fun-as %s -o %t.bin
# RUN: od -An -v -tx1 %t.bin | %FileCheck --match-full-lines %s
# RUN: %fun-disasm %t.bin -o %t.s
# RUN: %fun-as %t.s -o %t.again.bin
# RUN: cmp %t.bin %t.again.bin

# CHECK-NOT: {{.}}
# CHECK: 00 00 00 0c 42 00 00 10 10 00 00 00 05 c1 a0 10
# CHECK-NEXT: 04 00 00 01 42 00 18 30 00 00 00 01 81 70 1e 30
# CHECK-NEXT: 04 00 00 04 02 80 9a 30 00 00 00 08 01 70 9f 30
# CHECK-NOT: {{.}}

r1 = add r2, r3 : u64
r4 = add.rne.sat r5, 0x00000010 : f32
@p0 r1 = load.ca global[r2+4] : s32
r2 = load.cv global[r1] : s64
@p0 global[r2+4] = store.wb r1 : u32
global[r1] = store.wt r2 : s64
