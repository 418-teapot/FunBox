package funbox.core.fpu

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import funbox.isa._
import org.scalatest.flatspec.AnyFlatSpec

class FpuSpec extends AnyFlatSpec {
  private case class FpCase(
      opType: Int,
      rounding: Int,
      sat: Boolean,
      rs1: BigInt,
      rs2: BigInt,
      expected: BigInt
  )

  private def runPipelined(dut: Fpu, cases: Seq[FpCase]): Unit = {
    dut.io.req.valid.poke(false.B)
    dut.io.req.bits.fpOp.poke(FpOp.Add)
    dut.io.req.bits.fmtOH.poke(FpFormatTable.fmtOHLit(OperandType.F32).U)
    dut.io.req.bits.rounding.poke(RoundingMode.Rne.U)
    dut.io.req.bits.sat.poke(false.B)
    dut.io.req.bits.cond.poke(0.U)
    dut.io.req.bits.rs1Data.poke(0.U)
    dut.io.req.bits.rs2Data.poke(0.U)
    dut.reset.poke(true.B)
    dut.clock.step()
    dut.reset.poke(false.B)

    val totalCycles = cases.length + 4
    var respIdx = 0
    for (cycle <- 0 until totalCycles) {
      if (cycle < cases.length) {
        val c = cases(cycle)
        dut.io.req.ready.expect(true.B)
        dut.io.req.valid.poke(true.B)
        dut.io.req.bits.fpOp.poke(FpOp.Add)
        dut.io.req.bits.fmtOH.poke(FpFormatTable.fmtOHLit(c.opType).U)
        dut.io.req.bits.rounding.poke(c.rounding.U)
        dut.io.req.bits.sat.poke(c.sat.B)
        dut.io.req.bits.rs1Data.poke(c.rs1.U(64.W))
        dut.io.req.bits.rs2Data.poke(c.rs2.U(64.W))
      } else {
        dut.io.req.valid.poke(false.B)
      }

      if (cycle >= 3 && respIdx < cases.length) {
        dut.io.resp.valid.expect(true.B)
        val c = cases(respIdx)
        val actual = dut.io.resp.bits.peek().litValue
        assert(
          actual == c.expected,
          f"case $respIdx (opType=${c.opType}, rnd=${c.rounding}, sat=${c.sat}, rs1=0x${c.rs1}%x, rs2=0x${c.rs2}%x): got 0x$actual%x expected 0x${c.expected}%x"
        )
        respIdx += 1
      } else {
        dut.io.resp.valid.expect(false.B)
      }

      dut.clock.step()
    }
    assert(respIdx == cases.length)
  }

  private val roundings = Seq(
    RoundingMode.Rne,
    RoundingMode.Rtz,
    RoundingMode.Rdn,
    RoundingMode.Rup,
    RoundingMode.Rmm
  )

  private sealed trait Decoded
  private case class NaNVal() extends Decoded
  private case class InfVal(sign: Boolean) extends Decoded
  private case class ZeroVal(sign: Boolean) extends Decoded
  private case class FinVal(sign: Boolean, mant: BigInt, exp2: Int)
      extends Decoded

