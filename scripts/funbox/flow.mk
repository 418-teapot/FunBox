FUNBOX_MILL ?= mill

# A real file target: phony would rebuild the FPGA on every run.
FUNBOX_PROGRAM_SRC := funbox/programs/selftest.s
FUNBOX_PROGRAM_BIN := out/funbox/selftest.bin
FUNBOX_PROGRAM_TRACE := out/funbox/selftest.jsonl
FUNBOX_AS := out/cargo/debug/fun-as
FUNBOX_ISS := out/cargo/debug/fun-iss

FUNBOX_RTL := out/funbox/verilog.dest/FunBox.sv
FUNBOX_RTL_INPUTS := build.mill .mill-jvm-version \
	$(shell find funbox/src -name '*.scala') \
	$(FUNBOX_PROGRAM_BIN) $(FUNBOX_PROGRAM_TRACE)

.PHONY: funbox funbox-test funbox-format funbox-check funbox-clean

funbox: $(FUNBOX_RTL)

$(FUNBOX_PROGRAM_BIN): $(FUNBOX_PROGRAM_SRC) $(FUNBOX_AS)
	mkdir -p $(@D)
	$(FUNBOX_AS) $< -o $@

$(FUNBOX_PROGRAM_TRACE): $(FUNBOX_PROGRAM_BIN) $(FUNBOX_ISS)
	mkdir -p $(@D)
	$(FUNBOX_ISS) $< -o $@

$(FUNBOX_RTL): $(FUNBOX_RTL_INPUTS)
	$(FUNBOX_MILL) funbox.verilog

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
	rm -f -- $(FUNBOX_PROGRAM_BIN) $(FUNBOX_PROGRAM_TRACE)
