# RUN: rm -f %t.bin
# RUN: %fun-as --verify-diagnostics %s -o %t.bin
# RUN: test ! -e %t.bin
# RUN: %not %fun-as %s -o %t.bin 2>&1 | %FileCheck %s --check-prefix=PRED
# PRED: 11:1: the instruction "exit" does not accept a predicate
#
# RUN: printf 'br ^missing\n' > %t.undef.asm
# RUN: %not %fun-as %t.undef.asm -o %t.bin 2>&1 | %FileCheck %s --check-prefix=UNDEF
# UNDEF: 1:4: label "missing" is not defined

@p0 exit # expected-error {{the instruction "exit" does not accept a predicate}}
