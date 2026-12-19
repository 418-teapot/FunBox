package funbox.core

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import funbox.isa._
import org.scalatest.flatspec.AnyFlatSpec

class AluSpec extends AnyFlatSpec {
  private case class AluCase(
      opType: Int,
      sat: Boolean,
      isAddi: Boolean,
      rs1: BigInt,
      rs2OrImm: BigInt,
      expected: BigInt
  )

  private def resolveRhsWord(
      opType: Int,
      isImm: Boolean,
      rs2OrImm: BigInt
  ): BigInt = {
    if (isImm) {
      val signed = (opType & 1) != 0
      val imm32 = rs2OrImm & BigInt("ffffffff", 16)
      if (signed && imm32.testBit(31)) {
        BigInt("ffffffff00000000", 16) | imm32
      } else {
        imm32
      }
    } else {
      rs2OrImm & u64Max
    }
  }

  private def runCases(dut: Alu, cases: Seq[AluCase]): Unit = {
    cases.foreach { c =>
      val rhsWord = resolveRhsWord(c.opType, c.isAddi, c.rs2OrImm)
      dut.io.opType.poke(c.opType.U)
      dut.io.sat.poke(c.sat.B)
      dut.io.isCmp.poke(false.B)
      dut.io.cond.poke(0.U)
      dut.io.rs1Data.poke(c.rs1.U(64.W))
      dut.io.rs2Data.poke(rhsWord.U(64.W))
      dut.clock.step()
      dut.io.result.expect(c.expected.U(64.W))
    }
  }

  private val u64Max = BigInt("ffffffffffffffff", 16)
  private val s64Max = BigInt("7fffffffffffffff", 16)
  private val s64Min = BigInt("8000000000000000", 16)

  "Alu" should "compute U64 add and addi with wrap and saturation" in {
    simulate(new Alu) { dut =>
      runCases(
        dut,
        Seq(
          AluCase(OperandType.U64, false, false, 2, 3, 5),
          AluCase(OperandType.U64, false, false, u64Max, 1, 0),
          AluCase(OperandType.U64, true, false, u64Max, 1, u64Max),
          AluCase(
            OperandType.U64,
            false,
            false,
            u64Max - 1,
            u64Max,
            u64Max - 2
          ),
          AluCase(
            OperandType.U64,
            false,
            true,
            0,
            BigInt("ffffffff", 16),
            BigInt("ffffffff", 16)
          ),
          AluCase(
            OperandType.U64,
            false,
            true,
            1,
            BigInt("80000000", 16),
            BigInt("80000001", 16)
          ),
          AluCase(
            OperandType.U64,
            false,
            true,
            u64Max,
            BigInt("ffffffff", 16),
            BigInt("fffffffe", 16)
          ),
          AluCase(
            OperandType.U64,
            true,
            true,
            u64Max,
            BigInt("ffffffff", 16),
            u64Max
          )
        )
      )
    }
  }

  it should "compute S64 add and addi with sign-ext immediate, wrap, and saturation" in {
    simulate(new Alu) { dut =>
      runCases(
        dut,
        Seq(
          AluCase(OperandType.S64, false, false, 5, 7, 12),
          AluCase(
            OperandType.S64,
            true,
            false,
            BigInt("fffffffffffffffb", 16),
            BigInt("fffffffffffffff9", 16),
            BigInt("fffffffffffffff4", 16)
          ),
          AluCase(OperandType.S64, false, false, s64Max, 1, s64Min),
          AluCase(OperandType.S64, true, false, s64Max, 1, s64Max),
          AluCase(OperandType.S64, false, false, s64Min, u64Max, s64Max),
          AluCase(OperandType.S64, true, false, s64Min, u64Max, s64Min),
          AluCase(OperandType.S64, true, false, s64Min, s64Min, s64Min),
          AluCase(OperandType.S64, true, false, s64Max, s64Max, s64Max),
          AluCase(OperandType.S64, false, true, 5, BigInt("ffffffff", 16), 4),
          AluCase(
            OperandType.S64,
            false,
            true,
            0,
            BigInt("80000000", 16),
            BigInt("ffffffff80000000", 16)
          ),
          AluCase(
            OperandType.S64,
            false,
            true,
            s64Min,
            BigInt("ffffffff", 16),
            s64Max
          ),
          AluCase(
            OperandType.S64,
            true,
            true,
            s64Min,
            BigInt("ffffffff", 16),
            s64Min
          )
        )
      )
    }
  }

