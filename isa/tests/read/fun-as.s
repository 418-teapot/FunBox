# RUN: printf '' > %t.err
# RUN: printf '\377\376' > %t.not-text.s
# RUN: %not %fun-as %t.not-text.s -o %t.bin 2>> %t.err
# RUN: %not %fun-as %t.missing -o %t.bin 2>> %t.err
# RUN: %FileCheck --match-full-lines %s < %t.err
# RUN: test ! -e %t.bin

# CHECK-NOT: {{.}}
# CHECK: fun-as: cannot read {{.*}}not-text.s: stream did not contain valid UTF-8
# CHECK-NEXT: fun-as: cannot read {{.*}}missing: {{No such file or directory.*}}
# CHECK-NOT: {{.}}
