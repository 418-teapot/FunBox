# RUN: printf '' > %t.bin
# RUN: %fun-disasm %t.bin -o %t.s
# RUN: test -e %t.s
# RUN: test ! -s %t.s