  it should "compute U32 and S32 add and addi with masking and 64-bit extension" in {
    simulate(new Alu) { dut =>
      runCases(
        dut,
        Seq(
          AluCase(OperandType.U32, false, false, BigInt("ffffffff", 16), 1, 0),
          AluCase(
            OperandType.U32,
            true,
            false,
            BigInt("1234567800000000", 16),
            1,
            1
          ),
          AluCase(
            OperandType.U32,
            false,
            false,
            BigInt("12345678ffffffff", 16),
            2,
            1
          ),
          AluCase(OperandType.U32, false, true, 2, BigInt("ffffffff", 16), 1),
          AluCase(
            OperandType.U32,
            true,
            true,
            2,
            BigInt("ffffffff", 16),
            BigInt("ffffffff", 16)
          ),
          AluCase(
            OperandType.S32,
            false,
            false,
            BigInt("7fffffff", 16),
            1,
            BigInt("ffffffff80000000", 16)
          ),
          AluCase(
            OperandType.S32,
            true,
            false,
            BigInt("7fffffff", 16),
            1,
            BigInt("7fffffff", 16)
          ),
          AluCase(
            OperandType.S32,
            false,
            false,
            BigInt("deadbeef80000000", 16),
            BigInt("80000000", 16),
            0
          ),
          AluCase(
            OperandType.S32,
            true,
            false,
            BigInt("80000000", 16),
            BigInt("80000000", 16),
            BigInt("ffffffff80000000", 16)
          ),
          AluCase(
            OperandType.S32,
            false,
            true,
            BigInt("deadbeef7fffffff", 16),
            1,
            BigInt("ffffffff80000000", 16)
          ),
          AluCase(
            OperandType.S32,
            false,
            true,
            0,
            BigInt("ffffffff", 16),
            u64Max
          )
        )
      )
    }
  }

  it should "compute U16 and S16 add and addi with masking and 64-bit extension" in {
    simulate(new Alu) { dut =>
      runCases(
        dut,
        Seq(
          AluCase(
            OperandType.U16,
            false,
            false,
            BigInt("ffff", 16),
            BigInt("ffff", 16),
            BigInt("fffe", 16)
          ),
          AluCase(
            OperandType.U16,
            true,
            false,
            BigInt("123456789abc0000", 16),
            1,
            1
          ),
          AluCase(
            OperandType.U16,
            false,
            true,
            BigInt("ffff", 16),
            BigInt("00010001", 16),
            0
          ),
          AluCase(
            OperandType.U16,
            true,
            true,
            BigInt("ffff", 16),
            BigInt("00010001", 16),
            BigInt("ffff", 16)
          ),
          AluCase(
            OperandType.S16,
            false,
            false,
            BigInt("7fff", 16),
            1,
            BigInt("ffffffffffff8000", 16)
          ),
          AluCase(
            OperandType.S16,
            true,
            false,
            BigInt("7fff", 16),
            1,
            BigInt("7fff", 16)
          ),
          AluCase(
            OperandType.S16,
            true,
            false,
            BigInt("ffffffffffff8000", 16),
            u64Max,
            BigInt("ffffffffffff8000", 16)
          ),
          AluCase(
            OperandType.S16,
            false,
            false,
            BigInt("deadbeefffff8000", 16),
            u64Max,
            BigInt("7fff", 16)
          ),
          AluCase(
            OperandType.S16,
            true,
            true,
            BigInt("8000", 16),
            BigInt("ffff", 16),
            BigInt("ffffffffffff8000", 16)
          ),
          AluCase(
            OperandType.S16,
            false,
            true,
            BigInt("8000", 16),
            BigInt("ffff", 16),
            BigInt("7fff", 16)
          )
        )
      )
    }
  }

  it should "compute U8 and S8 add and addi with masking and 64-bit extension" in {
    simulate(new Alu) { dut =>
      runCases(
        dut,
        Seq(
          AluCase(
            OperandType.U8,
            false,
            false,
            BigInt("abcdef01234567ff", 16),
            1,
            0
          ),
          AluCase(
            OperandType.U8,
            true,
            false,
            BigInt("abcdef0123456700", 16),
            1,
            1
          ),
          AluCase(
            OperandType.U8,
            false,
            true,
            BigInt("00ff", 16),
            BigInt("ffffffff", 16),
            BigInt("fe", 16)
          ),
          AluCase(
            OperandType.U8,
            true,
            true,
            BigInt("00ff", 16),
            BigInt("ffffffff", 16),
            BigInt("ff", 16)
          ),
          AluCase(
            OperandType.S8,
            true,
            false,
            BigInt("7f", 16),
            1,
            BigInt("7f", 16)
          ),
          AluCase(
            OperandType.S8,
            false,
            false,
            BigInt("7f", 16),
            1,
            BigInt("ffffffffffffff80", 16)
          ),
          AluCase(
            OperandType.S8,
            true,
            false,
            BigInt("123456789abcde80", 16),
            BigInt("0001000000ff", 16),
            BigInt("ffffffffffffff80", 16)
          ),
          AluCase(
            OperandType.S8,
            false,
            false,
            BigInt("123456789abcde80", 16),
            BigInt("0001000000ff", 16),
            BigInt("7f", 16)
          ),
          AluCase(
            OperandType.S8,
            false,
            true,
            BigInt("7f", 16),
            BigInt("000000ff", 16),
            BigInt("7e", 16)
          ),
          AluCase(
            OperandType.S8,
            true,
            true,
            BigInt("ffffffffffffff80", 16),
            BigInt("ffffffff", 16),
            BigInt("ffffffffffffff80", 16)
          ),
          AluCase(
            OperandType.S8,
            false,
            true,
            BigInt("ffffffffffffff80", 16),
            BigInt("ffffffff", 16),
            BigInt("7f", 16)
          )
        )
      )
    }
  }

