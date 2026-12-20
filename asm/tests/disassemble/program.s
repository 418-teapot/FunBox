# RUN: printf '\000\000\000\014\102\000\000\020\020\000\000\000\005\301\240\020\004\000\000\001\102\000\030\060\000\000\000\001\201\160\036\060\004\000\000\004\002\200\232\060\000\000\000\010\001\160\237\060' > %t.bin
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
