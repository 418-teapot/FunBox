# Pre-layout fanout, slew, and capacitance repair via OpenROAD.

read_lef $::env(STA_TECH_LEF)
read_lef $::env(STA_CELL_LEF)
read_liberty $::env(STA_LIB)
read_verilog $::env(STA_RAW_NETLIST)
link_design $::env(STA_TOP)
read_sdc $::env(STA_SDC)
set_max_fanout $::env(STA_MAX_FANOUT) [current_design]

repair_design -pre_placement
report_check_types -max_fanout -max_slew -max_capacitance -violators

write_verilog $::env(STA_REPAIRED_NETLIST)