  private def refAlu(
      opType: Int,
      sat: Boolean,
      isAddi: Boolean,
      rs1: BigInt,
      rs2OrImm: BigInt
  ): BigInt = {
    val signed = (opType & 1) != 0
    val width = (opType >> 1) match {
      case 0 => 64
      case 1 => 32
      case 2 => 16
      case 3 => 8
    }
    val rhsWord = resolveRhsWord(opType, isAddi, rs2OrImm)
    val mask = (BigInt(1) << width) - 1
    val lhs = rs1 & mask
    val rhs = rhsWord & mask
    val sum = lhs + rhs
    val wrap = sum & mask
    val laneRes = if (!signed) {
      if (sat && sum.testBit(width)) mask else wrap
    } else {
      val lSign = lhs.testBit(width - 1)
      val rSign = rhs.testBit(width - 1)
      val sSign = wrap.testBit(width - 1)
      val overflow = (lSign == rSign) && (sSign != lSign)
      val sMin = BigInt(1) << (width - 1)
      val sMax = sMin - 1
      if (sat && overflow) (if (lSign) sMin else sMax) else wrap
    }
    if (width == 64) {
      laneRes
    } else if (signed && laneRes.testBit(width - 1)) {
      val hiMask = u64Max ^ mask
      hiMask | laneRes
    } else {
      laneRes
    }
  }

  it should "match reference semantics across all widths, boundaries, and random vectors" in {
    val boundaryVals = Seq(
      BigInt(0),
      BigInt(1),
      BigInt("7f", 16),
      BigInt("80", 16),
      BigInt("ff", 16),
      BigInt("7fff", 16),
      BigInt("8000", 16),
      BigInt("ffff", 16),
      BigInt("7fffffff", 16),
      BigInt("80000000", 16),
      BigInt("ffffffff", 16),
      s64Max,
      s64Min,
      u64Max,
      BigInt("deadbeef7f7f7f7f", 16),
      BigInt("cafebabe80808080", 16)
    )
    val rng = new scala.util.Random(0x5eed1234L)
    val opTypes = Seq(
      OperandType.U64,
      OperandType.S64,
      OperandType.U32,
      OperandType.S32,
      OperandType.U16,
      OperandType.S16,
      OperandType.U8,
      OperandType.S8
    )

    simulate(new Alu) { dut =>
      val cases = scala.collection.mutable.ArrayBuffer.empty[AluCase]
      for {
        opType <- opTypes
        sat <- Seq(false, true)
        isAddi <- Seq(false, true)
      } {
        for {
          a <- boundaryVals
          b <- Seq(
            BigInt(0),
            BigInt(1),
            BigInt("7f", 16),
            BigInt("80", 16),
            BigInt("ff", 16),
            BigInt("7fff", 16),
            BigInt("8000", 16),
            BigInt("7fffffff", 16),
            BigInt("80000000", 16),
            BigInt("ffffffff", 16),
            s64Max,
            s64Min,
            u64Max
          )
        } {
          val rhsArg = if (isAddi) b & BigInt("ffffffff", 16) else b
          cases += AluCase(
            opType,
            sat,
            isAddi,
            a,
            rhsArg,
            refAlu(opType, sat, isAddi, a, rhsArg)
          )
        }
        for (_ <- 0 until 16) {
          val a = BigInt(64, rng)
          val rhsArg = if (isAddi) BigInt(32, rng) else BigInt(64, rng)
          cases += AluCase(
            opType,
            sat,
            isAddi,
            a,
            rhsArg,
            refAlu(opType, sat, isAddi, a, rhsArg)
          )
        }
      }
      runCases(dut, cases.toSeq)
    }
  }

