# Single-clock pre-layout constraints for ICS55 9T SVT.

set clock_period [expr {double($::env(STA_CLOCK_PERIOD_NS))}]
set io_delay [expr {$clock_period * 0.2}]

create_clock -name clock -period $clock_period [get_ports clock]

set inputs [all_inputs -no_clocks]
if {[llength $inputs] > 0} {
  set_input_delay $io_delay -clock clock $inputs
  set_input_transition 0.1 $inputs
}

set outputs [all_outputs]
if {[llength $outputs] > 0} {
  set_output_delay $io_delay -clock clock $outputs
  set_load 0.02 $outputs
}
