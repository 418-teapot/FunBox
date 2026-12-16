package funbox.uart

import chisel3._
import chisel3.util._
import funbox.core.{DmemPort, ImemPort, RetireTrace}

/** UART bridge protocol constants (v1). */
object UartProtocol {
  val ReqMagic = 0xa5
  val RspMagic = 0x5a
  val Version = 0x01

  val CmdPing = 0x01
  val CmdReset = 0x02
  val CmdPoll = 0x03
  val CmdImemResp = 0x04
  val CmdDmemResp = 0x05

  val RspAck = 0x80
  val RspPong = 0x81
  val RspEvRetire = 0x90
  val RspEvImemReq = 0x91
  val RspEvDmemReq = 0x92
  val RspEvBusy = 0x93
  val RspErr = 0xff

  val ErrBadChecksum = 0x01
  val ErrUnknownCmd = 0x02
  val ErrInvalidState = 0x03
}

/** Ports connecting `UartBridge` to external UART pins and internal `Core`. */
class UartBridgeIO extends Bundle {
  val baudCycles = Input(UInt(16.W))
  val uartRx = Input(Bool())
  val uartTx = Output(Bool())

  val coreReset = Output(Bool())
  val imem = Flipped(new ImemPort)
  val dmem = Flipped(new DmemPort)
  val retire = Input(new RetireTrace)
}

/** UART-to-Core bus proxy bridge implementing UART binary protocol v1. */
class UartBridge extends Module {
  val io = IO(new UartBridgeIO)

  private object State extends ChiselEnum {
    val sRxMagic, sRxCmd, sRxPayload, sRxCsum, sReset, sTxMagic, sTxStatus,
        sTxPayload, sTxCsum = Value
  }

  private val rx = Module(new UartRx)
  private val tx = Module(new UartTx)
  rx.io.baudCycles := io.baudCycles
  rx.io.rx := io.uartRx
  tx.io.baudCycles := io.baudCycles
  io.uartTx := tx.io.tx

  private val state = RegInit(State.sRxMagic)
  private val cmdReg = RegInit(0.U(8.W))
  private val unknownCmd = RegInit(false.B)
  private val rxXor = RegInit(0.U(8.W))
  private val rxPayloadIdx = RegInit(0.U(3.W))
  private val rxPayload = RegInit(VecInit(Seq.fill(8)(0.U(8.W))))

  private val rspStatus = RegInit(0.U(8.W))
  private val rspLen = RegInit(0.U(6.W))
  private val txXor = RegInit(0.U(8.W))
  private val txBuf = RegInit(VecInit(Seq.fill(43)(0.U(8.W))))

  private val coreResetReg = RegInit(false.B)
  private val resetCnt = RegInit(0.U(2.W))

  private val retirePending = RegInit(false.B)
  private val retireLatch = RegInit(0.U.asTypeOf(new RetireTrace))
  private val clearRetirePending = WireDefault(false.B)

  // Always capture retire pulses outside reset even while UART TX is busy.
  when(coreResetReg) {
    retirePending := false.B
  }.elsewhen(io.retire.valid) {
    retirePending := true.B
    retireLatch := io.retire
  }.elsewhen(clearRetirePending) {
    retirePending := false.B
  }

  private val imemReqReadyReg = RegInit(false.B)
  private val imemRespValidReg = RegInit(false.B)
  private val imemWordReg = RegInit(0.U(64.W))

  private val dmemReqReadyReg = RegInit(false.B)
  private val dmemRespValidReg = RegInit(false.B)
  private val dmemRdataReg = RegInit(0.U(64.W))

  imemReqReadyReg := false.B
  imemRespValidReg := imemReqReadyReg && !coreResetReg
  dmemReqReadyReg := false.B
  dmemRespValidReg := dmemReqReadyReg && !coreResetReg

