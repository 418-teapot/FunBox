ASIC_RTL := $(FUNBOX_CORE_RTL)
STA_SIGNOFF_LIB := $(call STA_LIB,$(STA_SIGNOFF))
STA_LIBS := $(foreach c,$(STA_CORNERS),$(call STA_LIB,$(c)))
STA_SYNTH_OUTPUTS := $(ASIC_OUT_DIR)/synth.v \
	$(ASIC_OUT_DIR)/repaired.v \
	$(ASIC_OUT_DIR)/stat.json \
	$(ASIC_OUT_DIR)/synth.log \
	$(ASIC_OUT_DIR)/repair.log
STA_REPORTS := $(foreach c,$(STA_CORNERS),$(ASIC_OUT_DIR)/sta_$(c).rpt)
PNR_OUTPUTS := $(ASIC_OUT_DIR)/pnr.v \
	$(ASIC_OUT_DIR)/pnr.def \
	$(ASIC_OUT_DIR)/pnr.odb \
	$(ASIC_OUT_DIR)/pnr.spef \
	$(ASIC_OUT_DIR)/pnr.log \
	$(ASIC_OUT_DIR)/pnr_drc.rpt \
	$(ASIC_OUT_DIR)/pnr_stat.json
PNR_REPORTS := $(foreach c,$(STA_CORNERS),$(ASIC_OUT_DIR)/pnr_sta_$(c).rpt)

STA_CLOCK_PERIOD_NS = $(shell awk "BEGIN { printf \"%.4f\", 1000000000.0 / $(ASIC_CLOCK_HZ) }")

STA_YOSYS_SCRIPT = $(if $(ASIC_RTL_OVERRIDES),read_liberty -lib "$(STA_SIGNOFF_LIB)";) \
	read_verilog -sv -DSYNTHESIS $(dir $(ASIC_RTL))*.sv; \
	$(if $(ASIC_RTL_OVERRIDES),read_verilog -sv -DSYNTHESIS -overwrite $(ASIC_RTL_OVERRIDES);) \
	hierarchy -check -top $(ASIC_TOP); \
	$(if $(ASIC_BLACKBOX),blackbox $(ASIC_BLACKBOX);) \
	proc; flatten; opt_expr; opt_clean; check -assert; \
	opt -nodffe -nosdff; fsm; opt; wreduce; peepopt; opt_clean; \
	booth; alumacc; share; opt; \
	memory -nomap; opt_clean; opt -fast -full; memory_map; opt -full; \
	techmap; opt -fast; \
	dfflibmap -liberty "$(STA_SIGNOFF_LIB)"; \
	abc -constr $(ASIC_OUT_DIR)/abc.constr \
		-script scripts/asic/abc.script -liberty "$(STA_SIGNOFF_LIB)"; \
	setundef -zero; splitnets; opt_clean -purge; \
	write_verilog -noattr -noexpr -nohex -nodec $(ASIC_OUT_DIR)/synth.v

STA_STAT_YOSYS_SCRIPT = read_liberty -lib "$(STA_SIGNOFF_LIB)"; \
	read_verilog $(ASIC_OUT_DIR)/repaired.v.tmp; \
	hierarchy -check -top $(ASIC_TOP); \
	tee -q -o $(ASIC_OUT_DIR)/stat.json.tmp stat -liberty "$(STA_SIGNOFF_LIB)" -json

PNR_STAT_YOSYS_SCRIPT = read_liberty -lib "$(STA_SIGNOFF_LIB)"; \
	read_verilog $(ASIC_OUT_DIR)/pnr.v.tmp; \
	hierarchy -check -top $(ASIC_TOP); \
	tee -q -o $(ASIC_OUT_DIR)/pnr_stat.json.tmp stat -liberty "$(STA_SIGNOFF_LIB)" -json

.PHONY: asic asic-pdk asic-synth asic-sta asic-pnr

asic: asic-sta

asic-pdk: $(STA_LIBS)

asic-synth: $(STA_SYNTH_OUTPUTS)

