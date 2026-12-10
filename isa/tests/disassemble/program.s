# RUN: printf '\000\000\000\014B\000\200\000\020\000\000\000\005\301\040\001\004\000\000\001B\000\230\001\000\000\000\001\201\160\236\001\004\000\000\004\002\200\032\002\000\000\000\010\001\160\037\002' > %t.bin
# RUN: %fun-disasm %t.bin -o %t.s
# RUN: %FileCheck --match-full-lines %s < %t.s

# CHECK-NOT: {{.}}
# CHECK: add.gpr.u64 r1, r2, r3
# CHECK-NEXT: addi.gpr.f32.rne.sat r4, r5, 0x00000010
# CHECK-NEXT: @p0 load.gpr.global.s32 r1, [r2+4]
# CHECK-NEXT: load.gpr.global.s64.cv r2, [r1]
# CHECK-NEXT: @p0 store.gpr.global.u32 [r2+4], r1
# CHECK-NEXT: store.gpr.global.u64.wt [r1], r2
# CHECK-NOT: {{.}}
