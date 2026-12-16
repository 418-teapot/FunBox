FUNBOX_MILL ?= mill

# A real file target: phony would rebuild the FPGA on every run.
FUNBOX_PROGRAM_SRC := funbox/programs/selftest.s
FUNBOX_PROGRAM_BIN := out/funbox/selftest.bin
FUNBOX_PROGRAM_MEM := out/funbox/selftest.mem
FUNBOX_PROGRAM_TRACE := out/funbox/selftest.jsonl
FUNBOX_AS := out/cargo/debug/fun-as
FUNBOX_ISS := out/cargo/debug/fun-iss
FUNBOX_RAM_BYTES := 2048

FUNBOX_RTL := out/funbox/verilog.dest/FunBox.sv
FUNBOX_RTL_INPUTS := build.mill .mill-jvm-version \
	$(shell find funbox/src -name '*.scala') \
	$(FUNBOX_PROGRAM_BIN) $(FUNBOX_PROGRAM_TRACE)

FUNBOX_CORE_RTL := out/funbox/coreVerilog.dest/Core.sv
FUNBOX_CORE_RTL_INPUTS := build.mill .mill-jvm-version \
	funbox/src/FunBox.scala \
	$(wildcard funbox/src/isa/*.scala funbox/src/core/*.scala)

.PHONY: funbox funbox-core funbox-test funbox-format funbox-check funbox-clean

funbox: $(FUNBOX_RTL) $(FUNBOX_CORE_RTL)

funbox-core: $(FUNBOX_CORE_RTL)

$(FUNBOX_PROGRAM_BIN): $(FUNBOX_PROGRAM_SRC) $(FUNBOX_AS)
	mkdir -p $(@D)
	$(FUNBOX_AS) $< -o $@

$(FUNBOX_PROGRAM_MEM): scripts/funbox/flow.mk
	mkdir -p $(@D)
	dd if=/dev/zero of=$@ bs=$(FUNBOX_RAM_BYTES) count=1 2>/dev/null

$(FUNBOX_PROGRAM_TRACE): $(FUNBOX_PROGRAM_BIN) $(FUNBOX_PROGRAM_MEM) $(FUNBOX_ISS)
	mkdir -p $(@D)
	$(FUNBOX_ISS) $< --mem generic:0x0=$(FUNBOX_PROGRAM_MEM) -o $@

$(FUNBOX_RTL): $(FUNBOX_RTL_INPUTS)
	$(FUNBOX_MILL) funbox.verilog

$(FUNBOX_CORE_RTL): $(FUNBOX_CORE_RTL_INPUTS)
	$(FUNBOX_MILL) funbox.coreVerilog

funbox-test:
	$(FUNBOX_MILL) funbox.test

funbox-format:
	$(FUNBOX_MILL) funbox.reformat
	$(FUNBOX_MILL) funbox.test.reformat

funbox-check:
	$(FUNBOX_MILL) funbox.checkFormat
	$(FUNBOX_MILL) funbox.test.checkFormat

funbox-clean:
	$(FUNBOX_MILL) clean
	rm -f -- $(FUNBOX_PROGRAM_BIN) $(FUNBOX_PROGRAM_MEM) $(FUNBOX_PROGRAM_TRACE)
