ASIC_FLOW := sta
ASIC_CLOCK_HZ := 150000000
ASIC_TOP := Core

STA_LIBRARY := ICS55 9T SVT
STA_NAND2_AREA := 1.44
STA_DRIVING_CELL := BUFX4_9TSVT
STA_LOAD_FF := 20.0

STA_CORNERS := ss_v1p08_125c tt_v1p2_25c ff_v1p32_-40c
STA_SIGNOFF := ss_v1p08_125c

STA_LIB_DIR := $(PDK_ROOT)/icsprout55-pdk/IP/STD_cell/ICsprout55_SC9T_BASIC_SVT/liberty
STA_LIB = $(STA_LIB_DIR)/ICsprout55_9TSVT_$(1)_basic_nldm.lib
STA_TECH_LEF := $(PDK_ROOT)/icsprout55-pdk/prtech/techLEF/N551P6M_ecos.lef
STA_CELL_LEF := $(PDK_ROOT)/icsprout55-pdk/IP/STD_cell/ICsprout55_SC9T_BASIC_SVT/lef/ICsprout55_9TSVT_basic.lef
STA_MAX_FANOUT := 16
