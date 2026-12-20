package funbox

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import funbox.isa._
import funbox.uart.UartProtocol
import org.scalatest.flatspec.AnyFlatSpec

class FunBoxSpec extends AnyFlatSpec {
  private val testBaud = 4

  private case class RetireEvent(
      pc: BigInt,
      word: BigInt,
      wbValid: Boolean,
      wbAddr: Int,
      wbData: BigInt,
      predWbValid: Boolean = false,
      predWbAddr: Int = 0,
      predWbData: Boolean = false,
      memValid: Boolean,
      memIsWrite: Boolean,
      memSpace: Int,
      memWidth: Int,
      memCache: Int,
      memAddr: BigInt,
      memValue: BigInt,
      halted: Boolean = false
  )

  private case class DmemReqEvent(
      isWrite: Boolean,
      space: Int,
      accessWidth: Int,
      cache: Int,
      addr: BigInt,
      wdata: BigInt
  )

  private def encodeLe64(v: BigInt): Seq[Int] =
    (0 until 8).map(i => ((v >> (i * 8)) & 0xff).toInt)

  private def decodeLe64(bytes: Seq[Int]): BigInt =
    bytes.zipWithIndex.foldLeft(BigInt(0)) { case (acc, (b, i)) =>
      acc | (BigInt(b & 0xff) << (i * 8))
    }

  private def sendUartByte(dut: FunBox, byte: Int): Unit = {
    dut.io.uartRx.poke(false.B)
    dut.clock.step(testBaud)
    for (bit <- 0 until 8) {
      dut.io.uartRx.poke(((byte >> bit) & 1) != 0)
      dut.clock.step(testBaud)
    }
    dut.io.uartRx.poke(true.B)
    dut.clock.step(testBaud)
  }

  private def recvUartByte(dut: FunBox, maxWaitCycles: Int = 300): Int = {
    var wait = 0
    while (dut.io.uartTx.peek().litToBoolean && wait < maxWaitCycles) {
      dut.clock.step()
      wait += 1
    }
    assert(
      !dut.io.uartTx.peek().litToBoolean,
      "Timed out waiting for FunBox UART start bit"
    )
    dut.clock.step(testBaud / 2)
    assert(
      !dut.io.uartTx.peek().litToBoolean,
      "Glitch on FunBox UART start bit"
    )

    var value = 0
    for (bit <- 0 until 8) {
      dut.clock.step(testBaud)
      if (dut.io.uartTx.peek().litToBoolean) {
        value |= (1 << bit)
      }
    }
    dut.clock.step(testBaud)
    assert(dut.io.uartTx.peek().litToBoolean, "Missing FunBox UART stop bit")
    dut.clock.step((testBaud - testBaud / 2).max(1))
    value
  }

  private def sendCmd(
      dut: FunBox,
      cmd: Int,
      payload: Seq[Int] = Seq.empty
  ): Unit = {
    val body = Seq(UartProtocol.ReqMagic, cmd) ++ payload
    val csum = body.foldLeft(0)(_ ^ _) & 0xff
    for (b <- body :+ csum) {
      sendUartByte(dut, b)
    }
  }

  private def recvRsp(dut: FunBox): (Int, Seq[Int]) = {
    val magic = recvUartByte(dut)
    assert(
      magic == UartProtocol.RspMagic,
      f"Expected 0x5A magic, got 0x$magic%02x"
    )
    val status = recvUartByte(dut)
    val len = status match {
      case UartProtocol.RspAck       => 0
      case UartProtocol.RspPong      => 1
      case UartProtocol.RspEvRetire  => 43
      case UartProtocol.RspEvImemReq => 8
      case UartProtocol.RspEvDmemReq => 18
      case UartProtocol.RspEvBusy    => 0
      case UartProtocol.RspErr       => 1
      case other => fail(f"Unexpected response status 0x$other%02x")
    }
    val payload = (0 until len).map(_ => recvUartByte(dut))
    val csum = recvUartByte(dut)
    val expected = (Seq(magic, status) ++ payload).foldLeft(0)(_ ^ _) & 0xff
    assert(
      csum == expected,
      f"Checksum mismatch: got 0x$csum%02x expected 0x$expected%02x"
    )
    (status, payload)
  }

