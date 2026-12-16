# RUN: %fun-as %S/program.asm -o %t.program.bin
# RUN: cp %t.program.bin %t.unknown.bin
# RUN: printf '\377\377\377\377\377\377\377\377' >> %t.unknown.bin
# RUN: %not %fun-iss %t.unknown.bin -o %t.unknown.jsonl 2>&1 | %FileCheck %s --check-prefix=UNKNOWN
# UNKNOWN: unknown.bin: at byte 24: 0xffffffffffffffff is not an instruction
# RUN: test ! -e %t.unknown.jsonl
# RUN: head -c 12 %t.program.bin > %t.truncated.bin
# RUN: %not %fun-iss %t.truncated.bin -o %t.truncated.jsonl 2>&1 | %FileCheck %s --check-prefix=TRUNCATED
# TRUNCATED: truncated.bin: at byte 8: the input ends with 4 of the 8 bytes of a word
# RUN: test ! -e %t.truncated.jsonl