  when(coreResetReg) {
    imemReqReadyReg := false.B
    imemRespValidReg := false.B
    dmemReqReadyReg := false.B
    dmemRespValidReg := false.B
  }

  io.coreReset := coreResetReg
  io.imem.req.ready := imemReqReadyReg
  io.imem.resp.valid := imemRespValidReg
  io.imem.resp.bits := imemWordReg
  io.dmem.req.ready := dmemReqReadyReg
  io.dmem.resp.valid := dmemRespValidReg
  io.dmem.resp.bits.rdata := dmemRdataReg

  tx.io.in.valid := false.B
  tx.io.in.bits := 0.U

  private def writeLe64(buf: Vec[UInt], offset: Int, value: UInt): Unit = {
    for (i <- 0 until 8) {
      buf(offset + i) := value(i * 8 + 7, i * 8)
    }
  }

  private def startError(errCode: Int): Unit = {
    rspStatus := UartProtocol.RspErr.U
    rspLen := 1.U
    txBuf(0) := errCode.U
    state := State.sTxMagic
  }

  private val rxWord64 = Cat((0 until 8).reverse.map(rxPayload(_)))

  switch(state) {
    is(State.sRxMagic) {
      when(rx.io.out.valid && (rx.io.out.bits === UartProtocol.ReqMagic.U)) {
        rxXor := UartProtocol.ReqMagic.U
        state := State.sRxCmd
      }
    }
    is(State.sRxCmd) {
      when(rx.io.out.valid) {
        val cmd = rx.io.out.bits
        cmdReg := cmd
        rxXor := rxXor ^ cmd
        rxPayloadIdx := 0.U
        val hasPayload =
          (cmd === UartProtocol.CmdImemResp.U) ||
            (cmd === UartProtocol.CmdDmemResp.U)
        val knownNoPayload =
          (cmd === UartProtocol.CmdPing.U) ||
            (cmd === UartProtocol.CmdReset.U) ||
            (cmd === UartProtocol.CmdPoll.U)
        unknownCmd := !(hasPayload || knownNoPayload)
        when(hasPayload) {
          state := State.sRxPayload
        }.otherwise {
          state := State.sRxCsum
        }
      }
    }
    is(State.sRxPayload) {
      when(rx.io.out.valid) {
        rxPayload(rxPayloadIdx) := rx.io.out.bits
        rxXor := rxXor ^ rx.io.out.bits
        when(rxPayloadIdx === 7.U) {
          state := State.sRxCsum
        }.otherwise {
          rxPayloadIdx := rxPayloadIdx + 1.U
        }
      }
    }
    is(State.sRxCsum) {
      when(rx.io.out.valid) {
        when(rx.io.out.bits =/= rxXor) {
          startError(UartProtocol.ErrBadChecksum)
        }.elsewhen(unknownCmd) {
          startError(UartProtocol.ErrUnknownCmd)
        }.otherwise {
          switch(cmdReg) {
            is(UartProtocol.CmdPing.U) {
              rspStatus := UartProtocol.RspPong.U
              rspLen := 1.U
              txBuf(0) := UartProtocol.Version.U
              state := State.sTxMagic
            }
            is(UartProtocol.CmdReset.U) {
              coreResetReg := true.B
              resetCnt := 0.U
              state := State.sReset
            }
            is(UartProtocol.CmdPoll.U) {
              when(retirePending) {
                clearRetirePending := true.B
                rspStatus := UartProtocol.RspEvRetire.U
                rspLen := 43.U
                writeLe64(txBuf, 0, retireLatch.pc)
                writeLe64(txBuf, 8, retireLatch.word)
                txBuf(16) := Cat(
                  retireLatch.wbValid,
                  0.U(1.W),
                  retireLatch.wbAddr
                )
                writeLe64(txBuf, 17, retireLatch.wbData)
                txBuf(25) := Cat(
                  retireLatch.memValid,
                  retireLatch.memIsWrite,
                  retireLatch.memSpace(2, 0),
                  0.U(1.W),
                  retireLatch.memWidth(1, 0)
                )
                txBuf(26) := Cat(0.U(5.W), retireLatch.memCache(2, 0))
                writeLe64(txBuf, 27, retireLatch.memAddr)
                writeLe64(txBuf, 35, retireLatch.memValue)
                state := State.sTxMagic
              }.elsewhen(io.imem.req.valid) {
                rspStatus := UartProtocol.RspEvImemReq.U
                rspLen := 8.U
                writeLe64(txBuf, 0, io.imem.req.bits.addr)
                state := State.sTxMagic
              }.elsewhen(io.dmem.req.valid) {
                rspStatus := UartProtocol.RspEvDmemReq.U
                rspLen := 18.U
                txBuf(0) := Cat(
                  io.dmem.req.bits.isWrite,
                  0.U(1.W),
                  io.dmem.req.bits.space(2, 0),
                  0.U(1.W),
                  io.dmem.req.bits.accessWidth(1, 0)
                )
                txBuf(1) := Cat(0.U(5.W), io.dmem.req.bits.cache(2, 0))
                writeLe64(txBuf, 2, io.dmem.req.bits.addr)
                writeLe64(txBuf, 10, io.dmem.req.bits.wdata)
                state := State.sTxMagic
              }.otherwise {
                rspStatus := UartProtocol.RspEvBusy.U
                rspLen := 0.U
                state := State.sTxMagic
              }
            }
            is(UartProtocol.CmdImemResp.U) {
              when(!io.imem.req.valid || retirePending) {
                startError(UartProtocol.ErrInvalidState)
              }.otherwise {
                imemReqReadyReg := true.B
                imemWordReg := rxWord64
                rspStatus := UartProtocol.RspAck.U
                rspLen := 0.U
                state := State.sTxMagic
              }
            }
            is(UartProtocol.CmdDmemResp.U) {
              when(!io.dmem.req.valid) {
                startError(UartProtocol.ErrInvalidState)
              }.otherwise {
                dmemReqReadyReg := true.B
                dmemRdataReg := rxWord64
                rspStatus := UartProtocol.RspAck.U
                rspLen := 0.U
                state := State.sTxMagic
              }
            }
          }
        }
      }
    }
    is(State.sReset) {
      when(resetCnt === 2.U) {
        coreResetReg := false.B
        rspStatus := UartProtocol.RspAck.U
        rspLen := 0.U
        state := State.sTxMagic
      }.otherwise {
        resetCnt := resetCnt + 1.U
      }
    }
    is(State.sTxMagic) {
      tx.io.in.valid := true.B
      tx.io.in.bits := UartProtocol.RspMagic.U
      when(tx.io.in.fire) {
        txXor := UartProtocol.RspMagic.U
        state := State.sTxStatus
      }
    }
    is(State.sTxStatus) {
      tx.io.in.valid := true.B
      tx.io.in.bits := rspStatus
      when(tx.io.in.fire) {
        txXor := txXor ^ rspStatus
        when(rspLen === 0.U) {
          state := State.sTxCsum
        }.otherwise {
          state := State.sTxPayload
        }
      }
    }
    is(State.sTxPayload) {
      val b = txBuf(0)
      tx.io.in.valid := true.B
      tx.io.in.bits := b
      when(tx.io.in.fire) {
        txXor := txXor ^ b
        for (i <- 0 until 42) {
          txBuf(i) := txBuf(i + 1)
        }
        txBuf(42) := 0.U
        when(rspLen === 1.U) {
          state := State.sTxCsum
        }.otherwise {
          rspLen := rspLen - 1.U
        }
      }
    }
    is(State.sTxCsum) {
      tx.io.in.valid := true.B
      tx.io.in.bits := txXor
      when(tx.io.in.fire) {
        state := State.sRxMagic
      }
    }
  }
}
