# RUN: printf '\000\000\000\014B\000\200\000\020\000\000\000\005\301\040\001' > %t.bin
# RUN: %fun-disasm %t.bin -o %t.s
# RUN: %FileCheck --match-full-lines %s < %t.s

# CHECK-NOT: {{.}}
# CHECK: add.gpr.u64 r1, r2, r3
# CHECK-NEXT: addi.gpr.f32.rne.sat r4, r5, 0x00000010
# CHECK-NOT: {{.}}
