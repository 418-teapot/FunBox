package funbox.core

import chisel3._
import chisel3.util._
import funbox.core.fpu._
import funbox.isa._

/** Top-level core memory ports and single-cycle retire trace. */
class CoreIO extends Bundle {
  val imem = new ImemPort
  val dmem = new DmemPort
  val retire = Output(new RetireTrace)
}

/** Non-pipelined FSM (`sFetch -> sDecodeRead -> sRegRead -> sExecute ->
  * [sFpWait | sMemReq -> sMemWait] -> sRetire [-> sHalted]`).
  */
class Core extends Module {
  val io = IO(new CoreIO)

  private object State extends ChiselEnum {
    val sFetch, sDecodeRead, sRegRead, sExecute, sFpWait, sMemReq, sMemWait,
        sRetire, sHalted = Value
  }

  private val state = RegInit(State.sFetch)
  private val pc = RegInit(IsaConstants.PcReset.U(IsaConstants.PcWidth.W))

  private val wordReg = RegInit(0.U(IsaConstants.InstrWidth.W))
  private val decReg = RegInit(0.U.asTypeOf(new DecodedInst))
  private val rs1DataReg = RegInit(0.U(IsaConstants.Xlen.W))
  private val rs2DataReg = RegInit(0.U(IsaConstants.Xlen.W))
  private val wbValidReg = RegInit(false.B)
  private val wbDataReg = RegInit(0.U(IsaConstants.Xlen.W))
  private val predWbValidReg = RegInit(false.B)
  private val predWbDataReg = RegInit(false.B)
  private val memValidReg = RegInit(false.B)
  private val memAddrReg = RegInit(0.U(IsaConstants.Xlen.W))
  private val memValueReg = RegInit(0.U(IsaConstants.Xlen.W))
  private val nextPcReg = RegInit(0.U(IsaConstants.PcWidth.W))
  private val haltedReg = RegInit(false.B)

  private val decoder = Module(new Decoder)
  private val regFile = Module(new RegFile)
  private val alu = Module(new Alu)
  private val fpu = Module(new Fpu)
  private val lsu = Module(new Lsu)
  private val bru = Module(new Bru)

  // Decode and synchronous RegFile read overlap in `sDecodeRead`.
  decoder.io.word := io.imem.resp.bits

  regFile.io.raddr1 := decoder.io.out.rs1
  regFile.io.raddr2 := decoder.io.out.rs2
  regFile.io.ren := (state === State.sDecodeRead) && io.imem.resp.valid
  regFile.io.wen := (state === State.sRetire) && wbValidReg
  regFile.io.waddr := decReg.rd
  regFile.io.wdata := wbDataReg
  regFile.io.predRaddr := decReg.mem.pred
  regFile.io.predWen := (state === State.sRetire) && predWbValidReg
  regFile.io.predWaddr := decReg.pd
  regFile.io.predWdata := predWbDataReg

  alu.io.opType := decReg.opType
  alu.io.sat := decReg.sat
  alu.io.isCmp := decReg.isCmp
  alu.io.cond := decReg.cond
  alu.io.rs1Data := rs1DataReg
  alu.io.rs2Data := rs2DataReg

  fpu.io.req.valid :=
    (state === State.sExecute) && (decReg.func === FuncType.Fpu) && !decReg.isCmp
  fpu.io.req.bits.fpOp := decReg.fpOp
  fpu.io.req.bits.fmtOH := decReg.fpFmtOH
  fpu.io.req.bits.rounding := decReg.rounding
  fpu.io.req.bits.sat := decReg.sat
  fpu.io.req.bits.cond := decReg.cond
  fpu.io.req.bits.rs1Data := rs1DataReg
  fpu.io.req.bits.rs2Data := rs2DataReg

  lsu.io.baseData := rs1DataReg
  lsu.io.rs2Data := rs2DataReg
  lsu.io.offset := decReg.mem.offset
  lsu.io.accessWidth := decReg.mem.accessWidth
  lsu.io.ext := decReg.mem.ext
  lsu.io.rdata := io.dmem.resp.bits.rdata

  private val predTaken = regFile.io.predRdata ^ decReg.predInv
  private val doLsu = (decReg.func === FuncType.Lsu) && predTaken

  bru.io.pc := pc
  bru.io.offset := decReg.mem.offset
  bru.io.isBranch := (decReg.func === FuncType.Bru) && !decReg.isExit
  bru.io.predTaken := predTaken
  bru.io.isExit := (decReg.func === FuncType.Bru) && decReg.isExit