asic-sta: $(STA_REPORTS) $(ASIC_OUT_DIR)/stat.json
	$(ASIC_PYTHON) scripts/sta_report.py \
		--pdk '$(PDK)' \
		--library '$(STA_LIBRARY)' \
		--top '$(ASIC_TOP)' \
		--clock-hz '$(ASIC_CLOCK_HZ)' \
		--nand2-area '$(STA_NAND2_AREA)' \
		--signoff-corner '$(STA_SIGNOFF)' \
		$(foreach m,$(ASIC_BLACKBOX),--blackbox '$(m)') \
		--stat $(ASIC_OUT_DIR)/stat.json \
		$(foreach c,$(STA_CORNERS),--sta '$(c)=$(ASIC_OUT_DIR)/sta_$(c).rpt')

asic-pnr: $(PNR_OUTPUTS) $(PNR_REPORTS)
	$(ASIC_PYTHON) scripts/sta_report.py \
		--title 'ASIC Post-Route PnR & STA' \
		--pdk '$(PDK)' \
		--library '$(STA_LIBRARY)' \
		--top '$(ASIC_TOP)' \
		--clock-hz '$(ASIC_CLOCK_HZ)' \
		--nand2-area '$(STA_NAND2_AREA)' \
		--signoff-corner '$(STA_SIGNOFF)' \
		$(foreach m,$(ASIC_BLACKBOX),--blackbox '$(m)') \
		--stat $(ASIC_OUT_DIR)/pnr_stat.json \
		--pnr-log $(ASIC_OUT_DIR)/pnr.log \
		--drc $(ASIC_OUT_DIR)/pnr_drc.rpt \
		$(foreach c,$(STA_CORNERS),--sta '$(c)=$(ASIC_OUT_DIR)/pnr_sta_$(c).rpt')

$(STA_SIGNOFF_LIB):
	bash $(ASIC_PDK_DIR)/fetch.sh '$(PDK_ROOT)'

$(filter-out $(STA_SIGNOFF_LIB),$(STA_LIBS)) $(STA_TECH_LEF) $(STA_CELL_LEF): $(STA_SIGNOFF_LIB)
	@test -f $@ || bash $(ASIC_PDK_DIR)/fetch.sh '$(PDK_ROOT)'

out/asic/%/synth.v out/asic/%/synth.log: \
	$(ASIC_RTL) $(ASIC_RTL_OVERRIDES) $(STA_SIGNOFF_LIB) \
	$(ASIC_PDK_DIR)/pdk.mk scripts/asic/abc.script
	mkdir -p $(@D)
	printf 'set_driving_cell %s\nset_load %s\n' \
		'$(STA_DRIVING_CELL)' '$(STA_LOAD_FF)' > $(ASIC_OUT_DIR)/abc.constr
	yosys -l $(ASIC_OUT_DIR)/synth.log -p '$(STA_YOSYS_SCRIPT)'

out/asic/%/repaired.v out/asic/%/repair.log out/asic/%/stat.json: \
	out/asic/%/synth.v $(STA_SIGNOFF_LIB) $(STA_TECH_LEF) $(STA_CELL_LEF) \
	$(ASIC_PDK_DIR)/constraints.sdc $(ASIC_PDK_DIR)/pdk.mk \
	scripts/asic/repair.tcl
	STA_TECH_LEF='$(STA_TECH_LEF)' \
		STA_CELL_LEF='$(STA_CELL_LEF)' \
		STA_LIB='$(STA_SIGNOFF_LIB)' \
		STA_RAW_NETLIST='$<' \
		STA_REPAIRED_NETLIST='$(ASIC_OUT_DIR)/repaired.v.tmp' \
		STA_TOP='$(ASIC_TOP)' \
		STA_SDC='$(ASIC_PDK_DIR)/constraints.sdc' \
		STA_CLOCK_PERIOD_NS='$(STA_CLOCK_PERIOD_NS)' \
		STA_MAX_FANOUT='$(STA_MAX_FANOUT)' \
		openroad -no_init -exit scripts/asic/repair.tcl \
		> $(ASIC_OUT_DIR)/repair.log.tmp 2>&1 || { \
			cat $(ASIC_OUT_DIR)/repair.log.tmp >&2; \
			rm -f $(ASIC_OUT_DIR)/repaired.v.tmp $(ASIC_OUT_DIR)/repair.log.tmp; \
			exit 1; \
		}
	yosys -q -p '$(STA_STAT_YOSYS_SCRIPT)' || { \
		rm -f $(ASIC_OUT_DIR)/repaired.v.tmp $(ASIC_OUT_DIR)/repair.log.tmp $(ASIC_OUT_DIR)/stat.json.tmp; \
		exit 1; \
	}
	mv $(ASIC_OUT_DIR)/repaired.v.tmp $(ASIC_OUT_DIR)/repaired.v
	mv $(ASIC_OUT_DIR)/repair.log.tmp $(ASIC_OUT_DIR)/repair.log
	mv $(ASIC_OUT_DIR)/stat.json.tmp $(ASIC_OUT_DIR)/stat.json

