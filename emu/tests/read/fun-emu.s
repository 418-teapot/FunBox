# RUN: printf 'addi.gpr.u64 r1, r0, 0x00000005\n' > %t.program.asm
# RUN: %fun-as %t.program.asm -o %t.program.bin
# RUN: head -c 4 %t.program.bin > %t.truncated.bin
# RUN: cp %t.program.bin %t.invalid.bin
# RUN: printf '\377\377\377\377\377\377\377\377' >> %t.invalid.bin
# RUN: %not %fun-emu run %t.missing.bin -o %t.out.jsonl 2>&1 | %FileCheck %s --check-prefix=MISSING
# RUN: %not %fun-emu diff %t.missing.bin 2>&1 | %FileCheck %s --check-prefix=MISSING
# MISSING: fun-emu: cannot read {{.*}}missing.bin:
# RUN: %not %fun-emu run %t.program.bin --mem global:0x1000=%t.missing.mem.bin -o %t.out.jsonl 2>&1 | %FileCheck %s --check-prefix=MISSING-MEM
# RUN: %not %fun-emu diff %t.program.bin --mem global:0x1000=%t.missing.mem.bin 2>&1 | %FileCheck %s --check-prefix=MISSING-MEM
# MISSING-MEM: fun-emu: cannot read {{.*}}missing.mem.bin:
# RUN: %not %fun-emu run %t.truncated.bin -o %t.out.jsonl 2>&1 | %FileCheck %s --check-prefix=TRUNCATED
# RUN: %not %fun-emu diff %t.truncated.bin 2>&1 | %FileCheck %s --check-prefix=TRUNCATED
# TRUNCATED: truncated.bin: at byte 0: the input ends with 4 of the 8 bytes of a word
# RUN: %not %fun-emu run %t.invalid.bin -o %t.out.jsonl 2>&1 | %FileCheck %s --check-prefix=INVALID
# RUN: %not %fun-emu diff %t.invalid.bin 2>&1 | %FileCheck %s --check-prefix=INVALID
# INVALID: invalid.bin: at byte 8: 0xffffffffffffffff is not an instruction
# RUN: test ! -e %t.out.jsonl
