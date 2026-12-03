# RUN: printf '' > %t.err
# RUN: %not %fun-as 2>> %t.err
# RUN: %not %fun-as -x 2>> %t.err
# RUN: %not %fun-as %s -o 2>> %t.err
# RUN: %not %fun-as %s -o %t.bin -o %t.again.bin 2>> %t.err
# RUN: %not %fun-as %s %s -o %t.bin 2>> %t.err
# RUN: %FileCheck --match-full-lines %s < %t.err
# RUN: test ! -e %t.bin
# RUN: test ! -e %t.again.bin

# CHECK-NOT: {{.}}
# CHECK: fun-as: usage: fun-as input.s -o output.bin
# CHECK-NEXT: fun-as: unknown option "-x"
# CHECK-NEXT: usage: fun-as input.s -o output.bin
# CHECK-NEXT: fun-as: usage: fun-as input.s -o output.bin
# CHECK-NEXT: fun-as: the command takes one output file
# CHECK-NEXT: fun-as: the command takes one input file
# CHECK-NOT: {{.}}