  private def decodeFp(spec: FpFormatSpec, word: BigInt): Decoded = {
    val mask = (BigInt(1) << spec.totalBits) - 1
    val bits = (word >> spec.shift) & mask
    val sign =
      if (spec.hasSign) ((bits >> (spec.totalBits - 1)) & 1) != 0 else false
    val rawExp = ((bits >> spec.fracBits) & spec.expMask).toInt
    val frac = bits & spec.fracMask
    spec.nanEncoding match {
      case NanEncoding.Ieee =>
        if (rawExp == spec.expMask) {
          if (frac == 0) InfVal(sign) else NaNVal()
        } else if (rawExp == 0) {
          if (frac == 0) ZeroVal(sign)
          else FinVal(sign, frac, spec.minExp - spec.fracBits)
        } else {
          FinVal(
            sign,
            (BigInt(1) << spec.fracBits) | frac,
            rawExp - spec.bias - spec.fracBits
          )
        }
      case NanEncoding.AllOnes =>
        if (rawExp == spec.expMask && frac == spec.fracMask) {
          NaNVal()
        } else if (spec.hasSubnormal && rawExp == 0) {
          if (frac == 0) ZeroVal(sign)
          else FinVal(sign, frac, spec.minExp - spec.fracBits)
        } else {
          FinVal(
            sign,
            (BigInt(1) << spec.fracBits) | frac,
            rawExp - spec.bias - spec.fracBits
          )
        }
      case NanEncoding.NegZero =>
        if (rawExp == 0 && frac == 0) {
          if (sign) NaNVal() else ZeroVal(false)
        } else if (rawExp == 0) {
          FinVal(sign, frac, spec.minExp - spec.fracBits)
        } else {
          FinVal(
            sign,
            (BigInt(1) << spec.fracBits) | frac,
            rawExp - spec.bias - spec.fracBits
          )
        }
      case NanEncoding.None =>
        if (rawExp == 0) {
          if (frac == 0) ZeroVal(sign)
          else FinVal(sign, frac, spec.minExp - spec.fracBits)
        } else {
          FinVal(
            sign,
            (BigInt(1) << spec.fracBits) | frac,
            rawExp - spec.bias - spec.fracBits
          )
        }
    }
  }

  private def boundaryValues(spec: FpFormatSpec): Seq[BigInt] =
    if (!spec.hasSign) {
      Seq(0, 1, 2, 3, 0x7e, 0x7f, 0x80, 0xfc, 0xfd, 0xfe, 0xff).map(BigInt(_))
    } else {
      val posZero = BigInt(0)
      val signBit = spec.signBitMask
      val minSub = BigInt(1) << spec.shift
      val negMinSub = signBit | minSub
      val maxSub = BigInt(spec.fracMask) << spec.shift
      val minNorm = (BigInt(1) << spec.fracBits) << spec.shift
      val one = (BigInt(spec.bias) << spec.fracBits) << spec.shift
      val negOne = signBit | one
      val halfUlpShift = spec.bias - spec.fracBits - 1
      val halfUlpOpt =
        if (halfUlpShift > 0)
          Some((BigInt(halfUlpShift) << spec.fracBits) << spec.shift)
        else if (halfUlpShift == 0 && spec.fracBits > 0)
          Some((BigInt(1) << (spec.fracBits - 1)) << spec.shift)
        else None
      val maxFin = spec.maxFinite
      val negMaxFin = signBit | spec.maxFinite
      val infList =
        if (spec.hasInf) Seq(spec.infMag, signBit | spec.infMag)
        else Seq.empty
      val nanList = spec.nanEncoding match {
        case NanEncoding.Ieee =>
          Seq(spec.canonicalNaN, spec.infMag | minSub)
        case NanEncoding.AllOnes =>
          Seq(spec.canonicalNaN, signBit | spec.canonicalNaN)
        case NanEncoding.NegZero => Seq(spec.canonicalNaN)
        case NanEncoding.None    => Seq.empty
      }
      Seq(
        posZero,
        signBit,
        minSub,
        negMinSub,
        maxSub,
        minNorm,
        one,
        negOne,
        maxFin,
        negMaxFin
      ) ++ halfUlpOpt ++ infList ++ nanList
    }

  private def refFpCmp(
      spec: FpFormatSpec,
      cond: Int,
      rs1: BigInt,
      rs2: BigInt
  ): Boolean = {
    val bit = (decodeFp(spec, rs1), decodeFp(spec, rs2)) match {
      case (NaNVal(), _) | (_, NaNVal()) => 8
      case (InfVal(sa), InfVal(sb))      =>
        if (sa == sb) 1 else if (sa) 4 else 2
      case (InfVal(sa), _) =>
        if (sa) 4 else 2
      case (_, InfVal(sb)) =>
        if (sb) 2 else 4
      case (ZeroVal(_), ZeroVal(_))       => 1
      case (ZeroVal(_), FinVal(sb, _, _)) =>
        if (sb) 2 else 4
      case (FinVal(sa, _, _), ZeroVal(_)) =>
        if (sa) 4 else 2
      case (FinVal(sa, ma, ea), FinVal(sb, mb, eb)) =>
        if (sa != sb) {
          if (sa) 4 else 2
        } else {
          val minE = math.min(ea, eb)
          val va = ma << (ea - minE)
          val vb = mb << (eb - minE)
          if (va == vb) 1 else if ((va < vb) ^ sa) 4 else 2
        }
    }
    (cond & bit) != 0
  }

