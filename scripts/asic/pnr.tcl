# Block-level OpenROAD PnR flow (Floorplan -> PDN -> Place -> CTS -> Route).

read_lef $::env(STA_TECH_LEF)
read_lef $::env(STA_CELL_LEF)
read_liberty $::env(STA_LIB)
read_verilog $::env(STA_RAW_NETLIST)
link_design $::env(STA_TOP)
read_sdc $::env(STA_SDC)
set_max_fanout $::env(STA_MAX_FANOUT) [current_design]

# Floorplan, tracks, well taps, and power grid.
initialize_floorplan \
  -utilization $::env(PNR_UTILIZATION) \
  -aspect_ratio $::env(PNR_ASPECT_RATIO) \
  -core_space $::env(PNR_CORE_SPACE) \
  -site $::env(PNR_SITE)
make_tracks

tapcell \
  -tapcell_master $::env(PNR_TAP_CELL) \
  -distance $::env(PNR_TAP_DISTANCE)

source $::env(PNR_PDN_TCL)
pdngen

# Routing layers, wire RC from Tech LEF, and IO pin placement.
set_routing_layers \
  -signal $::env(PNR_SIGNAL_LAYERS) \
  -clock $::env(PNR_CLOCK_LAYERS)
set_wire_rc -signal -layer $::env(PNR_WIRE_RC_SIGNAL_LAYER)
set_wire_rc -clock -layer $::env(PNR_WIRE_RC_CLOCK_LAYER)

place_pins \
  -hor_layers $::env(PNR_PIN_HOR_LAYER) \
  -ver_layers $::env(PNR_PIN_VER_LAYER)

# Tie cells, global placement, placement-aware repair, and legalization.
insert_tiecells $::env(PNR_TIEHI_PIN) -prefix TIEHI_
insert_tiecells $::env(PNR_TIELO_PIN) -prefix TIELO_

set_placement_padding -global -left 1 -right 1
global_placement \
  -routability_driven \
  -timing_driven \
  -density $::env(PNR_PLACE_DENSITY)
estimate_parasitics -placement
repair_design -cap_margin 15 -slew_margin 10
repair_tie_fanout -separation 0 $::env(PNR_TIEHI_PIN)
repair_tie_fanout -separation 0 $::env(PNR_TIELO_PIN)
detailed_placement
optimize_mirroring
check_placement -verbose

# Clock tree synthesis and post-CTS setup/hold repair.
clock_tree_synthesis \
  -root_buf $::env(PNR_CTS_ROOT_BUF) \
  -buf_list $::env(PNR_CTS_BUF_LIST) \
  -sink_clustering_enable \
  -repair_clock_nets
set_propagated_clock [all_clocks]
detailed_placement
estimate_parasitics -placement
repair_timing -setup_margin 0.15
detailed_placement
check_placement -verbose

# Global routing, post-GRT incremental repair, filler insertion, and detailed routing.
global_route -congestion_iterations 50 -verbose
estimate_parasitics -global_routing
global_route -start_incremental
repair_design -cap_margin 15 -slew_margin 10
repair_timing -setup_margin 0.05
detailed_placement
global_route -end_incremental
check_placement -verbose

puts "=== PNR_AREA ==="
report_design_area

set_placement_padding -global -left 0 -right 0
filler_placement $::env(PNR_FILL_CELLS)
check_placement -verbose

detailed_route \
  -output_drc $::env(PNR_DRC_RPT) \
  -verbose 1

estimate_parasitics -global_routing -spef_file $::env(PNR_SPEF)

puts "=== PNR_SUMMARY ==="
report_clock_skew
report_check_types -max_fanout -max_slew -max_capacitance -violators -digits 4

write_def $::env(PNR_DEF)
write_db $::env(PNR_ODB)
write_verilog \
  -remove_cells "$::env(PNR_FILL_CELLS) $::env(PNR_TAP_CELL)" \
  $::env(PNR_NETLIST)
