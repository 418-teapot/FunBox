package funbox.uart

import chisel3._
import chisel3.simulator.EphemeralSimulator._
import org.scalatest.flatspec.AnyFlatSpec

class UartSpec extends AnyFlatSpec {
  private val testBaud = 4

  private def sendUartByte(
      rx: Bool,
      clock: Clock,
      baud: Int,
      byte: Int
  ): Unit = {
    rx.poke(false.B)
    clock.step(baud)
    for (bit <- 0 until 8) {
      rx.poke(((byte >> bit) & 1) != 0)
      clock.step(baud)
    }
    rx.poke(true.B)
    clock.step(baud)
  }

  private def recvUartByte(
      tx: Bool,
      clock: Clock,
      baud: Int,
      maxWaitCycles: Int = 200
  ): Int = {
    var wait = 0
    while (tx.peek().litToBoolean && wait < maxWaitCycles) {
      clock.step()
      wait += 1
    }
    assert(!tx.peek().litToBoolean, "Timed out waiting for UART start bit")

    clock.step(baud / 2)
    assert(!tx.peek().litToBoolean, "Glitch on UART start bit")

    var value = 0
    for (bit <- 0 until 8) {
      clock.step(baud)
      if (tx.peek().litToBoolean) {
        value |= (1 << bit)
      }
    }
    clock.step(baud)
    assert(tx.peek().litToBoolean, "Missing UART stop bit")
    clock.step((baud - baud / 2).max(1))
    value
  }

  private def sendFrame(
      dut: UartBridge,
      cmd: Int,
      payload: Seq[Int] = Seq.empty,
      corruptChecksum: Boolean = false
  ): Unit = {
    val body = Seq(UartProtocol.ReqMagic, cmd) ++ payload
    val xor = body.foldLeft(0)(_ ^ _) & 0xff
    val csum = if (corruptChecksum) xor ^ 0x55 else xor
    for (b <- body :+ csum) {
      sendUartByte(dut.io.uartRx, dut.clock, testBaud, b)
    }
  }

  private def recvFrame(dut: UartBridge): (Int, Seq[Int]) = {
    val magic = recvUartByte(dut.io.uartTx, dut.clock, testBaud)
    assert(
      magic == UartProtocol.RspMagic,
      f"Expected 0x5A magic, got 0x$magic%02x"
    )
    val status = recvUartByte(dut.io.uartTx, dut.clock, testBaud)
    val payloadLen = status match {
      case UartProtocol.RspAck       => 0
      case UartProtocol.RspPong      => 1
      case UartProtocol.RspEvRetire  => 43
      case UartProtocol.RspEvImemReq => 8
      case UartProtocol.RspEvDmemReq => 18
      case UartProtocol.RspEvBusy    => 0
      case UartProtocol.RspErr       => 1
      case other => fail(f"Unknown response status 0x$other%02x")
    }
    val payload = (0 until payloadLen).map { _ =>
      recvUartByte(dut.io.uartTx, dut.clock, testBaud)
    }
    val csum = recvUartByte(dut.io.uartTx, dut.clock, testBaud)
    val expectedXor = (Seq(magic, status) ++ payload).foldLeft(0)(_ ^ _) & 0xff
    assert(
      csum == expectedXor,
      f"Checksum mismatch: got 0x$csum%02x expected 0x$expectedXor%02x"
    )
    (status, payload)
  }

  private def resetBridge(dut: UartBridge): Unit = {
    dut.io.baudCycles.poke(testBaud.U)
    dut.io.uartRx.poke(true.B)
    dut.io.imem.req.valid.poke(false.B)
    dut.io.imem.req.bits.addr.poke(0.U)
    dut.io.dmem.req.valid.poke(false.B)
    dut.io.dmem.req.bits.isWrite.poke(false.B)
    dut.io.dmem.req.bits.space.poke(0.U)
    dut.io.dmem.req.bits.addr.poke(0.U)
    dut.io.dmem.req.bits.accessWidth.poke(0.U)
    dut.io.dmem.req.bits.cache.poke(0.U)
    dut.io.dmem.req.bits.wdata.poke(0.U)
    dut.io.retire.valid.poke(false.B)
    dut.io.retire.pc.poke(0.U)
    dut.io.retire.word.poke(0.U)
    dut.io.retire.wbValid.poke(false.B)
    dut.io.retire.wbAddr.poke(0.U)
    dut.io.retire.wbData.poke(0.U)
    dut.io.retire.predWbValid.poke(false.B)
    dut.io.retire.predWbAddr.poke(0.U)
    dut.io.retire.predWbData.poke(false.B)
    dut.io.retire.memValid.poke(false.B)
    dut.io.retire.memIsWrite.poke(false.B)
    dut.io.retire.memSpace.poke(0.U)
    dut.io.retire.memAddr.poke(0.U)
    dut.io.retire.memWidth.poke(0.U)
    dut.io.retire.memValue.poke(0.U)
    dut.io.retire.memCache.poke(0.U)
    dut.reset.poke(true.B)
    dut.clock.step()
    dut.reset.poke(false.B)
    dut.clock.step(2)
  }
  private class UartLoopbackIO extends Bundle {
    val baudCycles = Input(UInt(16.W))
    val in = Flipped(chisel3.util.Decoupled(UInt(8.W)))
    val out = chisel3.util.Valid(UInt(8.W))
  }

