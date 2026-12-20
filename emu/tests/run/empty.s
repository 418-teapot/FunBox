# RUN: rm -f %t.empty.jsonl
# RUN: printf '' > %t.empty.bin
# RUN: %not %fun-emu run %t.empty.bin -o %t.empty.jsonl 2>&1 | %FileCheck %s
# CHECK: fun-emu: cycle 0: imem fetch address 0x0000000000000000 out of bounds (program size 0 bytes, missing `exit`?)
# RUN: test ! -e %t.empty.jsonl
