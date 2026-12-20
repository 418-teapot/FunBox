# RUN: %not %fun-disasm %t.missing -o %t.s 2>&1 | %FileCheck %s
# CHECK: fun-disasm: cannot read {{.*}}missing: No such file or directory
# RUN: test ! -e %t.s