  private def refFpAdd(
      spec: FpFormatSpec,
      rounding: Int,
      sat: Boolean,
      rs1: BigInt,
      rs2: BigInt
  ): BigInt = {

    def roundToInf(sign: Boolean): Boolean = rounding match {
      case RoundingMode.Rne | RoundingMode.Rmm => true
      case RoundingMode.Rtz                    => false
      case RoundingMode.Rdn                    => sign
      case RoundingMode.Rup                    => !sign
      case _                                   => false
    }

    def encodeSign(sign: Boolean): BigInt =
      if (sign) spec.signBitMask else BigInt(0)

    def encodeZero(sign: Boolean): BigInt =
      if (spec.hasNegZero && sign) spec.signBitMask else BigInt(0)

    def overflowResult(sign: Boolean): BigInt =
      if (!spec.hasNaN || sat || !roundToInf(sign))
        encodeSign(sign) | spec.maxFinite
      else if (spec.hasInf) encodeSign(sign) | spec.infMag
      else spec.canonicalNaN

    (decodeFp(spec, rs1), decodeFp(spec, rs2)) match {
      case (NaNVal(), _) | (_, NaNVal()) =>
        spec.canonicalNaN
      case (InfVal(sa), InfVal(sb)) =>
        if (sa != sb) spec.canonicalNaN else encodeSign(sa) | spec.infMag
      case (InfVal(s), _) =>
        encodeSign(s) | spec.infMag
      case (_, InfVal(s)) =>
        encodeSign(s) | spec.infMag
      case (ZeroVal(sa), ZeroVal(sb)) =>
        val s = if (sa == sb) sa else rounding == RoundingMode.Rdn
        encodeZero(s)
      case (ZeroVal(_), FinVal(_, _, _)) =>
        val mask = (BigInt(1) << spec.totalBits) - 1
        ((rs2 >> spec.shift) & mask) << spec.shift
      case (FinVal(_, _, _), ZeroVal(_)) =>
        val mask = (BigInt(1) << spec.totalBits) - 1
        ((rs1 >> spec.shift) & mask) << spec.shift
      case (FinVal(sa, ma, ea), FinVal(sb, mb, eb)) =>
        val minE = math.min(ea, eb)
        val va = (if (sa) -ma else ma) << (ea - minE)
        val vb = (if (sb) -mb else mb) << (eb - minE)
        val sum = va + vb
        if (sum == 0) {
          encodeZero(rounding == RoundingMode.Rdn)
        } else {
          val sign = sum < 0
          val mag = sum.abs
          val msb = mag.bitLength - 1
          val normExp = msb + minE
          val ulpExp = normExp.max(spec.minExp) - spec.fracBits
          val shift = ulpExp - minE
          val (q, roundUp) =
            if (shift <= 0) {
              (mag << (-shift), false)
            } else {
              val q0 = mag >> shift
              val rem = mag & ((BigInt(1) << shift) - 1)
              val half = BigInt(1) << (shift - 1)
              val up = rounding match {
                case RoundingMode.Rne =>
                  rem > half || (rem == half && q0.testBit(0))
                case RoundingMode.Rtz => false
                case RoundingMode.Rdn => sign && rem != 0
                case RoundingMode.Rup => !sign && rem != 0
                case RoundingMode.Rmm => rem >= half
                case _                => false
              }
              (q0, up)
            }
          val qRounded = if (roundUp) q + 1 else q
          if (qRounded == 0) {
            encodeZero(sign)
          } else {
            val scaledMag = qRounded << (ulpExp - (spec.minExp - spec.fracBits))
            val maxTopMant =
              if (spec.maxExpFracAllOnesIsNaN)
                (BigInt(1) << (spec.fracBits + 1)) - 2
              else
                (BigInt(1) << (spec.fracBits + 1)) - 1
            val maxScaled = maxTopMant << (spec.maxExp - spec.minExp)
            if (scaledMag > maxScaled) {
              overflowResult(sign)
            } else {
              val finalMsb = qRounded.bitLength - 1
              val finalNormExp = finalMsb + ulpExp
              val (encExp, encFrac) =
                if (finalNormExp < spec.minExp) {
                  val subFrac =
                    qRounded << (ulpExp - (spec.minExp - spec.fracBits))
                  (0, subFrac.toInt)
                } else {
                  val e = finalNormExp + spec.bias
                  val sigNorm =
                    if (finalMsb > spec.fracBits)
                      qRounded >> (finalMsb - spec.fracBits)
                    else qRounded << (spec.fracBits - finalMsb)
                  val f = (sigNorm & spec.fracMask).toInt
                  (e, f)
                }
              val packedSign =
                if (spec.hasSign && sign) BigInt(1) << (spec.totalBits - 1)
                else BigInt(0)
              val packed =
                packedSign |
                  (BigInt(encExp) << spec.fracBits) |
                  BigInt(encFrac)
              packed << spec.shift
            }
          }
        }
    }
  }

