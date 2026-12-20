# RUN: %fun-as %s -o %t.bin
# RUN: od -An -v -tx1 %t.bin | %FileCheck --match-full-lines %s
# RUN: %fun-disasm %t.bin -o %t.s
# RUN: %fun-as %t.s -o %t.again.bin
# RUN: cmp %t.bin %t.again.bin

# CHECK-NOT: {{.}}
# CHECK: 04 00 00 03 42 00 18 30 04 00 00 06 02 90 9a 30
# CHECK-NEXT: fe ff ff 00 00 00 00 01 02 00 00 02 00 70 00 01
# CHECK-NEXT: fc ff ff 00 00 70 00 01 00 00 00 00 00 00 80 00
# CHECK-NOT: {{.}}

^loop:
    @!p0 r1 = load.ca global[r2+4] : s32
    @!p1 global[r2+4] = store.wb r1 : u32
    @p0 br ^loop
    @!pt br ^done
    br ^loop
^done:
    exit
