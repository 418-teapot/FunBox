# RUN: printf '\000\000\000\014B\000\200\000\020\000\000\000\005\301\040\001' > %t.bin
# RUN: printf '\000\000\000\014' >> %t.bin
# RUN: %not %fun-disasm %t.bin -o %t.s 2> %t.err
# RUN: %FileCheck --match-full-lines %s < %t.err
# RUN: test ! -e %t.s

# CHECK-NOT: {{.}}
# CHECK: fun-disasm: {{.*}}.bin: at byte 16: the input ends with 4 of the 8 bytes of a word
# CHECK-NOT: {{.}}