$(ASIC_OUT_DIR)/sta_%.rpt: $(ASIC_OUT_DIR)/repaired.v $(STA_LIBS) \
	$(ASIC_PDK_DIR)/constraints.sdc $(ASIC_PDK_DIR)/pdk.mk \
	scripts/asic/sta.tcl
	if ! STA_NETLIST='$<' \
		STA_ODB='' \
		STA_SPEF='' \
		STA_PROPAGATED_CLOCK='' \
		STA_TOP='$(ASIC_TOP)' \
		STA_CORNER='$*' \
		STA_LIB='$(call STA_LIB,$*)' \
		STA_SDC='$(ASIC_PDK_DIR)/constraints.sdc' \
		STA_CLOCK_PERIOD_NS='$(STA_CLOCK_PERIOD_NS)' \
		STA_MAX_FANOUT='$(STA_MAX_FANOUT)' \
		sta -no_init -exit scripts/asic/sta.tcl > $@.tmp 2>&1; then \
		cat $@.tmp >&2; \
		rm -f $@.tmp; \
		exit 1; \
	fi
	mv $@.tmp $@

out/asic/%/pnr.v out/asic/%/pnr.def out/asic/%/pnr.odb out/asic/%/pnr.spef \
	out/asic/%/pnr.log out/asic/%/pnr_drc.rpt out/asic/%/pnr_stat.json: \
	out/asic/%/synth.v $(STA_SIGNOFF_LIB) $(STA_TECH_LEF) $(STA_CELL_LEF) \
	$(ASIC_PDK_DIR)/constraints.sdc $(ASIC_PDK_DIR)/pdn.tcl \
	$(ASIC_PDK_DIR)/pdk.mk scripts/asic/pnr.tcl
	STA_TECH_LEF='$(STA_TECH_LEF)' \
		STA_CELL_LEF='$(STA_CELL_LEF)' \
		STA_LIB='$(STA_SIGNOFF_LIB)' \
		STA_RAW_NETLIST='$<' \
		STA_TOP='$(ASIC_TOP)' \
		STA_SDC='$(ASIC_PDK_DIR)/constraints.sdc' \
		STA_CLOCK_PERIOD_NS='$(STA_CLOCK_PERIOD_NS)' \
		STA_MAX_FANOUT='$(STA_MAX_FANOUT)' \
		PNR_PDN_TCL='$(ASIC_PDK_DIR)/pdn.tcl' \
		PNR_SITE='$(PNR_SITE)' \
		PNR_UTILIZATION='$(PNR_UTILIZATION)' \
		PNR_ASPECT_RATIO='$(PNR_ASPECT_RATIO)' \
		PNR_CORE_SPACE='$(PNR_CORE_SPACE)' \
		PNR_PLACE_DENSITY='$(PNR_PLACE_DENSITY)' \
		PNR_TAP_CELL='$(PNR_TAP_CELL)' \
		PNR_TAP_DISTANCE='$(PNR_TAP_DISTANCE)' \
		PNR_TIEHI_PIN='$(PNR_TIEHI_PIN)' \
		PNR_TIELO_PIN='$(PNR_TIELO_PIN)' \
		PNR_FILL_CELLS='$(PNR_FILL_CELLS)' \
		PNR_CTS_ROOT_BUF='$(PNR_CTS_ROOT_BUF)' \
		PNR_CTS_BUF_LIST='$(PNR_CTS_BUF_LIST)' \
		PNR_SIGNAL_LAYERS='$(PNR_SIGNAL_LAYERS)' \
		PNR_CLOCK_LAYERS='$(PNR_CLOCK_LAYERS)' \
		PNR_WIRE_RC_SIGNAL_LAYER='$(PNR_WIRE_RC_SIGNAL_LAYER)' \
		PNR_WIRE_RC_CLOCK_LAYER='$(PNR_WIRE_RC_CLOCK_LAYER)' \
		PNR_PIN_HOR_LAYER='$(PNR_PIN_HOR_LAYER)' \
		PNR_PIN_VER_LAYER='$(PNR_PIN_VER_LAYER)' \
		PNR_NETLIST='$(ASIC_OUT_DIR)/pnr.v.tmp' \
		PNR_DEF='$(ASIC_OUT_DIR)/pnr.def.tmp' \
		PNR_ODB='$(ASIC_OUT_DIR)/pnr.odb.tmp' \
		PNR_SPEF='$(ASIC_OUT_DIR)/pnr.spef.tmp' \
		PNR_DRC_RPT='$(ASIC_OUT_DIR)/pnr_drc.rpt.tmp' \
		openroad -no_init -exit scripts/asic/pnr.tcl \
		> $(ASIC_OUT_DIR)/pnr.log.tmp 2>&1 || { \
			tail -n 80 $(ASIC_OUT_DIR)/pnr.log.tmp >&2; \
			rm -f $(ASIC_OUT_DIR)/pnr.v.tmp $(ASIC_OUT_DIR)/pnr.def.tmp \
				$(ASIC_OUT_DIR)/pnr.odb.tmp $(ASIC_OUT_DIR)/pnr.spef.tmp \
				$(ASIC_OUT_DIR)/pnr.log.tmp $(ASIC_OUT_DIR)/pnr_drc.rpt.tmp; \
			exit 1; \
		}
	yosys -q -p '$(PNR_STAT_YOSYS_SCRIPT)' || { \
		rm -f $(ASIC_OUT_DIR)/pnr.v.tmp $(ASIC_OUT_DIR)/pnr.def.tmp \
			$(ASIC_OUT_DIR)/pnr.odb.tmp $(ASIC_OUT_DIR)/pnr.spef.tmp \
			$(ASIC_OUT_DIR)/pnr.log.tmp $(ASIC_OUT_DIR)/pnr_drc.rpt.tmp \
			$(ASIC_OUT_DIR)/pnr_stat.json.tmp; \
		exit 1; \
	}
	mv $(ASIC_OUT_DIR)/pnr.v.tmp $(ASIC_OUT_DIR)/pnr.v
	mv $(ASIC_OUT_DIR)/pnr.def.tmp $(ASIC_OUT_DIR)/pnr.def
	mv $(ASIC_OUT_DIR)/pnr.odb.tmp $(ASIC_OUT_DIR)/pnr.odb
	mv $(ASIC_OUT_DIR)/pnr.spef.tmp $(ASIC_OUT_DIR)/pnr.spef
	mv $(ASIC_OUT_DIR)/pnr.log.tmp $(ASIC_OUT_DIR)/pnr.log
	mv $(ASIC_OUT_DIR)/pnr_drc.rpt.tmp $(ASIC_OUT_DIR)/pnr_drc.rpt
	mv $(ASIC_OUT_DIR)/pnr_stat.json.tmp $(ASIC_OUT_DIR)/pnr_stat.json

