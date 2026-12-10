# RUN: printf '' > %t.log
# RUN: %fun-as %S/program.asm -o %t.program.bin
# RUN: %not %fun-iss 2>> %t.log
# RUN: %not %fun-iss -x 2>> %t.log
# RUN: %not %fun-iss %t.program.bin -o 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --mem 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --mem global:0x1000 -o %t.output.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --mem global0x1000=foo.bin -o %t.output.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --mem bogus:0x1000=foo.bin -o %t.output.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --mem global:xyz=foo.bin -o %t.output.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --mem global:0x1000= -o %t.output.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --dump-mem 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --dump-mem global:0x1000=foo.bin -o %t.output.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --dump-mem bogus:0x1000:4=foo.bin -o %t.output.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --dump-mem global:xyz:4=foo.bin -o %t.output.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --dump-mem global:0x1000:xyz=foo.bin -o %t.output.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin --dump-mem global:0x1000:4= -o %t.output.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin -o %t.output.jsonl -o %t.again.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.program.bin %t.program.bin -o %t.output.jsonl 2>> %t.log
# RUN: %FileCheck --match-full-lines %s < %t.log
# RUN: test ! -e %t.output.jsonl
# RUN: test ! -e %t.again.jsonl

# CHECK-NOT: {{.}}
# CHECK: fun-iss: usage: fun-iss input.bin [--mem space:address=file]... [--dump-mem space:address:size=file]... -o trace.jsonl
# CHECK-NEXT: fun-iss: unknown option "-x"
# CHECK-NEXT: usage: fun-iss input.bin [--mem space:address=file]... [--dump-mem space:address:size=file]... -o trace.jsonl
# CHECK-NEXT: fun-iss: usage: fun-iss input.bin [--mem space:address=file]... [--dump-mem space:address:size=file]... -o trace.jsonl
# CHECK-NEXT: fun-iss: usage: fun-iss input.bin [--mem space:address=file]... [--dump-mem space:address:size=file]... -o trace.jsonl
# CHECK-NEXT: fun-iss: invalid --mem specification "global:0x1000": expected space:address=file
# CHECK-NEXT: fun-iss: invalid --mem specification "global0x1000=foo.bin": expected space:address=file
# CHECK-NEXT: fun-iss: unknown address space "bogus" in --mem "bogus:0x1000=foo.bin"
# CHECK-NEXT: fun-iss: invalid address "xyz" in --mem "global:xyz=foo.bin"
# CHECK-NEXT: fun-iss: invalid --mem specification "global:0x1000=": missing file path
# CHECK-NEXT: fun-iss: usage: fun-iss input.bin [--mem space:address=file]... [--dump-mem space:address:size=file]... -o trace.jsonl
# CHECK-NEXT: fun-iss: invalid --dump-mem specification "global:0x1000=foo.bin": expected space:address:size=file
# CHECK-NEXT: fun-iss: unknown address space "bogus" in --dump-mem "bogus:0x1000:4=foo.bin"
# CHECK-NEXT: fun-iss: invalid address "xyz" in --dump-mem "global:xyz:4=foo.bin"
# CHECK-NEXT: fun-iss: invalid size "xyz" in --dump-mem "global:0x1000:xyz=foo.bin"
# CHECK-NEXT: fun-iss: invalid --dump-mem specification "global:0x1000:4=": missing file path
# CHECK-NEXT: fun-iss: the command takes one output file
# CHECK-NEXT: fun-iss: the command takes one input file
# CHECK-NOT: {{.}}
