# RUN: %not %fun-disasm %t.missing -o %t.s 2> %t.err
# RUN: %FileCheck --match-full-lines %s < %t.err
# RUN: test ! -e %t.s

# CHECK-NOT: {{.}}
# CHECK: fun-disasm: cannot read {{.*}}missing: {{No such file or directory.*}}
# CHECK-NOT: {{.}}