  "Fpu" should "match exact reference across all 12 formats, 5 rounding modes, sat, boundaries, exhaustive FP4, and random vectors" in {
    val rng = new scala.util.Random(0x20260417L)
    val cases = scala.collection.mutable.ArrayBuffer.empty[FpCase]

    for (spec <- FpFormatTable.specs) {
      if (spec.totalBits == 4) {
        for {
          rnd <- roundings
          sat <- Seq(false, true)
          a <- 0 until 16
          b <- 0 until 16
        } {
          cases += FpCase(
            spec.opType,
            rnd,
            sat,
            BigInt(a),
            BigInt(b),
            refFpAdd(spec, rnd, sat, BigInt(a), BigInt(b))
          )
        }
      } else {
        val boundaries = boundaryValues(spec)

        for {
          rnd <- roundings
          sat <- Seq(false, true)
        } {
          for {
            a <- boundaries
            b <- boundaries
          } {
            cases += FpCase(
              spec.opType,
              rnd,
              sat,
              a,
              b,
              refFpAdd(spec, rnd, sat, a, b)
            )
          }
          for (_ <- 0 until 8) {
            val a = BigInt(64, rng)
            val b = BigInt(64, rng)
            cases += FpCase(
              spec.opType,
              rnd,
              sat,
              a,
              b,
              refFpAdd(spec, rnd, sat, a, b)
            )
          }
        }
      }
    }

    simulate(new Fpu) { dut =>
      runPipelined(dut, cases.toSeq)
    }
  }

