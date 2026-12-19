# ICS55 9T SVT 工艺目标参考手册

## 适用范围

本文描述基于开源 ICsprout 55nm PDK（`55LLULP 1P6M`，v2 9-Track 标准电压阈值单元库）的前仿综合、静态时序分析与块级布局布线目标配置。

## 工艺库标识

| 项目 | 取值 | 说明 |
|---|---|---|
| PDK 仓库 | `openecos-projects/icsprout55-pdk` | 锁定标签 `v2-2026.10.28-r1` |
| 标准单元库 | `ICsprout55_SC9T_BASIC_SVT` | 9-Track（高度 `1.8 μm`），NLDM 时序模型 |
| 基准门面积 | `1.44 μm²` | `NAND2X1_9TSVT`（`0.8 × 1.8 μm`） |
| 驱动与负载 | `BUFX4_9TSVT` / `20 fF` | ABC 缓冲与尺寸优化约束 |
| 顶层模块 | `Core` | 纯核 RTL（含标准单元寄存器堆） |

## 时序角与约束

默认时钟目标为 200 MHz（周期 5.00 ns），I/O 外部延迟预算为周期的 20%，输出负载为 `0.02 pF`。

| 时序角 | 工艺 / 电压 / 温度 | 用途 |
|---|---|---|
| `ss_v1p08_125c` | SS / 1.08 V / 125 °C | 综合基准角与建立时间签核角 |
| `tt_v1p2_25c` | TT / 1.20 V / 25 °C | 典型工作条件参考 |
| `ff_v1p32_-40c` | FF / 1.32 V / -40 °C | 保持时间签核角 |

## 缓存与依赖

- 工具链需在 `PATH` 中提供 `yosys`、`openroad` 与 OpenSTA（`sta`）。
- 首次执行综合时由 `fetch.sh` 自动拉取并校验 SHA256 至 `PDK_ROOT`（macOS 默认 `~/Library/Caches/FunBox/pdk`，Linux 默认 `${XDG_CACHE_HOME:-~/.cache}/funbox/pdk`）。
- `make clean` 保留 `PDK_ROOT` 缓存；`make expunge` 同时清理外部缓存。
- `make asic-sta PDK=ics55-9t-svt`：前仿估算（零连线寄生、理想时钟；综合后经 OpenROAD `repair_design -pre_placement` 完成逻辑级高扇出/转换时间修复）。
- `make asic-pnr PDK=ics55-9t-svt`：OpenROAD 块级布局布线（Floorplan、PDN、Placement、CTS、Global/Detailed Route），导出布线后网表、DEF 与基于 Tech LEF RC 的 `.spef`，并执行传播时钟 3-corner OpenSTA。

## 参考资料

- [ICsprout 55nm PDK](https://github.com/openecos-projects/icsprout55-pdk)
