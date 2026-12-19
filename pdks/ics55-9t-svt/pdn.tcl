# Power distribution network for ICS55 9T SVT (MET1 rails + MET5/T4M2 grid).

add_global_connection -net VDD -inst_pattern .* -pin_pattern {^VDD$|^VNW$} -power
add_global_connection -net VSS -inst_pattern .* -pin_pattern {^VSS$|^VPW$} -ground
global_connect

set_voltage_domain -name CORE -power VDD -ground VSS

define_pdn_grid -name stdcell_grid -voltage_domains CORE
add_pdn_stripe -grid stdcell_grid -layer MET1 -width 0.30 -followpins
add_pdn_ring -grid stdcell_grid \
  -layers {MET5 T4M2} \
  -widths {1.2 1.6} \
  -spacings {0.8 0.8} \
  -core_offsets {2.0 2.0}
add_pdn_stripe -grid stdcell_grid -layer MET5 -width 0.8 -pitch 36.0 -offset 10.0
add_pdn_stripe -grid stdcell_grid -layer T4M2 -width 1.6 -pitch 40.0 -offset 10.0
add_pdn_connect -grid stdcell_grid -layers {MET1 T4M2}
add_pdn_connect -grid stdcell_grid -layers {MET5 T4M2}