  it should "preserve valid timing across idle pipeline bubbles" in {
    simulate(new Fpu) { dut =>
      dut.io.req.valid.poke(false.B)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)

      dut.io.resp.valid.expect(false.B)

      dut.io.req.valid.poke(true.B)
      dut.io.req.bits.fpOp.poke(FpOp.Add)
      dut.io.req.bits.fmtOH.poke(FpFormatTable.fmtOHLit(OperandType.F32).U)
      dut.io.req.bits.rounding.poke(RoundingMode.Rne.U)
      dut.io.req.bits.sat.poke(false.B)
      dut.io.req.bits.cond.poke(0.U)
      dut.io.req.bits.rs1Data.poke("h3f800000".U)
      dut.io.req.bits.rs2Data.poke("h40000000".U)
      dut.io.resp.valid.expect(false.B)
      dut.clock.step()

      dut.io.req.valid.poke(false.B)
      dut.io.resp.valid.expect(false.B)
      dut.clock.step()

      dut.io.resp.valid.expect(false.B)
      dut.io.req.valid.poke(true.B)
      dut.io.req.bits.fmtOH.poke(FpFormatTable.fmtOHLit(OperandType.F16).U)
      dut.io.req.bits.rs1Data.poke("h3c00".U)
      dut.io.req.bits.rs2Data.poke("h3c00".U)
      dut.clock.step()

      dut.io.req.valid.poke(false.B)
      dut.io.resp.valid.expect(true.B)
      dut.io.resp.bits.expect("h40400000".U)
      dut.clock.step()

      dut.io.resp.valid.expect(false.B)
      dut.clock.step()

      dut.io.resp.valid.expect(true.B)
      dut.io.resp.bits.expect("h00004000".U)
      dut.clock.step()

      dut.io.resp.valid.expect(false.B)
    }
  }

  it should "handle FMA alignment window boundaries" in {
    val cases = Seq(
      // c-dominant (rawDiff < 0): 2^-28 + (-1.0)
      FpCase(
        OperandType.F32,
        RoundingMode.Rne,
        false,
        0x31800000L,
        0xbf800000L,
        0xbf800000L
      ),
      FpCase(
        OperandType.F32,
        RoundingMode.Rtz,
        false,
        0x31800000L,
        0xbf800000L,
        0xbf7fffffL
      ),
      // coarse-shift Mux1H transitions (rawDiff = 31/32, 63/64, 75/76)
      // For F32 with a = 1.0 (rawExp = 127), rawDiff = 27 - e_c.
      // rawDiff = 31 (c = 2^-4): 1.0 + 2^-4 = 1.0625 (0x3f880000)
      FpCase(
        OperandType.F32,
        RoundingMode.Rup,
        false,
        0x3f800000L,
        0x3d800000L,
        0x3f880000L
      ),
      // rawDiff = 32 (c = 2^-5): 1.0 + 2^-5 = 1.03125 (0x3f840000)
      FpCase(
        OperandType.F32,
        RoundingMode.Rup,
        false,
        0x3f800000L,
        0x3d000000L,
        0x3f840000L
      ),
      // rawDiff = 63 (c = 2^-36): sticky/guard forces Rup -> 0x3f800001, Rtz -> 0x3f800000
      FpCase(
        OperandType.F32,
        RoundingMode.Rup,
        false,
        0x3f800000L,
        0x2d800000L,
        0x3f800001L
      ),
      FpCase(
        OperandType.F32,
        RoundingMode.Rtz,
        false,
        0x3f800000L,
        0x2d800000L,
        0x3f800000L
      ),
      // rawDiff = 64 (c = 2^-37): coarseSel 1 -> 2 transition
      FpCase(
        OperandType.F32,
        RoundingMode.Rup,
        false,
        0x3f800000L,
        0x2d000000L,
        0x3f800001L
      ),
      FpCase(
        OperandType.F32,
        RoundingMode.Rtz,
        false,
        0x3f800000L,
        0x2d000000L,
        0x3f800000L
      ),
      // rawDiff = 75 (c = 2^-48): cLostSticky=false, cFine55(43) is the sole non-zero bit
      FpCase(
        OperandType.F32,
        RoundingMode.Rup,
        false,
        0x3f800000L,
        0x27800000L,
        0x3f800001L
      ),
      FpCase(
        OperandType.F32,
        RoundingMode.Rtz,
        false,
        0x3f800000L,
        0x27800000L,
        0x3f800000L
      ),
      // rawDiff = 76 (c = 2^-49): shiftGe76=true, cAligned=0, relies on cSticky
      FpCase(
        OperandType.F32,
        RoundingMode.Rup,
        false,
        0x3f800000L,
        0x27000000L,
        0x3f800001L
      ),
      FpCase(
        OperandType.F32,
        RoundingMode.Rtz,
        false,
        0x3f800000L,
        0x27000000L,
        0x3f800000L
      ),
      // far-shift sticky (rawDiff >= 76): 1.0 + (-2^-74)
      FpCase(
        OperandType.F32,
        RoundingMode.Rne,
        false,
        0x3f800000L,
        0x9a800000L,
        0x3f800000L
      ),
      FpCase(
        OperandType.F32,
        RoundingMode.Rtz,
        false,
        0x3f800000L,
        0x9a800000L,
        0x3f7fffffL
      ),
      // massive cancellation in both directions
      FpCase(
        OperandType.F32,
        RoundingMode.Rne,
        false,
        0x3f800000L,
        0xbf7fffffL,
        0x33800000L
      ),
      FpCase(
        OperandType.F32,
        RoundingMode.Rne,
        false,
        0x3f7fffffL,
        0xbf800000L,
        0xb3800000L
      ),
      FpCase(
        OperandType.F32,
        RoundingMode.Rne,
        false,
        0x3f800001L,
        0xbf800000L,
        0x34000000L
      ),
      FpCase(
        OperandType.F32,
        RoundingMode.Rne,
        false,
        0xbf800000L,
        0x3f800001L,
        0x34000000L
      )
    )
    simulate(new Fpu) { dut =>
      runPipelined(dut, cases)
    }
  }

  it should "handle new FP8/FP6/FP4 edge cases (F8e4m3fn boundary, FNUZ zero, E8M0 gap, finite-only saturation)" in {
    val cases = Seq(
      // F8e4m3fn: 448 (0x7e) + 16 (0x58) = 464 (tie to even 448)
      FpCase(
        OperandType.F8e4m3fn,
        RoundingMode.Rne,
        false,
        0x7eL,
        0x58L,
        0x7eL
      ),
      FpCase(
        OperandType.F8e4m3fn,
        RoundingMode.Rmm,
        false,
        0x7eL,
        0x58L,
        0x7fL
      ),
      FpCase(OperandType.F8e4m3fn, RoundingMode.Rmm, true, 0x7eL, 0x58L, 0x7eL),
      // F8e4m3fn: 448 (0x7e) + 24 (0x5c) = 472, 448 + 32 (0x60) = 480
      FpCase(
        OperandType.F8e4m3fn,
        RoundingMode.Rne,
        false,
        0x7eL,
        0x5cL,
        0x7fL
      ),
      FpCase(
        OperandType.F8e4m3fn,
        RoundingMode.Rtz,
        false,
        0x7eL,
        0x60L,
        0x7eL
      ),
      FpCase(
        OperandType.F8e4m3fn,
        RoundingMode.Rne,
        false,
        0x7eL,
        0x60L,
        0x7fL
      ),
      // F8e4m3fn: -448 (0xfe) + (-16) (0xd8) under Rdn
      FpCase(
        OperandType.F8e4m3fn,
        RoundingMode.Rdn,
        false,
        0xfeL,
        0xd8L,
        0x7fL
      ),
      FpCase(OperandType.F8e4m3fn, RoundingMode.Rdn, true, 0xfeL, 0xd8L, 0xfeL),
      // FNUZ: -1.0 + 1.0 under Rdn must output +0 (0x00), never 0x80 (NaN)
      FpCase(
        OperandType.F8e5m2fnuz,
        RoundingMode.Rdn,
        false,
        0xc0L,
        0x40L,
        0x00L
      ),
      FpCase(
        OperandType.F8e4m3fnuz,
        RoundingMode.Rdn,
        false,
        0xc0L,
        0x40L,
        0x00L
      ),
      FpCase(
        OperandType.F8e5m2fnuz,
        RoundingMode.Rne,
        false,
        0x7fL,
        0x7fL,
        0x80L
      ),
      FpCase(
        OperandType.F8e5m2fnuz,
        RoundingMode.Rne,
        true,
        0x7fL,
        0x7fL,
        0x7fL
      ),
      FpCase(
        OperandType.F8e4m3fnuz,
        RoundingMode.Rtz,
        false,
        0x7fL,
        0x7fL,
        0x7fL
      ),
      // F8e8m0fnu: gap=0/1/2 and 0xfe overflow
      FpCase(
        OperandType.F8e8m0fnu,
        RoundingMode.Rne,
        false,
        0x00L,
        0x00L,
        0x01L
      ),
      FpCase(
        OperandType.F8e8m0fnu,
        RoundingMode.Rne,
        false,
        0x00L,
        0x01L,
        0x02L
      ),
      FpCase(
        OperandType.F8e8m0fnu,
        RoundingMode.Rtz,
        false,
        0x00L,
        0x01L,
        0x01L
      ),
      FpCase(
        OperandType.F8e8m0fnu,
        RoundingMode.Rne,
        false,
        0x00L,
        0x02L,
        0x02L
      ),
      FpCase(
        OperandType.F8e8m0fnu,
        RoundingMode.Rup,
        false,
        0x00L,
        0x02L,
        0x03L
      ),
      FpCase(
        OperandType.F8e8m0fnu,
        RoundingMode.Rne,
        false,
        0xfeL,
        0xfeL,
        0xffL
      ),
      FpCase(
        OperandType.F8e8m0fnu,
        RoundingMode.Rne,
        true,
        0xfeL,
        0xfeL,
        0xfeL
      ),
      FpCase(
        OperandType.F8e8m0fnu,
        RoundingMode.Rtz,
        false,
        0xfeL,
        0xfeL,
        0xfeL
      ),
      FpCase(
        OperandType.F8e8m0fnu,
        RoundingMode.Rup,
        false,
        0xfeL,
        0x00L,
        0xffL
      ),
      FpCase(
        OperandType.F8e8m0fnu,
        RoundingMode.Rup,
        true,
        0xfeL,
        0x00L,
        0xfeL
      ),
      // Finite-only formats saturate even when sat=false
      FpCase(
        OperandType.F6e3m2fn,
        RoundingMode.Rne,
        false,
        0x1fL,
        0x1fL,
        0x1fL
      ),
      FpCase(
        OperandType.F6e3m2fn,
        RoundingMode.Rdn,
        false,
        0x2cL,
        0x0cL,
        0x20L
      ),
      FpCase(
        OperandType.F6e2m3fn,
        RoundingMode.Rne,
        false,
        0x1fL,
        0x1fL,
        0x1fL
      ),
      FpCase(
        OperandType.F6e2m3fn,
        RoundingMode.Rne,
        false,
        0x01L,
        0x07L,
        0x08L
      ),
      FpCase(
        OperandType.F4e2m1fn,
        RoundingMode.Rne,
        false,
        0x07L,
        0x07L,
        0x07L
      ),
      FpCase(OperandType.F4e2m1fn, RoundingMode.Rne, false, 0x01L, 0x01L, 0x02L)
    )
    simulate(new Fpu) { dut =>
      runPipelined(dut, cases)
    }
  }

  it should "compare all 12 float formats across all 16 conditions without triggering FMA pipeline" in {
    val mask64 = (BigInt(1) << 64) - 1
    simulate(new Fpu) { dut =>
      dut.io.req.valid.poke(false.B)
      dut.io.req.bits.fpOp.poke(FpOp.Cmp)
      dut.io.req.bits.rounding.poke(0.U)
      dut.io.req.bits.sat.poke(false.B)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)

      for (spec <- FpFormatTable.specs) {
        val values = boundaryValues(spec)
        val dirtyMask = (~(spec.magMask | spec.signBitMask)) & mask64
        dut.io.req.bits.fmtOH.poke(FpFormatTable.fmtOHLit(spec.opType).U)
        for {
          (a, i) <- values.zipWithIndex
          (b, j) <- values.zipWithIndex
        } {
          val rs1 = if ((i & 1) == 1) a | dirtyMask else a
          val rs2 = if ((j & 1) == 1) b | dirtyMask else b
          dut.io.req.valid.poke((i == 0 && j == 0).B)
          dut.io.req.bits.rs1Data.poke(rs1.U(64.W))
          dut.io.req.bits.rs2Data.poke(rs2.U(64.W))
          for (cond <- 0 until 16) {
            dut.io.req.bits.cond.poke(cond.U)
            val exp = refFpCmp(spec, cond, rs1, rs2)
            val got = dut.io.cmpResult.peek().litToBoolean
            assert(
              got == exp,
              f"cmp opType=${spec.opType} cond=$cond rs1=0x$rs1%x rs2=0x$rs2%x: got $got expected $exp"
            )
          }
          dut.io.resp.valid.expect(false.B)
          dut.clock.step()
        }
      }
      dut.io.req.valid.poke(false.B)
      for (_ <- 0 until 4) {
        dut.io.resp.valid.expect(false.B)
        dut.clock.step()
      }
    }
  }
}
