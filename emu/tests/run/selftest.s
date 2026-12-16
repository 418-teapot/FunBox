# RUN: dd if=/dev/zero of=%t.ram.bin bs=2048 count=1 2>/dev/null
# RUN: %fun-as %S/../../../funbox/programs/selftest.s -o %t.bin
# RUN: %fun-iss %t.bin --mem generic:0x0=%t.ram.bin --dump-mem generic:0x0:2048=%t.iss.dump -o %t.iss.jsonl
# RUN: %fun-emu run %t.bin --mem generic:0x0=%t.ram.bin --dump-mem generic:0x0:2048=%t.emu.dump -o %t.emu.jsonl
# RUN: diff -u %t.iss.jsonl %t.emu.jsonl
# RUN: cmp %t.iss.dump %t.emu.dump