$(ASIC_OUT_DIR)/pnr_sta_%.rpt: $(ASIC_OUT_DIR)/pnr.odb $(ASIC_OUT_DIR)/pnr.spef \
	$(STA_LIBS) $(ASIC_PDK_DIR)/constraints.sdc $(ASIC_PDK_DIR)/pdk.mk \
	scripts/asic/sta.tcl
	if ! STA_NETLIST='' \
		STA_ODB='$(ASIC_OUT_DIR)/pnr.odb' \
		STA_SPEF='$(ASIC_OUT_DIR)/pnr.spef' \
		STA_PROPAGATED_CLOCK='1' \
		STA_TOP='$(ASIC_TOP)' \
		STA_CORNER='$*' \
		STA_LIB='$(call STA_LIB,$*)' \
		STA_SDC='$(ASIC_PDK_DIR)/constraints.sdc' \
		STA_CLOCK_PERIOD_NS='$(STA_CLOCK_PERIOD_NS)' \
		STA_MAX_FANOUT='$(STA_MAX_FANOUT)' \
		openroad -no_init -exit scripts/asic/sta.tcl > $@.tmp 2>&1; then \
		cat $@.tmp >&2; \
		rm -f $@.tmp; \
		exit 1; \
	fi
	mv $@.tmp $@
