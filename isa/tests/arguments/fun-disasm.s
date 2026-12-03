# RUN: printf '' > %t.err
# RUN: %not %fun-disasm 2>> %t.err
# RUN: %not %fun-disasm -x 2>> %t.err
# RUN: %not %fun-disasm %s -o 2>> %t.err
# RUN: %not %fun-disasm %s -o %t.s -o %t.again.s 2>> %t.err
# RUN: %not %fun-disasm %s %s -o %t.s 2>> %t.err
# RUN: %FileCheck --match-full-lines %s < %t.err
# RUN: test ! -e %t.s
# RUN: test ! -e %t.again.s

# CHECK-NOT: {{.}}
# CHECK: fun-disasm: usage: fun-disasm input.bin -o output.s
# CHECK-NEXT: fun-disasm: unknown option "-x"
# CHECK-NEXT: usage: fun-disasm input.bin -o output.s
# CHECK-NEXT: fun-disasm: usage: fun-disasm input.bin -o output.s
# CHECK-NEXT: fun-disasm: the command takes one output file
# CHECK-NEXT: fun-disasm: the command takes one input file
# CHECK-NOT: {{.}}
