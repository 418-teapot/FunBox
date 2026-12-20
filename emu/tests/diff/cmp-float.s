# RUN: printf '\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000\000' > %t.zero16.bin
# RUN: %fun-as %s -o %t.bin
# RUN: %fun-emu diff %t.bin --mem generic:0x300=%t.zero16.bin

r59 = add r0,  0x80000000 : s64
r60 = add r59, r59        : u64
r61 = add r60, 0xdead0000 : u64
r62 = add r60, 0xdeadbe00 : u64
r15 = add r0,  0x300      : u64

# F32: RR/RI, +/-0, subnormal, +/-Inf, NaN, and all 16 conditions
r1 = add r60, 0x3f800000 : u64
r2 = add r60, 0x80000000 : u64
r3 = add r60, 0xbf800000 : u64
r4 = add r0,  0x00000001 : u64
r5 = add r0,  0x00800000 : u64
r6 = add r0,  0x7f800000 : u64
r7 = add r0,  0xff800000 : u64
r8 = add r0,  0x7fc00000 : u64
p0 = cmp.false r1, r1         : f32
p1 = cmp.oeq   r0, r2         : f32
p2 = cmp.ogt   r1, 0xbf800000 : f32
p3 = cmp.oge   r6, r6         : f32
p4 = cmp.olt   r4, r5         : f32
p5 = cmp.ole   r7, r3         : f32
p6 = cmp.one   r0, 0x80000000 : f32
p0 = cmp.ord   r1, r8         : f32
p1 = cmp.uno   r1, 0x7f800001 : f32
p2 = cmp.ueq   r8, r8         : f32
p3 = cmp.ugt   r8, r1         : f32
p4 = cmp.uge   r3, 0x3f800000 : f32
p5 = cmp.ult   r7, r6         : f32
p6 = cmp.ule   r1, 0x7fc00000 : f32
p0 = cmp.une   r2, 0x00000000 : f32
p1 = cmp.true  r8, r8         : f32

# TF32: low 13 dirty bits & upper 32 dirty bits ignored
r1 = add r60, 0x3f801fff : u64
r2 = add r60, 0xbf800abc : u64
p0 = cmp.oeq r1, 0x3f800000 : tf32
p1 = cmp.olt r2, r1         : tf32
p2 = cmp.uno r1, 0x7f802000 : tf32

# F16 & BF16
r1 = add r61, 0x00003c00 : u64
r2 = add r61, 0x0000bc00 : u64
p0 = cmp.ogt r1, 0x8000 : f16
p1 = cmp.olt r2, r1     : f16
p2 = cmp.uno r1, 0x7e01 : f16
r1 = add r61, 0x00003f80 : u64
p3 = cmp.oeq r1, 0x3f80 : bf16
p4 = cmp.uge r1, 0xff81 : bf16

# F8E8M0FNU: unsigned scale (0x00 < 0x01 < 0xfe, 0xff = NaN)
r1 = add r62, 0x00000000 : u64
r2 = add r62, 0x000000fe : u64
p0 = cmp.olt r1, 0x01 : f8e8m0fnu
p1 = cmp.ogt r2, r1   : f8e8m0fnu
p2 = cmp.uno r2, 0xff : f8e8m0fnu

# F8E5M2, F8E5M2FNUZ, F8E4M3FN, F8E4M3FNUZ
r1 = add r62, 0x0000003c : u64
r2 = add r62, 0x00000080 : u64
r3 = add r62, 0x0000007e : u64
p0 = cmp.oeq r1, 0x3c : f8e5m2
p1 = cmp.olt r2, 0x01 : f8e5m2
p2 = cmp.uno r1, 0x7e : f8e5m2
p3 = cmp.uno r2, 0x00 : f8e5m2fnuz
p4 = cmp.olt r2, 0x40 : f8e5m2fnuz
p5 = cmp.oeq r2, 0x00 : f8e4m3fn
p6 = cmp.ogt r3, 0xfe : f8e4m3fn
p0 = cmp.uno r3, 0xff : f8e4m3fn
p1 = cmp.uno r2, 0x00 : f8e4m3fnuz
p2 = cmp.olt r1, 0x7f : f8e4m3fnuz

# F6E3M2FN, F6E2M3FN, F4E2M1FN (no NaN, finite-only)
r1 = add r62, 0x0000001f : u64
r2 = add r62, 0x00000028 : u64
r3 = add r62, 0x00000007 : u64
p0 = cmp.ord r1, 0x3f : f6e3m2fn
p1 = cmp.oeq r0, 0x20 : f6e3m2fn
p2 = cmp.olt r2, 0x08 : f6e2m3fn
p3 = cmp.ogt r3, 0x01 : f4e2m1fn

# pt write is ignored; pt stays true
pt = cmp.false r1, r1 : f32
p0 = cmp.ogt r1, r0   : f32
p1 = cmp.olt r1, r0   : f32

# Predicate-gated memory accesses
@p0 generic[r15]   = store.wb r1 : u64
@p1 generic[r15+8] = store.wb r1 : u64
@p0 r20 = load.ca generic[r15]   : u64
@p1 r20 = load.ca generic[r15+8] : u64
@pt r21 = load.ca generic[r15+8] : u64
exit
