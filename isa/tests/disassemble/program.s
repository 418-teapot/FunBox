# RUN: printf '\000\000\000\014B\000\200\000\020\000\000\000\005\301\040\001\004\000\000\001B\000\230\001\000\000\000\001\201\160\236\001\004\000\000\004\002\200\032\002\000\000\000\010\001\160\037\002' > %t.bin
# RUN: %fun-disasm %t.bin -o %t.s
# RUN: %FileCheck --match-full-lines %s < %t.s

# CHECK-NOT: {{.}}
# CHECK: r1 = add r2, r3 : u64
# CHECK-NEXT: r4 = add.rne.sat r5, 0x00000010 : f32
# CHECK-NEXT: @p0 r1 = load global[r2+4] : s32
# CHECK-NEXT: r2 = load.cv global[r1] : s64
# CHECK-NEXT: @p0 global[r2+4] = store r1 : u32
# CHECK-NEXT: global[r1] = store.wt r2 : u64
# CHECK-NOT: {{.}}
