# RUN: printf '\000\000\000\000\000\000\000\000' > %t.zero8.bin
# RUN: %fun-as %s -o %t.bin
# RUN: %not %fun-emu run %t.bin --mem global:0x400=%t.zero8.bin --dump-mem global:0x400:4=%t.dump.bin --delay 2 --max-cycles 2 -o %t.emu.jsonl 2>&1 | %FileCheck %s
# CHECK: simulation exceeded max-cycles limit (2)
# RUN: test ! -e %t.emu.jsonl
# RUN: test ! -e %t.dump.bin

addi.gpr.u64     r1, r0, 0x400
addi.gpr.u64     r2, r0, 0x80ff00aa
@pt store.gpr.global.u32.wt [r1], r2
