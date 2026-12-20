# RUN: printf '\377\376' > %t.not-text.s
# RUN: %not %fun-as %t.not-text.s -o %t.bin 2>&1 | %FileCheck %s --check-prefix=NOT-TEXT
# NOT-TEXT: fun-as: cannot read {{.*}}not-text.s: stream did not contain valid UTF-8
# RUN: %not %fun-as %t.missing -o %t.bin 2>&1 | %FileCheck %s --check-prefix=MISSING
# MISSING: fun-as: cannot read {{.*}}missing: No such file or directory
# RUN: test ! -e %t.bin