  private case class CmpCase(
      opType: Int,
      cond: Int,
      isCmpi: Boolean,
      rs1: BigInt,
      rs2OrImm: BigInt,
      expected: Boolean
  )

  private def runCmpCases(dut: Alu, cases: Seq[CmpCase]): Unit = {
    cases.foreach { c =>
      val rhsWord = resolveRhsWord(c.opType, c.isCmpi, c.rs2OrImm)
      dut.io.opType.poke(c.opType.U)
      dut.io.sat.poke(false.B)
      dut.io.isCmp.poke(true.B)
      dut.io.cond.poke(c.cond.U)
      dut.io.rs1Data.poke(c.rs1.U(64.W))
      dut.io.rs2Data.poke(rhsWord.U(64.W))
      dut.clock.step()
      dut.io.cmpResult.expect(c.expected.B)
    }
  }

  private def refCmp(
      opType: Int,
      cond: Int,
      isCmpi: Boolean,
      rs1: BigInt,
      rs2OrImm: BigInt
  ): Boolean = {
    val signed = (opType & 1) != 0
    val width = (opType >> 1) match {
      case 0 => 64
      case 1 => 32
      case 2 => 16
      case 3 => 8
    }
    val rhsWord = resolveRhsWord(opType, isCmpi, rs2OrImm)
    val mask = (BigInt(1) << width) - 1
    def decode(raw: BigInt): BigInt = {
      val lane = raw & mask
      if (signed && lane.testBit(width - 1)) lane - (BigInt(1) << width)
      else lane
    }
    val a = decode(rs1)
    val b = decode(rhsWord)
    cond match {
      case Condition.Oeq => a == b
      case Condition.Ogt => a > b
      case Condition.Oge => a >= b
      case Condition.Olt => a < b
      case Condition.Ole => a <= b
      case Condition.One => a != b
      case other => throw new IllegalArgumentException(s"bad cond $other")
    }
  }

  it should "match reference cmp semantics across all 8 integer types, 6 conditions, boundaries, and random vectors" in {
    val boundaryVals = Seq(
      BigInt(0),
      BigInt(1),
      BigInt("7f", 16),
      BigInt("80", 16),
      BigInt("ff", 16),
      BigInt("7fff", 16),
      BigInt("8000", 16),
      BigInt("ffff", 16),
      BigInt("7fffffff", 16),
      BigInt("80000000", 16),
      BigInt("ffffffff", 16),
      BigInt("100000000", 16),
      s64Max,
      s64Min,
      u64Max,
      BigInt("deadbeef7f7f7f7f", 16),
      BigInt("cafebabe80808080", 16)
    )
    val imm32BoundaryVals = Seq(
      BigInt(0),
      BigInt(1),
      BigInt("7f", 16),
      BigInt("80", 16),
      BigInt("ff", 16),
      BigInt("7fff", 16),
      BigInt("8000", 16),
      BigInt("7fffffff", 16),
      BigInt("80000000", 16),
      BigInt("ffffffff", 16)
    )
    val rng = new scala.util.Random(0x13572468L)
    val opTypes = Seq(
      OperandType.U64,
      OperandType.S64,
      OperandType.U32,
      OperandType.S32,
      OperandType.U16,
      OperandType.S16,
      OperandType.U8,
      OperandType.S8
    )
    val conds = Seq(
      Condition.Oeq,
      Condition.Ogt,
      Condition.Oge,
      Condition.Olt,
      Condition.Ole,
      Condition.One
    )

    simulate(new Alu) { dut =>
      val cases = scala.collection.mutable.ArrayBuffer.empty[CmpCase]
      for {
        opType <- opTypes
        cond <- conds
        isCmpi <- Seq(false, true)
      } {
        val rhsVals = if (isCmpi) {
          imm32BoundaryVals
        } else {
          imm32BoundaryVals ++ Seq(s64Max, s64Min, u64Max)
        }
        for {
          a <- boundaryVals
          b <- rhsVals
        } {
          cases += CmpCase(
            opType,
            cond,
            isCmpi,
            a,
            b,
            refCmp(opType, cond, isCmpi, a, b)
          )
        }
        for (_ <- 0 until 8) {
          val a = BigInt(64, rng)
          val rhsArg = if (isCmpi) BigInt(32, rng) else BigInt(64, rng)
          cases += CmpCase(
            opType,
            cond,
            isCmpi,
            a,
            rhsArg,
            refCmp(opType, cond, isCmpi, a, rhsArg)
          )
        }
      }
      runCmpCases(dut, cases.toSeq)
    }
  }
}