  private class UartLoopback extends Module {
    val io = IO(new UartLoopbackIO)
    private val tx = Module(new UartTx)
    private val rx = Module(new UartRx)
    tx.io.baudCycles := io.baudCycles
    tx.io.in <> io.in
    rx.io.baudCycles := io.baudCycles
    rx.io.rx := tx.io.tx
    io.out <> rx.io.out
  }

  "UartTx and UartRx" should "loopback back-to-back bytes accurately" in {
    simulate(new UartLoopback) { dut =>
      val baud = 8
      dut.io.baudCycles.poke(baud.U)
      dut.io.in.valid.poke(false.B)
      dut.io.in.bits.poke(0.U)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)

      val bytesToSend = Seq(0x00, 0xff, 0xa5, 0x5a, 0x3c, 0x81)
      var received = Seq.empty[Int]

      for (b <- bytesToSend) {
        var waitCycles = 0
        while (!dut.io.in.ready.peek().litToBoolean && waitCycles < 200) {
          if (dut.io.out.valid.peek().litToBoolean) {
            received = received :+ dut.io.out.bits.peek().litValue.toInt
          }
          dut.clock.step()
          waitCycles += 1
        }
        assert(dut.io.in.ready.peek().litToBoolean, "UartTx never became ready")
        dut.io.in.valid.poke(true.B)
        dut.io.in.bits.poke(b.U)
        if (dut.io.out.valid.peek().litToBoolean) {
          received = received :+ dut.io.out.bits.peek().litValue.toInt
        }
        dut.clock.step()
        dut.io.in.valid.poke(false.B)
      }

      var cycles = 0
      while (received.length < bytesToSend.length && cycles < 300) {
        if (dut.io.out.valid.peek().litToBoolean) {
          received = received :+ dut.io.out.bits.peek().litValue.toInt
        }
        dut.clock.step()
        cycles += 1
      }

      assert(
        received == bytesToSend,
        s"Expected $bytesToSend, got $received"
      )
    }
  }

  "UartRx" should "ignore sustained low break and framing-error frames then recover" in {
    simulate(new UartRx) { dut =>
      val baud = 8
      dut.io.baudCycles.poke(baud.U)
      dut.io.rx.poke(true.B)
      dut.reset.poke(true.B)
      dut.clock.step()
      dut.reset.poke(false.B)
      dut.clock.step(3)

      // Hold line low across >3 frame durations (line break): must emit nothing.
      dut.io.rx.poke(false.B)
      for (_ <- 0 until (baud * 35)) {
        assert(!dut.io.out.valid.peek().litToBoolean)
        dut.clock.step()
      }

      // Return idle high, then send a frame with stop bit = 0 (framing error).
      dut.io.rx.poke(true.B)
      for (_ <- 0 until (baud * 2)) {
        assert(!dut.io.out.valid.peek().litToBoolean)
        dut.clock.step()
      }
      dut.io.rx.poke(false.B) // start bit
      for (_ <- 0 until baud) {
        assert(!dut.io.out.valid.peek().litToBoolean)
        dut.clock.step()
      }
      val badByte = 0x55
      for (bit <- 0 until 8) {
        dut.io.rx.poke(((badByte >> bit) & 1) != 0)
        for (_ <- 0 until baud) {
          assert(!dut.io.out.valid.peek().litToBoolean)
          dut.clock.step()
        }
      }
      dut.io.rx.poke(false.B) // bad stop bit, held low afterward
      for (_ <- 0 until (baud * 4)) {
        assert(!dut.io.out.valid.peek().litToBoolean)
        dut.clock.step()
      }

      // Return idle high and send two valid back-to-back bytes.
      dut.io.rx.poke(true.B)
      dut.clock.step(baud * 2)

      var received = Seq.empty[Int]
      def stepAndSample(n: Int): Unit = {
        for (_ <- 0 until n) {
          if (dut.io.out.valid.peek().litToBoolean) {
            received = received :+ dut.io.out.bits.peek().litValue.toInt
          }
          dut.clock.step()
        }
      }

      val expected = Seq(0xa5, 0x3c)
      for (b <- expected) {
        dut.io.rx.poke(false.B)
        stepAndSample(baud)
        for (bit <- 0 until 8) {
          dut.io.rx.poke(((b >> bit) & 1) != 0)
          stepAndSample(baud)
        }
        dut.io.rx.poke(true.B)
        stepAndSample(baud)
      }
      stepAndSample(baud * 2)

      assert(
        received == expected,
        s"Expected $expected after recovery, got $received"
      )
    }
  }

  "UartBridge" should "respond to CMD_PING after discarding non-0xA5 noise bytes" in {
    simulate(new UartBridge) { dut =>
      resetBridge(dut)
      sendUartByte(dut.io.uartRx, dut.clock, testBaud, 0x00)
      sendUartByte(dut.io.uartRx, dut.clock, testBaud, 0x55)
      sendUartByte(dut.io.uartRx, dut.clock, testBaud, 0xff)
      sendFrame(dut, UartProtocol.CmdPing)
      val (status, payload) = recvFrame(dut)
      assert(status == UartProtocol.RspPong)
      assert(payload == Seq(UartProtocol.Version))
    }
  }

  it should "report RSP_ERR(0x01) on bad checksum and RSP_ERR(0x02) on unknown cmd" in {
    simulate(new UartBridge) { dut =>
      resetBridge(dut)

      sendFrame(dut, UartProtocol.CmdPing, corruptChecksum = true)
      val (st1, pl1) = recvFrame(dut)
      assert(st1 == UartProtocol.RspErr)
      assert(pl1 == Seq(UartProtocol.ErrBadChecksum))

      sendFrame(dut, 0x7e)
      val (st2, pl2) = recvFrame(dut)
      assert(st2 == UartProtocol.RspErr)
      assert(pl2 == Seq(UartProtocol.ErrUnknownCmd))
    }
  }

  it should "report RSP_ERR(0x03) on invalid IMEM_RESP/DMEM_RESP and enforce POLL priority" in {
    simulate(new UartBridge) { dut =>
      resetBridge(dut)

      val zero64 = Seq.fill(8)(0)
      sendFrame(dut, UartProtocol.CmdImemResp, zero64)
      assert(
        recvFrame(dut) == (
          UartProtocol.RspErr,
          Seq(UartProtocol.ErrInvalidState)
        )
      )

      sendFrame(dut, UartProtocol.CmdDmemResp, zero64)
      assert(
        recvFrame(dut) == (
          UartProtocol.RspErr,
          Seq(UartProtocol.ErrInvalidState)
        )
      )

      sendFrame(dut, UartProtocol.CmdPoll)
      assert(recvFrame(dut) == (UartProtocol.RspEvBusy, Seq.empty))

      dut.io.imem.req.valid.poke(true.B)
      dut.io.imem.req.bits.addr.poke("h0000000000000018".U)
      dut.io.dmem.req.valid.poke(true.B)
      dut.io.dmem.req.bits.addr.poke("h0000000000000200".U)
      sendFrame(dut, UartProtocol.CmdPoll)
      val (stImem, plImem) = recvFrame(dut)
      assert(stImem == UartProtocol.RspEvImemReq)
      assert(plImem == Seq(0x18, 0, 0, 0, 0, 0, 0, 0))

      dut.io.retire.valid.poke(true.B)
      dut.io.retire.pc.poke("h0000000000000010".U)
      dut.clock.step()
      dut.io.retire.valid.poke(false.B)

      sendFrame(dut, UartProtocol.CmdImemResp, zero64)
      assert(
        recvFrame(dut) == (
          UartProtocol.RspErr,
          Seq(UartProtocol.ErrInvalidState)
        )
      )

      sendFrame(dut, UartProtocol.CmdPoll)
      val (stRetire, plRetire) = recvFrame(dut)
      assert(stRetire == UartProtocol.RspEvRetire)
      assert(plRetire.length == 43)
      assert(plRetire.take(8) == Seq(0x10, 0, 0, 0, 0, 0, 0, 0))

      dut.io.imem.req.valid.poke(false.B)
      sendFrame(dut, UartProtocol.CmdPoll)
      val (stDmem, plDmem) = recvFrame(dut)
      assert(stDmem == UartProtocol.RspEvDmemReq)
      assert(plDmem.length == 18)
    }
  }

  it should "pulse coreReset for at least 2 cycles and clear retirePending on CMD_RESET" in {
    simulate(new UartBridge) { dut =>
      resetBridge(dut)
      dut.io.retire.valid.poke(true.B)
      dut.clock.step()
      dut.io.retire.valid.poke(false.B)

      sendFrame(dut, UartProtocol.CmdReset)
      var resetHighCycles = 0
      var sawAck = false
      var waitCycles = 0
      while (!sawAck && waitCycles < 300) {
        if (dut.io.coreReset.peek().litToBoolean) {
          resetHighCycles += 1
        }
        if (!dut.io.uartTx.peek().litToBoolean) {
          val magic = recvUartByte(dut.io.uartTx, dut.clock, testBaud)
          val status = recvUartByte(dut.io.uartTx, dut.clock, testBaud)
          val csum = recvUartByte(dut.io.uartTx, dut.clock, testBaud)
          assert(magic == UartProtocol.RspMagic)
          assert(status == UartProtocol.RspAck)
          assert(csum == (magic ^ status))
          sawAck = true
        } else {
          dut.clock.step()
          waitCycles += 1
        }
      }
      assert(sawAck)
      assert(
        resetHighCycles >= 2,
        s"Expected coreReset >= 2 cycles, got $resetHighCycles"
      )

      sendFrame(dut, UartProtocol.CmdPoll)
      assert(recvFrame(dut) == (UartProtocol.RspEvBusy, Seq.empty))
    }
  }

  it should "handshake IMEM/DMEM and latch retire.valid while UART TX is busy" in {
    simulate(new UartBridge) { dut =>
      resetBridge(dut)
      dut.io.imem.req.valid.poke(true.B)

      val instrWord = Seq(0xef, 0xcd, 0xab, 0x89, 0x67, 0x45, 0x23, 0x01)
      sendFrame(dut, UartProtocol.CmdImemResp, instrWord)

      var sawReqReady = false
      var sawRespValid = false
      var respWord = BigInt(0)
      var wait = 0
      while (!sawRespValid && wait < 100) {
        if (dut.io.imem.req.ready.peek().litToBoolean) {
          assert(!sawReqReady, "imem.req.ready must pulse for 1 cycle")
          sawReqReady = true
          dut.io.imem.req.valid.poke(false.B)
        }
        if (dut.io.imem.resp.valid.peek().litToBoolean) {
          assert(sawReqReady, "imem.resp.valid must follow imem.req.ready")
          sawRespValid = true
          respWord = dut.io.imem.resp.bits.peek().litValue
        } else {
          dut.clock.step()
          wait += 1
        }
      }
      assert(sawReqReady && sawRespValid)
      assert(respWord == BigInt("0123456789abcdef", 16))

      val magic = recvUartByte(dut.io.uartTx, dut.clock, testBaud)
      assert(magic == UartProtocol.RspMagic)

      // Pulse retire.valid while RSP_ACK status/checksum is shifting out on uartTx
      dut.io.retire.valid.poke(true.B)
      dut.io.retire.pc.poke("h0000000000000008".U)
      dut.io.retire.word.poke("h0123456789abcdef".U)
      dut.io.retire.wbValid.poke(true.B)
      dut.io.retire.wbAddr.poke(31.U)
      dut.io.retire.wbData.poke("h1122334455667788".U)
      dut.clock.step()
      dut.io.retire.valid.poke(false.B)

      val status = recvUartByte(dut.io.uartTx, dut.clock, testBaud)
      val csum = recvUartByte(dut.io.uartTx, dut.clock, testBaud)
      assert(status == UartProtocol.RspAck)
      assert(csum == (magic ^ status))

      sendFrame(dut, UartProtocol.CmdPoll)
      val (st, pl) = recvFrame(dut)
      assert(st == UartProtocol.RspEvRetire)
      assert(pl.slice(0, 8) == Seq(8, 0, 0, 0, 0, 0, 0, 0))
      assert(pl.slice(8, 16) == instrWord)
      assert(pl(16) == (0x80 | 31))
      assert(
        pl.slice(17, 25) == Seq(0x88, 0x77, 0x66, 0x55, 0x44, 0x33, 0x22, 0x11)
      )
    }
  }
}