  private def parseRetire(p: Seq[Int]): RetireEvent = {
    require(p.length == 43)
    val wbFlags = p(16)
    val memFlags0 = p(25)
    val memFlags1 = p(26)
    RetireEvent(
      pc = decodeLe64(p.slice(0, 8)),
      word = decodeLe64(p.slice(8, 16)),
      wbValid = (wbFlags & 0x80) != 0,
      wbAddr = wbFlags & 0x3f,
      wbData = decodeLe64(p.slice(17, 25)),
      predWbValid = (memFlags1 & 0x80) != 0,
      predWbAddr = (memFlags1 >> 4) & 0x07,
      predWbData = (memFlags1 & 0x08) != 0,
      memValid = (memFlags0 & 0x80) != 0,
      memIsWrite = (memFlags0 & 0x40) != 0,
      memSpace = (memFlags0 >> 3) & 0x07,
      memWidth = memFlags0 & 0x03,
      memCache = memFlags1 & 0x07,
      memAddr = decodeLe64(p.slice(27, 35)),
      memValue = decodeLe64(p.slice(35, 43)),
      halted = (wbFlags & 0x40) != 0
    )
  }

  private def parseDmemReq(p: Seq[Int]): DmemReqEvent = {
    require(p.length == 18)
    val flags0 = p(0)
    val flags1 = p(1)
    DmemReqEvent(
      isWrite = (flags0 & 0x80) != 0,
      space = (flags0 >> 3) & 0x07,
      accessWidth = flags0 & 0x03,
      cache = flags1 & 0x07,
      addr = decodeLe64(p.slice(2, 10)),
      wdata = decodeLe64(p.slice(10, 18))
    )
  }

  private def pollUntilEvent(dut: FunBox): (Int, Seq[Int]) = {
    var tries = 0
    while (tries < 20) {
      sendCmd(dut, UartProtocol.CmdPoll)
      val rsp = recvRsp(dut)
      if (rsp._1 != UartProtocol.RspEvBusy) {
        return rsp
      }
      tries += 1
    }
    fail("Timed out polling FunBox (stuck in EV_BUSY)")
  }

  private def runProgram(
      dut: FunBox,
      program: Seq[BigInt],
      onDmemReq: DmemReqEvent => BigInt,
      stopOnHalt: Boolean = false,
      maxRetires: Int = 64
  ): Seq[RetireEvent] = {
    var retired = Seq.empty[RetireEvent]
    var halted = false
    val limit = if (stopOnHalt) maxRetires else program.length
    while (!halted && retired.length < limit) {
      val (status, payload) = pollUntilEvent(dut)
      status match {
        case UartProtocol.RspEvImemReq =>
          val pc = decodeLe64(payload)
          val idx = (pc / IsaConstants.InstrBytes).toInt
          assert(idx >= 0 && idx < program.length, s"Unexpected fetch pc=$pc")
          sendCmd(dut, UartProtocol.CmdImemResp, encodeLe64(program(idx)))
          assert(recvRsp(dut) == (UartProtocol.RspAck, Seq.empty))
        case UartProtocol.RspEvDmemReq =>
          val req = parseDmemReq(payload)
          val rdata = onDmemReq(req)
          sendCmd(dut, UartProtocol.CmdDmemResp, encodeLe64(rdata))
          assert(recvRsp(dut) == (UartProtocol.RspAck, Seq.empty))
        case UartProtocol.RspEvRetire =>
          val ev = parseRetire(payload)
          retired = retired :+ ev
          if (stopOnHalt) {
            halted = ev.halted
          }
        case other =>
          fail(f"Unexpected poll event 0x$other%02x")
      }
    }
    retired
  }

