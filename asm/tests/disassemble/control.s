# RUN: printf '\004\000\000\003\102\000\030\060\004\000\000\006\002\220\232\060\376\377\377\000\000\000\000\001\005\000\000\002\000\160\000\001\374\377\377\000\000\160\000\001\000\000\000\000\000\000\200\000' > %t.bin
# RUN: %fun-disasm %t.bin -o %t.s
# RUN: %FileCheck --match-full-lines %s < %t.s

# CHECK-NOT: {{.}}
# CHECK: ^bb0:
# CHECK-NEXT: @!p0 r1 = load global[r2+4] : s32
# CHECK-NEXT: @!p1 global[r2+4] = store r1 : u32
# CHECK-NEXT: @p0 br ^bb0
# CHECK-NEXT: @!pt br +5
# CHECK-NEXT: br ^bb0
# CHECK-NEXT: exit
# CHECK-NOT: {{.}}
