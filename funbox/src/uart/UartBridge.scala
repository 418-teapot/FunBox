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

  private object TxKind extends ChiselEnum {
    val kImm, kRetire, kImem, kDmem = Value
  }

  private val rspStatus = RegInit(0.U(8.W))
  private val hasPayload = RegInit(false.B)
  private val txKind = RegInit(TxKind.kImm)
  private val byteIdx = RegInit(0.U(3.W))
  private val txImmByte = RegInit(0.U(8.W))
  private val txByteReg = RegInit(0.U(8.W))
  private val txLastByte = RegInit(false.B)
  private val txXor = RegInit(0.U(8.W))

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

  private val dmemReqReadyReg = RegInit(false.B)
  private val dmemRespValidReg = RegInit(false.B)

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

  private val rxWord64 = Cat((0 until 8).reverse.map(rxPayload(_)))

  io.coreReset := coreResetReg
  io.imem.req.ready := imemReqReadyReg
  io.imem.resp.valid := imemRespValidReg
  io.imem.resp.bits := rxWord64
  io.dmem.req.ready := dmemReqReadyReg
  io.dmem.resp.valid := dmemRespValidReg
  io.dmem.resp.bits.rdata := rxWord64

  tx.io.in.valid := false.B
  tx.io.in.bits := 0.U

  private def selectByte(value: UInt, idx: UInt): UInt =
    VecInit((0 until 8).map(i => value(i * 8 + 7, i * 8)))(idx)

  private val retireWbFlags =
    Cat(retireLatch.wbValid, retireLatch.halted, retireLatch.wbAddr)
  private val retireMemFlags0 = Cat(
    retireLatch.memValid,
    retireLatch.memIsWrite,
    retireLatch.memSpace(2, 0),
    0.U(1.W),
    retireLatch.memWidth(1, 0)
  )
  private val retireMemFlags1 = Cat(
    retireLatch.predWbValid,
    retireLatch.predWbAddr,
    retireLatch.predWbData,
    retireLatch.memCache(2, 0)
  )
  private val dmemFlags0 = Cat(
    io.dmem.req.bits.isWrite,
    0.U(1.W),
    io.dmem.req.bits.space(2, 0),
    0.U(1.W),
    io.dmem.req.bits.accessWidth(1, 0)
  )
  private val dmemFlags1 = Cat(0.U(5.W), io.dmem.req.bits.cache(2, 0))

  private sealed trait TxField
  private case class WordField(value: UInt) extends TxField
  private case class ByteField(value: UInt) extends TxField

  // Declarative per-kind payload layouts; indices and widths are derived below
  // to avoid hand-maintained mux indices while preserving two-level selection.
  private val txLayouts: Seq[(TxKind.Type, Seq[TxField])] = Seq(
    TxKind.kImm -> Seq(ByteField(txImmByte)),
    TxKind.kRetire -> Seq(
      WordField(retireLatch.pc),
      WordField(retireLatch.word),
      ByteField(retireWbFlags),
      WordField(retireLatch.wbData),
      ByteField(retireMemFlags0),
      ByteField(retireMemFlags1),
      WordField(retireLatch.memAddr),
      WordField(retireLatch.memValue)
    ),
    TxKind.kImem -> Seq(WordField(io.imem.req.bits.addr)),
    TxKind.kDmem -> Seq(
      ByteField(dmemFlags0),
      ByteField(dmemFlags1),
      WordField(io.dmem.req.bits.addr),
      WordField(io.dmem.req.bits.wdata)
    )
  )

  private val allWords = txLayouts
    .flatMap(_._2)
    .collect { case WordField(v) => v }
    .distinct
  private val allFlags = txLayouts
    .flatMap(_._2)
    .collect { case ByteField(v) => v }
    .distinct
  private val wordIndex = allWords.zipWithIndex.toMap
  private val flagIndex = allFlags.zipWithIndex.toMap
  private val wordSelWidth = log2Ceil(allWords.length).max(1)
  private val flagSelWidth = log2Ceil(allFlags.length).max(1)
  private val fieldIdxWidth = log2Ceil(txLayouts.map(_._2.length).max).max(1)
  private val fieldIdx = RegInit(0.U(fieldIdxWidth.W))

  private val wordBytes = VecInit(allWords.map(selectByte(_, byteIdx)))
  private val flagBytes = VecInit(allFlags)

  private val perKind = txLayouts.map { case (kind, fields) =>
    require(
      isPow2(fields.length),
      s"TxKind $kind field count (${fields.length}) must be a power of 2"
    )
    val (isWord, wSel, fSel) = if (fields.length == 1) {
      fields.head match {
        case WordField(v) =>
          (true.B, wordIndex(v).U(wordSelWidth.W), 0.U(flagSelWidth.W))
        case ByteField(v) =>
          (false.B, 0.U(wordSelWidth.W), flagIndex(v).U(flagSelWidth.W))
      }
    } else {
      val idxLow = fieldIdx(log2Ceil(fields.length) - 1, 0)
      val isWordVec = VecInit(fields.map(_.isInstanceOf[WordField].B))
      val wSelVec = VecInit(fields.map {
        case WordField(v) => wordIndex(v).U(wordSelWidth.W)
        case ByteField(_) => 0.U(wordSelWidth.W)
      })
      val fSelVec = VecInit(fields.map {
        case WordField(_) => 0.U(flagSelWidth.W)
        case ByteField(v) => flagIndex(v).U(flagSelWidth.W)
      })
      (isWordVec(idxLow), wSelVec(idxLow), fSelVec(idxLow))
    }
    (kind, isWord, wSel, fSel, (fields.length - 1).U(fieldIdx.getWidth.W))
  }

  private val fieldIsWord =
    MuxLookup(txKind, false.B)(perKind.map(e => e._1 -> e._2))
  private val wordSel =
    MuxLookup(txKind, 0.U(wordSelWidth.W))(perKind.map(e => e._1 -> e._3))
  private val flagSel =
    MuxLookup(txKind, 0.U(flagSelWidth.W))(perKind.map(e => e._1 -> e._4))
  private val lastField =
    MuxLookup(txKind, 0.U(fieldIdx.getWidth.W))(perKind.map(e => e._1 -> e._5))

  private val txPayloadByte =
    Mux(fieldIsWord, wordBytes(wordSel), flagBytes(flagSel))
  private val isLastByteOfField = !fieldIsWord || (byteIdx === 7.U)
  private val isLastPayloadByte = (fieldIdx === lastField) && isLastByteOfField

  private def advanceTxCursor(): Unit = {
    when(isLastByteOfField) {
      fieldIdx := fieldIdx + 1.U
      byteIdx := 0.U
    }.otherwise {
      byteIdx := byteIdx + 1.U
    }
  }

  private def prefetchNextByte(): Unit = {
    txByteReg := txPayloadByte
    txLastByte := isLastPayloadByte
    when(!isLastPayloadByte) {
      advanceTxCursor()
    }
  }

  private def startResponse(
      status: Int,
      kind: Option[TxKind.Type] = None,
      immByte: Option[Int] = None
  ): Unit = {
    rspStatus := status.U
    hasPayload := kind.isDefined.B
    kind.foreach { k =>
      txKind := k
      fieldIdx := 0.U
      byteIdx := 0.U
    }
    immByte.foreach(b => txImmByte := b.U)
    state := State.sTxMagic
  }

  private def startError(errCode: Int): Unit =
    startResponse(UartProtocol.RspErr, Some(TxKind.kImm), Some(errCode))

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
        val rxHasPayload =
          (cmd === UartProtocol.CmdImemResp.U) ||
            (cmd === UartProtocol.CmdDmemResp.U)
        val knownNoPayload =
          (cmd === UartProtocol.CmdPing.U) ||
            (cmd === UartProtocol.CmdReset.U) ||
            (cmd === UartProtocol.CmdPoll.U)
        unknownCmd := !(rxHasPayload || knownNoPayload)
        when(rxHasPayload) {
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
              startResponse(
                UartProtocol.RspPong,
                Some(TxKind.kImm),
                Some(UartProtocol.Version)
              )
            }
            is(UartProtocol.CmdReset.U) {
              coreResetReg := true.B
              resetCnt := 0.U
              state := State.sReset
            }
            is(UartProtocol.CmdPoll.U) {
              when(retirePending) {
                clearRetirePending := true.B
                startResponse(UartProtocol.RspEvRetire, Some(TxKind.kRetire))
              }.elsewhen(io.imem.req.valid) {
                startResponse(UartProtocol.RspEvImemReq, Some(TxKind.kImem))
              }.elsewhen(io.dmem.req.valid) {
                startResponse(UartProtocol.RspEvDmemReq, Some(TxKind.kDmem))
              }.otherwise {
                startResponse(UartProtocol.RspEvBusy)
              }
            }
            is(UartProtocol.CmdImemResp.U) {
              when(!io.imem.req.valid || retirePending) {
                startError(UartProtocol.ErrInvalidState)
              }.otherwise {
                imemReqReadyReg := true.B
                startResponse(UartProtocol.RspAck)
              }
            }
            is(UartProtocol.CmdDmemResp.U) {
              when(!io.dmem.req.valid) {
                startError(UartProtocol.ErrInvalidState)
              }.otherwise {
                dmemReqReadyReg := true.B
                startResponse(UartProtocol.RspAck)
              }
            }
          }
        }
      }
    }
    is(State.sReset) {
      when(resetCnt === 2.U) {
        coreResetReg := false.B
        startResponse(UartProtocol.RspAck)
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
        when(!hasPayload) {
          state := State.sTxCsum
        }.otherwise {
          prefetchNextByte()
          state := State.sTxPayload
        }
      }
    }
    is(State.sTxPayload) {
      tx.io.in.valid := true.B
      tx.io.in.bits := txByteReg
      when(tx.io.in.fire) {
        txXor := txXor ^ txByteReg
        when(txLastByte) {
          state := State.sTxCsum
        }.otherwise {
          prefetchNextByte()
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
