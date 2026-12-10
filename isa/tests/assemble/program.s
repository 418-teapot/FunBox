# RUN: %fun-as %s -o %t.bin
# RUN: od -An -v -tx1 %t.bin | %FileCheck --match-full-lines %s
# RUN: %fun-disasm %t.bin -o %t.s
# RUN: %fun-as %t.s -o %t.again.bin
# RUN: cmp %t.bin %t.again.bin

# CHECK-NOT: {{.}}
# CHECK: 00 00 00 0c 42 00 80 00 10 00 00 00 05 c1 20 01
# CHECK-NEXT: 04 00 00 01 42 00 98 01 00 00 00 01 81 70 9e 01
# CHECK-NEXT: 04 00 00 04 02 80 1a 02 00 00 00 08 01 70 1f 02
# CHECK-NOT: {{.}}

add.gpr.u64 r1, r2, r3
addi.gpr.f32.rne.sat r4, r5, 0x00000010
@p0 load.gpr.global.s32.ca r1, [r2+4]
load.gpr.global.s64.cv r2, [r1]
@p0 store.gpr.global.u32.wb [r2+4], r1
store.gpr.global.s64.wt [r1], r2