  "FunBox" should "execute integer and multi-space load/store via UART and clear GPRs across CMD_RESET" in {
    simulate(new FunBox) { dut =>
      dut.io.baudCycles.poke(testBaud.U)
      dut.io.uartRx.poke(true.B)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)
      dut.clock.step(2)

      sendCmd(dut, UartProtocol.CmdPing)
      assert(recvRsp(dut) == (UartProtocol.RspPong, Seq(UartProtocol.Version)))

      sendCmd(dut, UartProtocol.CmdReset)
      assert(recvRsp(dut) == (UartProtocol.RspAck, Seq.empty))

      val prog1 = Seq(
        Encoding.encodeAddi(OperandType.U64, rd = 1, rs1 = 0, imm = 0x1000L),
        Encoding
          .encodeAddi(OperandType.S64, rd = 2, rs1 = 0, imm = 0x80ff807fL),
        Encoding.encodeAdd(OperandType.U64, rd = 3, rs1 = 1, rs2 = 2),
        Encoding.encodeStore(
          space = AddressSpace.Global,
          width = AccessWidth.W64,
          cache = CachePolicy.Wb,
          base = 1,
          rs = 2,
          offset = 0x10
        ),
        Encoding.encodeLoad(
          space = AddressSpace.Shared,
          width = AccessWidth.W16,
          cache = CachePolicy.Ca,
          rd = 4,
          base = 1,
          ext = Extension.Sign,
          offset = 0x20
        ),
        Encoding.encodeLoad(
          space = AddressSpace.Param,
          width = AccessWidth.W32,
          cache = CachePolicy.Lu,
          rd = 5,
          base = 1,
          ext = Extension.Zero,
          offset = -4
        )
      )

      var dmemReqs = Seq.empty[DmemReqEvent]
      val retires1 = runProgram(
        dut,
        prog1,
        req => {
          dmemReqs = dmemReqs :+ req
          if (req.isWrite) BigInt(0)
          else if (req.space == AddressSpace.Shared)
            BigInt("0000000000008001", 16)
          else BigInt("deadbeefcafebabe", 16)
        }
      )

      assert(retires1.length == 6)
      assert(dmemReqs.length == 3)

      val r2Val = BigInt("ffffffff80ff807f", 16)
      val r3Val = BigInt("ffffffff80ff907f", 16)
      val r4Val = BigInt("ffffffffffff8001", 16)
      val r5Val = BigInt("00000000cafebabe", 16)

      assert(retires1(0).pc == 0)
      assert(retires1(0).word == prog1(0))
      assert(
        retires1(0).wbValid && retires1(0).wbAddr == 1 && retires1(
          0
        ).wbData == 0x1000
      )
      assert(!retires1(0).memValid)

      assert(retires1(1).pc == 8)
      assert(retires1(1).word == prog1(1))
      assert(
        retires1(1).wbValid && retires1(1).wbAddr == 2 && retires1(
          1
        ).wbData == r2Val
      )
      assert(!retires1(1).memValid)

      assert(retires1(2).pc == 16)
      assert(retires1(2).word == prog1(2))
      assert(
        retires1(2).wbValid && retires1(2).wbAddr == 3 && retires1(
          2
        ).wbData == r3Val
      )
      assert(!retires1(2).memValid)

      assert(retires1(3).pc == 24)
      assert(retires1(3).word == prog1(3))
      assert(!retires1(3).wbValid)
      assert(retires1(3).memValid && retires1(3).memIsWrite)
      assert(retires1(3).memSpace == AddressSpace.Global)
      assert(retires1(3).memWidth == AccessWidth.W64)
      assert(retires1(3).memCache == CachePolicy.Wb)
      assert(retires1(3).memAddr == 0x1010)
      assert(retires1(3).memValue == r2Val)

      assert(
        retires1(4) == RetireEvent(
          pc = 32,
          word = prog1(4),
          wbValid = true,
          wbAddr = 4,
          wbData = r4Val,
          memValid = true,
          memIsWrite = false,
          memSpace = AddressSpace.Shared,
          memWidth = AccessWidth.W16,
          memCache = CachePolicy.Ca,
          memAddr = 0x1020,
          memValue = BigInt(0x8001)
        )
      )
      assert(
        retires1(5) == RetireEvent(
          pc = 40,
          word = prog1(5),
          wbValid = true,
          wbAddr = 5,
          wbData = r5Val,
          memValid = true,
          memIsWrite = false,
          memSpace = AddressSpace.Param,
          memWidth = AccessWidth.W32,
          memCache = CachePolicy.Lu,
          memAddr = 0x0ffc,
          memValue = r5Val
        )
      )

      sendCmd(dut, UartProtocol.CmdReset)
      assert(recvRsp(dut) == (UartProtocol.RspAck, Seq.empty))

      val prog2 = Seq(
        Encoding.encodeAdd(OperandType.U64, rd = 10, rs1 = 1, rs2 = 2),
        Encoding.encodeAdd(OperandType.U64, rd = 11, rs1 = 3, rs2 = 4),
        Encoding.encodeAdd(OperandType.U64, rd = 12, rs1 = 5, rs2 = 0)
      )
      val retires2 = runProgram(
        dut,
        prog2,
        req => fail(s"Unexpected dmem req in prog2: $req")
      )

      assert(retires2.length == 3)
      for ((r, idx) <- retires2.zipWithIndex) {
        assert(r.pc == BigInt(idx * 8))
        assert(r.wbValid)
        assert(r.wbAddr == 10 + idx)
        assert(
          r.wbData == BigInt(0),
          s"Expected cleared GPR after CMD_RESET at step $idx, got 0x${r.wbData.toString(16)}"
        )
      }
    }
  }

  it should "encode predicate writebacks in 43-byte RSP_EV_RETIRE and clear predicates across CMD_RESET" in {
    simulate(new FunBox) { dut =>
      dut.io.baudCycles.poke(testBaud.U)
      dut.io.uartRx.poke(true.B)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)
      dut.clock.step(2)

      sendCmd(dut, UartProtocol.CmdReset)
      assert(recvRsp(dut) == (UartProtocol.RspAck, Seq.empty))

      val prog = Seq(
        Encoding
          .encodeAddi(OperandType.S64, rd = 1, rs1 = 0, imm = 0xfffffffbL),
        Encoding.encodeCmpi(
          OperandType.S64,
          Condition.Olt,
          pd = 0,
          rs1 = 1,
          imm = 0L
        ),
        Encoding.encodeCmpi(
          OperandType.U64,
          Condition.Olt,
          pd = 5,
          rs1 = 1,
          imm = 0L
        ),
        Encoding.encodeCmpi(
          OperandType.S64,
          Condition.Oeq,
          pd = IsaConstants.PredTrue,
          rs1 = 1,
          imm = 0L
        ),
        Encoding.encodeStore(
          space = AddressSpace.Global,
          width = AccessWidth.W64,
          cache = CachePolicy.Wb,
          pred = 0,
          base = 0,
          rs = 1,
          offset = 0x40
        ),
        Encoding.encodeLoad(
          space = AddressSpace.Global,
          width = AccessWidth.W64,
          cache = CachePolicy.Ca,
          pred = 5,
          rd = 2,
          base = 0,
          ext = Extension.Zero,
          offset = 0x40
        )
      )

      var dmemReqs = Seq.empty[DmemReqEvent]
      val retires = runProgram(
        dut,
        prog,
        req => {
          dmemReqs = dmemReqs :+ req
          BigInt(0)
        }
      )

      assert(retires.length == 6)
      assert(dmemReqs.length == 1)
      assert(!retires(0).predWbValid)
      assert(
        !retires(1).wbValid && retires(1).predWbValid && retires(
          1
        ).predWbAddr == 0 && retires(1).predWbData
      )
      assert(
        !retires(2).wbValid && retires(2).predWbValid && retires(
          2
        ).predWbAddr == 5 && !retires(2).predWbData
      )
      assert(!retires(3).wbValid && !retires(3).predWbValid)
      assert(
        retires(4).memValid && retires(4).memIsWrite && !retires(4).predWbValid
      )
      assert(
        !retires(5).memValid && !retires(5).wbValid && !retires(5).predWbValid
      )

      sendCmd(dut, UartProtocol.CmdReset)
      assert(recvRsp(dut) == (UartProtocol.RspAck, Seq.empty))

      val progAfterReset = Seq(
        Encoding.encodeLoad(
          space = AddressSpace.Global,
          width = AccessWidth.W64,
          cache = CachePolicy.Ca,
          pred = 0,
          rd = 3,
          base = 0,
          ext = Extension.Zero,
          offset = 0x40
        )
      )
      val retiresAfterReset = runProgram(
        dut,
        progAfterReset,
        req => fail(s"Unexpected dmem req after CMD_RESET cleared p0: $req")
      )
      assert(retiresAfterReset.length == 1)
      assert(
        !retiresAfterReset.head.memValid && !retiresAfterReset.head.wbValid
      )
    }
  }

  it should "pack halted bit 6 in 43-byte RSP_EV_RETIRE and execute branch loop to exit" in {
    simulate(new FunBox) { dut =>
      dut.io.baudCycles.poke(testBaud.U)
      dut.io.uartRx.poke(true.B)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)
      dut.clock.step(2)

      sendCmd(dut, UartProtocol.CmdReset)
      assert(recvRsp(dut) == (UartProtocol.RspAck, Seq.empty))

      val prog = Seq(
        Encoding.encodeAddi(OperandType.U64, rd = 1, rs1 = 0, imm = 2L),
        Encoding.encodeAddi(
          OperandType.S64,
          rd = 1,
          rs1 = 1,
          imm = 0xffffffffL
        ),
        Encoding.encodeCmpi(
          OperandType.S64,
          Condition.Ogt,
          pd = 0,
          rs1 = 1,
          imm = 0L
        ),
        Encoding.encodeBr(pred = 0, predInv = false, offset = -2),
        Encoding.encodeExit()
      )

      val retires = runProgram(
        dut,
        prog,
        req => fail(s"Unexpected dmem req: $req"),
        stopOnHalt = true
      )

      assert(retires.length == 8)
      assert(!retires.dropRight(1).exists(_.halted))
      assert(retires.last.halted)
      assert(retires.last.pc == 32)
      assert(
        !retires.last.wbValid && !retires.last.predWbValid && !retires.last.memValid
      )

      sendCmd(dut, UartProtocol.CmdPoll)
      assert(recvRsp(dut) == (UartProtocol.RspEvBusy, Seq.empty))

      sendCmd(dut, UartProtocol.CmdReset)
      assert(recvRsp(dut) == (UartProtocol.RspAck, Seq.empty))
      val afterReset = runProgram(
        dut,
        Seq(Encoding.encodeExit()),
        req => fail(s"Unexpected dmem req: $req"),
        stopOnHalt = true
      )
      assert(
        afterReset.length == 1 && afterReset.head.halted && afterReset.head.pc == 0
      )
    }
  }
}
