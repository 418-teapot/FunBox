# RUN: printf '\000\000\000\014\102\000\000\020\020\000\000\000\005\301\240\020' > %t.bin
# RUN: printf '\377\377\377\377\377\377\377\377' >> %t.bin
# RUN: %not %fun-disasm %t.bin -o %t.s 2>&1 | %FileCheck %s
# CHECK: at byte 16: 0xffffffffffffffff is not an instruction
# RUN: test ! -e %t.s
