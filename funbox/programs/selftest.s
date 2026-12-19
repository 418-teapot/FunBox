# FunBox integer core self-test program (add, load/store, and integer cmp).
# Exercises all 8 integer types (u64/s64/u32/s32/u16/s16/u8/s8), wrap vs sat,
# 32-bit immediate sign/zero extension, r0/pt masking, integer cmp, and
# predicate-guarded load/store. All intermediate results accumulate into r31.

# 1. U64 / S64 immediate extension & arithmetic
r1  = add     r0,  0x7fffffff : u64      # r1  = 0x0000_0000_7fff_ffff
r2  = add     r0,  0xffffffff : u64      # r2  = 0x0000_0000_ffff_ffff (zero-ext)
r3  = add     r0,  0xffffffff : s64      # r3  = 0xffff_ffff_ffff_ffff (sign-ext = -1)
r4  = add     r2,  r2         : u64      # r4  = 0x0000_0001_ffff_fffe
r5  = add     r1,  r3         : s64      # r5  = 0x0000_0000_7fff_fffe

# 2. r0 write discard and read-as-zero
r0  = add     r1,  0x1        : u64      # ignored write to r0
r6  = add     r0,  r1         : u64      # r6  = 0x0000_0000_7fff_ffff

# 3. U32 / S32 wrap, saturation & 64-bit extension
r7  = add.sat r2,  0x1        : u32      # r7  = 0x0000_0000_ffff_ffff (u32 sat)
r8  = add     r2,  r5         : u32      # r8  = 0x0000_0000_7fff_fffd (u32 wrap)
r9  = add     r1,  0x1        : s32      # r9  = 0xffff_ffff_8000_0000 (s32 wrap + sext)
r10 = add.sat r1,  0x1        : s32      # r10 = 0x0000_0000_7fff_ffff (s32 sat)

# 4. U16 / S16 wrap, saturation & 64-bit extension
r11 = add     r0,  0x0001ffff : u16      # r11 = 0x0000_0000_0000_ffff (mask low 16)
r12 = add.sat r11, 0x1        : u16      # r12 = 0x0000_0000_0000_ffff (u16 sat)
r13 = add     r11, 0x1        : u16      # r13 = 0x0000_0000_0000_0000 (u16 wrap)
r14 = add     r0,  0x7fff     : s16      # r14 = 0x0000_0000_0000_7fff
r15 = add     r14, 0x1        : s16      # r15 = 0xffff_ffff_ffff_8000 (s16 wrap + sext)
r16 = add.sat r14, 0x1        : s16      # r16 = 0x0000_0000_0000_7fff (s16 sat)
r28 = add     r12, r14        : u16      # r28 = 0x0000_0000_0000_7ffe (u16 reg add)

# 5. U8 / S8 wrap, saturation & 64-bit extension
r17 = add     r0,  0xff       : u8       # r17 = 0x0000_0000_0000_00ff
r18 = add.sat r17, 0x1        : u8       # r18 = 0x0000_0000_0000_00ff (u8 sat)
r19 = add     r17, 0x1        : u8       # r19 = 0x0000_0000_0000_0000 (u8 wrap)
r20 = add     r0,  0x7f       : s8       # r20 = 0x0000_0000_0000_007f
r21 = add     r20, 0x1        : s8       # r21 = 0xffff_ffff_ffff_ff80 (s8 wrap + sext)
r22 = add.sat r20, 0x1        : s8       # r22 = 0x0000_0000_0000_007f (s8 sat)
r27 = add     r21, r22        : s8       # r27 = 0xffff_ffff_ffff_ffff (s8 reg add = -1)

# 6. U64 / S64 saturation & wrap
r23 = add.sat r3,  r3         : u64      # r23 = 0xffff_ffff_ffff_ffff (u64 sat)
r24 = add     r3,  r2         : u64      # r24 = 0x0000_0000_ffff_fffe (u64 wrap)
r25 = add.sat r3,  r3         : s64      # r25 = 0xffff_ffff_ffff_fffe (-1 + -1 = -2)
r26 = add.sat r9,  0x80000000 : s64      # r26 = 0xffff_ffff_0000_0000 (-2^31 + -2^31)

