# RUN: %fun-as %s -o %t.bin
# RUN: od -An -v -tx1 %t.bin | %FileCheck --match-full-lines %s
# RUN: %fun-disasm %t.bin -o %t.s
# RUN: %fun-as %t.s -o %t.again.bin
# RUN: cmp %t.bin %t.again.bin

# CHECK-NOT: {{.}}
# CHECK: 04 00 00 03 42 00 98 01 04 00 00 06 02 90 1a 02
# CHECK-NEXT: fe ff ff 00 00 00 80 03 02 00 00 02 00 70 80 03
# CHECK-NEXT: fc ff ff 00 00 70 80 03 00 00 00 00 00 00 00 04
# CHECK-NOT: {{.}}

^loop:
    @!p0 r1 = load.ca global[r2+4] : s32
    @!p1 global[r2+4] = store.wb r1 : u32
    @p0 br ^loop
    @!pt br ^done
    br ^loop
^done:
    exit