  io.imem.req.valid := (state === State.sFetch) && regFile.io.ready
  io.imem.req.bits.addr := pc

  io.dmem.req.valid := state === State.sMemReq
  io.dmem.req.bits.isWrite := decReg.mem.isStore
  io.dmem.req.bits.space := decReg.mem.space
  io.dmem.req.bits.addr := memAddrReg
  io.dmem.req.bits.accessWidth := decReg.mem.accessWidth
  io.dmem.req.bits.cache := decReg.mem.cache
  io.dmem.req.bits.wdata := memValueReg

  io.retire.valid := state === State.sRetire
  io.retire.pc := pc
  io.retire.word := wordReg
  io.retire.wbValid := wbValidReg
  io.retire.wbAddr := decReg.rd
  io.retire.wbData := wbDataReg
  io.retire.predWbValid := predWbValidReg
  io.retire.predWbAddr := Mux(predWbValidReg, decReg.pd, 0.U)
  io.retire.predWbData := predWbDataReg
  io.retire.memValid := memValidReg
  io.retire.memIsWrite := decReg.mem.isStore
  io.retire.memSpace := decReg.mem.space
  io.retire.memAddr := memAddrReg
  io.retire.memWidth := decReg.mem.accessWidth
  io.retire.memValue := memValueReg
  io.retire.memCache := decReg.mem.cache
  io.retire.halted := haltedReg

  switch(state) {
    is(State.sFetch) {
      when(io.imem.req.fire) {
        state := State.sDecodeRead
      }
    }
    is(State.sDecodeRead) {
      when(io.imem.resp.valid) {
        wordReg := io.imem.resp.bits
        decReg := decoder.io.out
        state := State.sRegRead
      }
    }
    is(State.sRegRead) {
      val aluImmSign =
        (decReg.func === FuncType.Alu) && decReg.opType(0) && decReg.imm(31)
      val immWord = Cat(Fill(32, aluImmSign), decReg.imm)
      val useImmReg =
        decReg.useImm &&
          (decReg.func === FuncType.Alu || decReg.func === FuncType.Fpu)
      rs1DataReg := regFile.io.rdata1
      rs2DataReg := Mux(useImmReg, immWord, regFile.io.rdata2)
      state := State.sExecute
    }
    is(State.sExecute) {
      memValidReg := false.B
      wbValidReg := false.B
      predWbValidReg := false.B
      predWbDataReg := false.B
      nextPcReg := bru.io.nextPc
      haltedReg := bru.io.halted
      when(doLsu) {
        memValidReg := true.B
        memAddrReg := lsu.io.effAddr
        memValueReg := lsu.io.storeData
        state := State.sMemReq
      }.elsewhen((decReg.func === FuncType.Fpu) && !decReg.isCmp) {
        when(fpu.io.req.fire) {
          state := State.sFpWait
        }
      }.otherwise {
        val isAlu = decReg.func === FuncType.Alu
        val isFpuCmp = (decReg.func === FuncType.Fpu) && decReg.isCmp
        val cmpResult = Mux(isFpuCmp, fpu.io.cmpResult, alu.io.cmpResult)
        wbValidReg := isAlu && !decReg.isCmp && decReg.wbEn
        wbDataReg := Mux(isAlu, alu.io.result, 0.U)
        predWbValidReg :=
          (isAlu || isFpuCmp) && decReg.isCmp && decReg.predWbEn
        predWbDataReg :=
          (isAlu || isFpuCmp) && decReg.isCmp && decReg.predWbEn && cmpResult
        state := State.sRetire
      }
    }
    is(State.sFpWait) {
      when(fpu.io.resp.valid) {
        wbValidReg := decReg.wbEn
        wbDataReg := fpu.io.resp.bits
        predWbValidReg := false.B
        predWbDataReg := false.B
        state := State.sRetire
      }
    }
    is(State.sMemReq) {
      when(io.dmem.req.fire) {
        state := State.sMemWait
      }
    }
    is(State.sMemWait) {
      when(io.dmem.resp.valid) {
        predWbValidReg := false.B
        predWbDataReg := false.B
        when(!decReg.mem.isStore) {
          memValueReg := lsu.io.loadRaw
          wbDataReg := lsu.io.loadData
          wbValidReg := decReg.wbEn
        }.otherwise {
          wbValidReg := false.B
        }
        state := State.sRetire
      }
    }
    is(State.sRetire) {
      pc := nextPcReg
      state := Mux(haltedReg, State.sHalted, State.sFetch)
    }
    is(State.sHalted) {
      // Stay halted until reset; imem.req.valid remains false.
    }
  }
}
