# RUN: printf '' > %t.log
# RUN: %fun-as %S/program.asm -o %t.program.bin
# RUN: %not %fun-iss 2>> %t.log
# RUN: %not %fun-iss -x 2>> %t.log
# RUN: %not %fun-iss %t.program.bin -o 2>> %t.log
# RUN: %not %fun-iss %t.program.bin -o %t.output.jsonl -o %t.again.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin %t.program.bin -o %t.output.jsonl 2>> %t.log
# RUN: %FileCheck --match-full-lines %s < %t.log
# RUN: test ! -e %t.output.jsonl
# RUN: test ! -e %t.again.jsonl

# CHECK-NOT: {{.}}
# CHECK: fun-iss: usage: fun-iss input.bin -o trace.jsonl
# CHECK-NEXT: fun-iss: unknown option "-x"
# CHECK-NEXT: usage: fun-iss input.bin -o trace.jsonl
# CHECK-NEXT: fun-iss: usage: fun-iss input.bin -o trace.jsonl
# CHECK-NEXT: fun-iss: the command takes one output file
# CHECK-NEXT: fun-iss: the command takes one input file
# CHECK-NOT: {{.}}
