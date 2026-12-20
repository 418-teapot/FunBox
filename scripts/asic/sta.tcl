# Single-corner static timing analysis for OpenSTA (pre-layout or post-route).

puts "=== CORNER: $::env(STA_CORNER) ==="
read_liberty $::env(STA_LIB)
if {[info exists ::env(STA_ODB)] && $::env(STA_ODB) ne ""} {
  read_db $::env(STA_ODB)
} else {
  read_verilog $::env(STA_NETLIST)
  link_design $::env(STA_TOP)
}
read_sdc $::env(STA_SDC)
if {[info exists ::env(STA_MAX_FANOUT)] && $::env(STA_MAX_FANOUT) ne ""} {
  set_max_fanout $::env(STA_MAX_FANOUT) [current_design]
}
if {[info exists ::env(STA_SPEF)] && $::env(STA_SPEF) ne ""} {
  read_spef $::env(STA_SPEF)
}
if {[info exists ::env(STA_PROPAGATED_CLOCK)] && [string is true -strict $::env(STA_PROPAGATED_CLOCK)]} {
  set_propagated_clock [all_clocks]
}

puts "=== CLOCK_MIN_PERIOD_REG2REG ==="
report_clock_min_period

puts "=== CLOCK_MIN_PERIOD_ALL ==="
report_clock_min_period -include_port_paths

puts "=== SETUP_SUMMARY ==="
report_wns -max -digits 4
report_tns -max -digits 4
report_worst_slack -max -digits 4

puts "=== HOLD_SUMMARY ==="
report_wns -min -digits 4
report_tns -min -digits 4
report_worst_slack -min -digits 4

puts "=== CRITICAL_PATH_MAX ==="
report_checks -path_delay max -fields {slew cap input_pins fanout} \
  -digits 4 -group_path_count 1

puts "=== REG2REG_PATH_MAX ==="
report_checks -path_delay max -from [all_registers -clock_pins] \
  -to [all_registers -data_pins] -fields {slew cap input_pins fanout} \
  -digits 4 -group_path_count 1

puts "=== DRV_VIOLATIONS ==="
report_check_types -max_slew -max_capacitance -max_fanout -violators -digits 4

if {[info exists ::env(STA_PROPAGATED_CLOCK)] && [string is true -strict $::env(STA_PROPAGATED_CLOCK)]} {
  puts "=== CLOCK_SKEW ==="
  report_clock_skew -setup -digits 4
  report_clock_skew -hold -digits 4
}

puts "=== POWER_SUMMARY ==="
report_power -digits 4
