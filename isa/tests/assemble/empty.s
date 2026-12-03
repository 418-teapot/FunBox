# RUN: printf '' > %t.s
# RUN: %fun-as %t.s -o %t.bin
# RUN: test -e %t.bin
# RUN: test ! -s %t.bin