# 7. Fold all intermediate results into r31
r31 = add     r0,  r1         : u64
r31 = add     r31, r4         : u64
r31 = add     r31, r5         : u64
r31 = add     r31, r6         : u64
r31 = add     r31, r7         : u64
r31 = add     r31, r8         : u64
r31 = add     r31, r9         : u64
r31 = add     r31, r10        : u64
r31 = add     r31, r12        : u64
r31 = add     r31, r13        : u64
r31 = add     r31, r15        : u64
r31 = add     r31, r16        : u64
r31 = add     r31, r18        : u64
r31 = add     r31, r19        : u64
r31 = add     r31, r21        : u64
r31 = add     r31, r22        : u64
r31 = add     r31, r23        : u64
r31 = add     r31, r24        : u64
r31 = add     r31, r25        : u64
r31 = add     r31, r26        : u64
r31 = add     r31, r27        : u64
r31 = add     r31, r28        : u64

# 8. Load / Store self-test (u8/s8/u16/s16/u32/s32/u64, +/- offsets, @pt/@p0, load->r0)
r32 = add     r0,  0x200      : u64      # base address 0x200
r33 = add     r0,  0x80ff807f : u64      # 32-bit pattern (7f 80 ff 80)
r34 = add     r26, r33        : u64      # r34 = 0xffff_ffff_80ff_807f
@pt generic[r32]    = store r34 : u64    # 0x200..0x207 = 7f 80 ff 80 ff ff ff ff
@pt generic[r32+8]  = store r0  : u64    # clear 0x208..0x20f before sub-word writes
@pt generic[r32+16] = store r0  : u64    # clear 0x210..0x217 before sub-word writes
@pt generic[r32+8]  = store r33 : u32    # 0x208..0x20b = 7f 80 ff 80
@pt generic[r32+12] = store r33 : u16    # 0x20c..0x20d = 7f 80
@pt generic[r32+15] = store r33 : u8     # 0x20f = 7f (0x20e remains 00)
@p0 generic[r32]    = store r0  : u64    # skipped by false predicate
r35 = add     r0,  0x220      : u64      # base2 = 0x220
@pt generic[r35-16] = store r14 : u16    # negative offset -> 0x210..0x211 = ff 7f

@pt r36 = load generic[r32+1]  : u8      # 0x0000_0000_0000_0080
@pt r37 = load generic[r32+1]  : s8      # 0xffff_ffff_ffff_ff80
@pt r38 = load generic[r32+2]  : u16     # 0x0000_0000_0000_80ff
@pt r39 = load generic[r32+2]  : s16     # 0xffff_ffff_ffff_80ff
@pt r40 = load generic[r32+8]  : u32     # 0x0000_0000_80ff_807f
@pt r41 = load generic[r32+8]  : s32     # 0xffff_ffff_80ff_807f
@pt r42 = load generic[r32]    : u64     # 0xffff_ffff_80ff_807f
@pt r43 = load generic[r32+12] : u32     # 0x0000_0000_7f00_807f (sub-word merge)
@pt r44 = load generic[r35-16] : s16     # 0x0000_0000_0000_7fff (neg offset)
@p0 r36 = load generic[r32]    : u64     # skipped; r36 stays 0x80
@pt r0  = load generic[r32]    : u64     # reads memory, keeps r0 = 0

r31 = add     r31, r36        : u64
r31 = add     r31, r37        : u64
r31 = add     r31, r38        : u64
r31 = add     r31, r39        : u64
r31 = add     r31, r40        : u64
r31 = add     r31, r41        : u64
r31 = add     r31, r42        : u64
r31 = add     r31, r43        : u64
r31 = add     r31, r44        : u64
r31 = add     r31, r0         : u64

# 9. Integer cmp and predicate-gated load/store self-test
p0  = cmp.gt  r1,  r3         : s64      # p0 = true (0x7fff_ffff > -1)
p1  = cmp.gt  r1,  r3         : u64      # p1 = false (0x7fff_ffff < 0xffff_ffff_ffff_ffff)
pt  = cmp.eq  r1,  r3         : s64      # ignored write to pt; pt stays true
@p0 generic[r32+24] = store r1 : u64     # executes: 0x218..0x21f = 0x0000_0000_7fff_ffff
@p1 generic[r32+24] = store r0 : u64     # skipped: p1 is false
@p0 r45 = load generic[r32+24] : u64     # executes: r45 = 0x0000_0000_7fff_ffff
@p1 r45 = load generic[r32]    : u64     # skipped: r45 stays 0x0000_0000_7fff_ffff
@pt r46 = load generic[r32+24] : u32     # executes: pt still true -> r46 = 0x7fff_ffff
r31 = add     r31, r45        : u64
r31 = add     r31, r46        : u64
