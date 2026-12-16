# RUN: printf '\000\000\000\014B\000\200\000\020\000\000\000\005\301\040\001' > %t.bin
# RUN: printf '\000\000\000\014' >> %t.bin
# RUN: %not %fun-disasm %t.bin -o %t.s 2>&1 | %FileCheck %s
# CHECK: at byte 16: the input ends with 4 of the 8 bytes of a word
# RUN: test ! -e %t.s
