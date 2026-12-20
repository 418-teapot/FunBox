# RUN: printf '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000' > %t.zero16.bin
# RUN: %fun-as %s -o %t.bin
# RUN: %fun-emu diff %t.bin --mem generic:0x300=%t.zero16.bin

# Setup boundary operand values
r1  = add r0, 0x00000000 : u64
r2  = add r0, 0x00000001 : u64
r3  = add r0, 0xffffffff : s64
r4  = add r0, 0x80000000 : s64
r6  = add r0, 0x7fffffff : u64
r7  = add r0, 0xffffffff : u64
r8  = add r0, 0x7fff     : u64
r9  = add r0, 0x8000     : s16
r10 = add r0, 0x7f       : u64
r11 = add r0, 0x80       : s8
r12 = add r7, 0x1        : u64
r13 = add r0, 0x12345678 : u64
r14 = add r12, r13       : u64
r15 = add r0, 0x300      : u64

# U64: RR & RI across all 6 conditions
p0 = cmp.eq r14, r13        : u64
p1 = cmp.gt r3,  r6         : u64
p2 = cmp.ge r12, 0xffffffff : u64
p3 = cmp.lt r7,  0xffffffff : u64
p4 = cmp.le r1,  0x0        : u64
p5 = cmp.ne r3,  0xffffffff : u64

# S64: RR & RI across all 6 conditions
p6 = cmp.lt r3,  r1         : s64
p0 = cmp.gt r1,  r3         : s64
p1 = cmp.eq r3,  0xffffffff : s64
p2 = cmp.le r4,  0x80000000 : s64
p3 = cmp.ge r6,  r3         : s64
p4 = cmp.ne r1,  0xffffffff : s64

# U32 & S32: RR & RI + upper-bit truncation
p0 = cmp.eq r14, r13        : u32
p1 = cmp.gt r7,  r6         : u32
p2 = cmp.lt r7,  r6         : s32
p3 = cmp.ge r4,  0x80000000 : s32
p4 = cmp.le r6,  0x7fffffff : u32
p5 = cmp.ne r14, 0x12345679 : s32

# U16 & S16: RR & RI + upper-bit truncation
p0 = cmp.eq r9,  0x8000     : u16
p1 = cmp.gt r9,  r8         : u16
p2 = cmp.lt r9,  r8         : s16
p3 = cmp.ge r8,  r9         : s16
p4 = cmp.le r14, 0x5678     : u16
p5 = cmp.ne r8,  0x8000     : s16

# U8 & S8: RR & RI + upper-bit truncation
p0 = cmp.eq r11, 0x80       : u8
p1 = cmp.gt r11, r10        : u8
p2 = cmp.lt r11, r10        : s8
p3 = cmp.ge r10, r11        : s8
p4 = cmp.le r14, 0x78       : u8
p5 = cmp.ne r10, 0x0001007f : u8

# pt write is ignored; pt stays true
pt = cmp.eq r1,  r2         : u64
p0 = cmp.gt r13, r1         : u64
p1 = cmp.lt r13, r1         : u64

# Predicate-gated memory accesses
@p0 generic[r15]   = store.wb r13 : u64
@p1 generic[r15+8] = store.wb r13 : u64
@p0 r20 = load.ca generic[r15]    : u64
@p1 r20 = load.ca generic[r15+8]  : u64
@pt r21 = load.ca generic[r15+8]  : u64
exit
