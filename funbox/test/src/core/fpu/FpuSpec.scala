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

  private def refIeeeAdd(
      spec: FpFormatSpec,
      rounding: Int,
      sat: Boolean,
      rs1: BigInt,
      rs2: BigInt
  ): BigInt = {
    sealed trait Decoded
    case class NaNVal() extends Decoded
    case class InfVal(sign: Boolean) extends Decoded
    case class ZeroVal(sign: Boolean) extends Decoded
    case class FinVal(sign: Boolean, mant: BigInt, exp2: Int) extends Decoded

    def decode(word: BigInt): Decoded = {
      val mask = (BigInt(1) << spec.totalBits) - 1
      val bits = (word >> spec.shift) & mask
      val sign = ((bits >> (spec.totalBits - 1)) & 1) != 0
      val rawExp = ((bits >> spec.fracBits) & spec.expMask).toInt
      val frac = bits & spec.fracMask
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
    }

    def roundToInf(sign: Boolean): Boolean = rounding match {
      case RoundingMode.Rne | RoundingMode.Rmm => true
      case RoundingMode.Rtz                    => false
      case RoundingMode.Rdn                    => sign
      case RoundingMode.Rup                    => !sign
      case _                                   => false
    }

    def encodeSign(sign: Boolean): BigInt =
      if (sign) spec.signBitMask else BigInt(0)

    (decode(rs1), decode(rs2)) match {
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
        encodeSign(s)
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
          encodeSign(rounding == RoundingMode.Rdn)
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
            encodeSign(sign)
          } else {
            val scaledMag = qRounded << (ulpExp - (spec.minExp - spec.fracBits))
            val maxScaled =
              (((BigInt(
                1
              ) << (spec.fracBits + 1)) - 1) << (spec.maxExp - spec.minExp))
            if (scaledMag > maxScaled) {
              if (sat || !roundToInf(sign)) encodeSign(sign) | spec.maxFinite
              else encodeSign(sign) | spec.infMag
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
              val packed =
                ((if (sign) BigInt(1) else BigInt(0)) << (spec.totalBits - 1)) |
                  (BigInt(encExp) << spec.fracBits) |
                  BigInt(encFrac)
              packed << spec.shift
            }
          }
        }
    }
  }

  "Fpu" should "match exact IEEE-754 reference across all 5 formats, 5 rounding modes, sat, boundaries, and random vectors" in {
    val rng = new scala.util.Random(0x20260417L)
    val cases = scala.collection.mutable.ArrayBuffer.empty[FpCase]

    for (spec <- FpFormatTable.specs) {
      val posZero = BigInt(0)
      val negZero = spec.signBitMask
      val minSub = BigInt(1) << spec.shift
      val negMinSub = spec.signBitMask | minSub
      val maxSub = BigInt(spec.fracMask) << spec.shift
      val minNorm = (BigInt(1) << spec.fracBits) << spec.shift
      val one = (BigInt(spec.bias) << spec.fracBits) << spec.shift
      val negOne = spec.signBitMask | one
      val halfUlp =
        (BigInt(spec.bias - spec.fracBits - 1) << spec.fracBits) << spec.shift
      val maxFin = spec.maxFinite
      val negMaxFin = spec.signBitMask | spec.maxFinite
      val posInf = spec.infMag
      val negInf = spec.signBitMask | spec.infMag
      val sNaN = (spec.infMag | minSub)

      val boundaries = Seq(
        posZero,
        negZero,
        minSub,
        negMinSub,
        maxSub,
        minNorm,
        one,
        negOne,
        halfUlp,
        maxFin,
        negMaxFin,
        posInf,
        negInf,
        sNaN
      )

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
            refIeeeAdd(spec, rnd, sat, a, b)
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
            refIeeeAdd(spec, rnd, sat, a, b)
          )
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
}
