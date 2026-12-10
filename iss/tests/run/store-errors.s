# RUN: printf '' > %t.log
# RUN: printf '\001\002\003\004' > %t.data.bin
# RUN: printf 'sentinel\n' > %t.sentinel.jsonl
# RUN: printf 'dump-sentinel\n' > %t.dump_sentinel.bin
# RUN: printf 'store.gpr.global.u32 [r0+8192], r0\n' > %t.unmapped.asm
# RUN: printf 'store.gpr.global.u32 [r0+4096], r0\n' > %t.valid.asm
# RUN: %fun-as %t.unmapped.asm -o %t.unmapped.bin
# RUN: %fun-as %t.valid.asm -o %t.valid.bin
# RUN: %not %fun-iss %t.unmapped.bin --mem global:0x1000=%t.data.bin --dump-mem global:0x1000:4=%t.dump_sentinel.bin -o %t.sentinel.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.valid.bin --mem global:0x1000=%t.data.bin --dump-mem global:0x1000:4=%t.dump_sentinel.bin --dump-mem global:0x2000:4=%t.missing_dump.bin -o %t.sentinel.jsonl 2>> %t.log
# RUN: %not %fun-iss %t.valid.bin --mem global:0x1000=%t.data.bin --dump-mem global:0xfffffffffffffffe:4=%t.overflow_dump.bin -o %t.sentinel.jsonl 2>> %t.log
# RUN: %FileCheck --match-full-lines %s < %t.log
# RUN: %FileCheck --match-full-lines %s --check-prefix=SENTINEL < %t.sentinel.jsonl
# RUN: %FileCheck --match-full-lines %s --check-prefix=DUMP-SENTINEL < %t.dump_sentinel.bin
# RUN: test ! -e %t.missing_dump.bin
# RUN: test ! -e %t.overflow_dump.bin

# CHECK-NOT: {{.}}
# CHECK: fun-iss: {{.*}}unmapped.bin: step 0 at byte offset 0: unmapped 4-byte access in global at 0x0000000000002000
# CHECK-NEXT: fun-iss: {{.*}}missing_dump.bin: unmapped 4-byte range in global at 0x0000000000002000
# CHECK-NEXT: fun-iss: {{.*}}overflow_dump.bin: global segment at 0xfffffffffffffffe of 4 bytes overflows 64-bit address space
# CHECK-NOT: {{.}}
# SENTINEL-NOT: {{.}}
# SENTINEL: sentinel
# SENTINEL-NOT: {{.}}
# DUMP-SENTINEL-NOT: {{.}}
# DUMP-SENTINEL: dump-sentinel
# DUMP-SENTINEL-NOT: {{.}}
