# 浮点运算单元设计说明

## 适用范围

本文说明 FunBox 处理器当前实现的浮点运算单元（`Fpu`）的规格、接口、流水线结构、算术语义与核心集成方式。

本文仅描述当前 RTL 代码的实际行为，不包含未来扩展计划。

## 术语

| 术语 | 含义 |
|---|---|
| 流水线级 | 由寄存器边界分隔的单个时钟周期阶段 |
| 内部格式 | 解包后用于统一运算的 `FpInternal` 数据结构 |
| 偏置指数 | 直接来自浮点编码、未减去格式偏置值（`bias`）的无符号指数 |
| 定锚窗口 | 乘积比特位置固定的 76 位对齐窗口 |
| 前导零预测器（LZA） | 与有效加减法并行执行、估计结果前导零数量且最多偏差 1 位的电路 |
| 进位保存加法器（CSA） | 将三个输入压缩为和向量与进位向量、不传播进位的加法器 |
| 独热码 | 仅有单个比特为 1、其余比特为 0 的格式编码（`fmtOH`） |
| 标准 NaN | 每种具备 NaN 的浮点格式唯一规定的静默 NaN 编码 |

## 支持范围与格式规格

### 支持操作

`Fpu` 当前支持两类浮点操作（`FpOp`）：

- **浮点加法（`FpOp.Add`）**：对应寄存器加法（`ADD`）与立即数加法（`ADDI`），由 4 级流水线乘加核心执行 `A * (+1.0) + C`。
- **浮点比较（`FpOp.Cmp`）**：对应寄存器比较（`CMP`）与立即数比较（`CMPI`），复用双路 `FpUnpack` 输出并经组合模块 `FpCmp` 单周期完成比较，旁路 `FpFma` 流水线。

### 支持格式

浮点单元通过静态格式表（`FpFormatTable`）支持以下 12 种浮点格式：

| 格式 | 类型编码 | `fmtOH` 位 | 有效位宽 | 指数位 | 尾数位 | 偏置值 | 低位偏移 | NaN 规则 | 无穷大 | 负零 | 标准 NaN | 最大有限值 | 无穷大幅值 |
|---|---:|---:|---:|---:|---:|---:|---:|---|---|---|---|---|---|
| `F32` | 8 | bit 0 | 32 | 8 | 23 | 127 | 0 | IEEE | 有 | 有 | `0x7fc00000` | `0x7f7fffff` | `0x7f800000` |
| `Tf32` | 9 | bit 1 | 19 | 8 | 10 | 127 | 13 | IEEE | 有 | 有 | `0x7fc00000` | `0x7f7fe000` | `0x7f800000` |
| `F16` | 10 | bit 2 | 16 | 5 | 10 | 15 | 0 | IEEE | 有 | 有 | `0x7e00` | `0x7bff` | `0x7c00` |
| `Bf16` | 11 | bit 3 | 16 | 8 | 7 | 127 | 0 | IEEE | 有 | 有 | `0x7fc0` | `0x7f7f` | `0x7f80` |
| `F8e8m0fnu` | 12 | bit 4 | 8 | 8 | 0 | 127 | 0 | 全 1（`0xff`） | 无 | 无（无零） | `0xff` | `0xfe` | — |
| `F8e5m2` | 13 | bit 5 | 8 | 5 | 2 | 15 | 0 | IEEE | 有 | 有 | `0x7e` | `0x7b` | `0x7c` |
| `F8e5m2fnuz` | 14 | bit 6 | 8 | 5 | 2 | 16 | 0 | 负零位型（`0x80`） | 无 | 无（仅 `0x00`） | `0x80` | `0x7f` | — |
| `F8e4m3fn` | 15 | bit 7 | 8 | 4 | 3 | 7 | 0 | 全 1（`0x7f`/`0xff`） | 无 | 有 | `0x7f` | `0x7e` | — |
| `F8e4m3fnuz` | 16 | bit 8 | 8 | 4 | 3 | 8 | 0 | 负零位型（`0x80`） | 无 | 无（仅 `0x00`） | `0x80` | `0x7f` | — |
| `F6e3m2fn` | 17 | bit 9 | 6 | 3 | 2 | 3 | 0 | 无 | 无 | 有 | — | `0x1f` | — |
| `F6e2m3fn` | 18 | bit 10 | 6 | 2 | 3 | 1 | 0 | 无 | 无 | 有 | — | `0x1f` | — |
| `F4e2m1fn` | 19 | bit 11 | 4 | 2 | 1 | 1 | 0 | 无 | 无 | 有 | — | `0x7` | — |

说明：

- `F8e8m0fnu` 无符号位、无零、无次正规数。最小编码 `0x00` 表示 $2^{-127}$，最大有限编码 `0xfe` 表示 $2^{127}$。
- `F8e4m3fn` 在最高指数（`exp = 15`）处仅将全 1 尾数（`0x7f`/`0xff`）定义为 NaN，其余尾数（`frac = 0..6`）均为有限值。
- `F6e3m2fn`、`F6e2m3fn` 与 `F4e2m1fn` 的全部编码均为有限值。

### 支持舍入模式

| 模式 | 编码 | 行为 |
|---|---:|---|
| `Rne` | 1 | 向最近偶数舍入 |
| `Rtz` | 2 | 向零舍入 |
| `Rdn` | 3 | 向负无穷舍入 |
| `Rup` | 4 | 向正无穷舍入 |
| `Rmm` | 5 | 向最近值舍入，中点远离零 |

译码器将未在格式表中列出的浮点类型标记为无效指令（`FuncType.None`，`wbEn = false`，`predWbEn = false`）。舍入模式编码（`1..5`）仅对浮点 `ADD`/`ADDI`（`!isCmp`）校验；浮点 `CMP`/`CMPI` 不校验舍入字段，并开放全部 16 种 4 位 `[U, L, G, E]` 条件码（`0..15`）。

## 顶层接口与时序

`Fpu` 提供 `Decoupled` 请求接口与 `Valid` 响应接口：

| 端口 | 方向 | 位宽 | 说明 |
|---|---|---|---|
| `req.valid` | 输入 | 1 | 请求有效信号（仅 `FpOp.Add` 在 `Core` 侧置高） |
| `req.ready` | 输出 | 1 | 恒为高电平，单元支持每周期接收 1 笔请求 |
| `req.bits.fpOp` | 输入 | `FpOp` | 浮点操作枚举（`FpOp.Add` 或 `FpOp.Cmp`） |
| `req.bits.fmtOH` | 输入 | 12 | 译码级预生成的独热码 |
| `req.bits.rounding` | 输入 | 3 | 舍入模式编码（`1..5`，仅 `FpOp.Add` 使用） |
| `req.bits.sat` | 输入 | 1 | 有限值溢出饱和使能（仅 `FpOp.Add` 使用） |
| `req.bits.cond` | 输入 | 4 | 4 位 `[U, L, G, E]` 比较条件码（仅 `FpOp.Cmp` 使用） |
| `req.bits.rs1Data` | 输入 | 64 | 第一源操作数 |
| `req.bits.rs2Data` | 输入 | 64 | 第二源操作数（立即数指令已在核心侧完成零扩展） |
| `resp.valid` | 输出 | 1 | 响应有效信号，在 `FpOp.Add` 请求握手后第 3 个时钟周期拉高 |
| `resp.bits` | 输出 | 64 | 高位零扩展的 64 位浮点加法结果 |
| `cmpResult` | 输出 | 1 | 组合比较结果，直接由 `unpackA`、`unpackC` 与 `req.bits.cond` 驱动 |

`Fpu` 包含面向 `FpOp.Add` 的 4 级流水线（3 级内部寄存器 `s1Reg`、`s2Reg`、`s3Reg`，满吞吐量为每周期 1 笔请求）与面向 `FpOp.Cmp` 的纯组合比较旁路。`fma.io.valid` 仅在 `io.req.fire && (io.req.bits.fpOp === FpOp.Add)` 时拉高，因此浮点比较不触发 `FpFma` 流水线。

## 流水线结构

```mermaid
flowchart LR
  IN["req (rs1Data, rs2Data, fmtOH)"] --> UP["FpUnpack x2"]
  UP --> CMP["组合旁路: FpCmp"]
  CMP --> CMPOUT["cmpResult (1-bit)"]
  UP --> S1["第一流水线级: FpFmaAlign (+1.0, 细移位 + cSticky)"]
  S1 --> R1["s1Reg"]
  R1 --> S2["第二流水线级: FpFmaAddLza (粗移位 + 加减 || LZA)"]
  S2 --> R2["s2Reg"]
  R2 --> S3["第三流水线级: FpFmaNorm (左移 + 舍入标志)"]
  S3 --> R3["s3Reg"]
  R3 --> S4["第四流水线级: FpRoundPack (舍入 + 打包)"]
  S4 --> OUT["resp (64-bit)"]
```

### 内部数据表示（`FpInternal`）

解包器将输入操作数转换为统一的 `FpInternal` 结构，传入 `FpFma` 核心：

| 字段 | 位宽 | 说明 |
|---|---|---|
| `sign` | 1 | 符号位；无符号格式恒为 `0` |
| `rawExp` | 8 | 原始偏置指数（不加次正规偏移） |
| `expZero` | 1 | 次正规/零指数标志；无次正规格式恒为 `0` |
| `sig` | 24 | 左对齐尾数；`sig(23) = !expZero`，`sig(22:0)` 为尾数字段高位对齐结果 |
| `isZero` | 1 | 真零标志 |
| `isInf` | 1 | 无穷大标志 |
| `isNaN` | 1 | NaN 标志 |

次正规数保持 `rawExp = 0`、`expZero = true` 与 `sig(23) = 0`。解包器不执行前导零计数与左移规格化。无次正规格式（`F8e8m0fnu`）保持 `expZero = false` 与 `sig = 1 << 23`。

### 第一流水线级：`FpUnpack` 与 `FpFmaAlign`

1. **双路解包（`FpUnpack`）**：模块按静态格式属性分组选择符号、偏置指数、23 位左对齐尾数以及 `isZero`、`isInf`、`isNaN` 标志。模块忽略有效位之外的比特（含 `Tf32` 低 13 位）。
2. **常量乘数**：`Fpu` 按 `fmtOH` 查表生成偏置值 `bias8`，构造常量 `+1.0`（`rawExp = bias8`、`expZero = false`、`sig = 1 << 23`）作为 `FpFma` 的乘数 `b`。
3. **特殊值仲裁**：`FpFmaAlign` 计算乘积符号与零标志，仲裁 `resIsNaN`、`resIsInf`、`infSign`、`bothZero` 与 `zeroSign`。
4. **乘法与偏置指数压缩**：模块计算 24×24 乘积 `prod48`，并使用 3:2 与 4:2 CSA 并行压缩乘积顶指数 `pTopRaw` 与指数差 `rawDiff`。模块将 `a.expZero`、`b.expZero` 与 `!c.expZero` 注入 CSA 低位进位槽及最终加法器的最低进位输入。
5. **细移位与并行粘滞位**：模块在 55 位宽度内按 `rawDiff(4:0)` 执行 0..31 位右移，得到 `cFine55`。模块并行计算 24 位 `c.sig` 的前缀或向量并按 `rawDiff - 53` 选出 `cSticky`。模块将 `pExt`、`cFine55`、`c.sig`、2 位粗移位量 `rawDiff(6:5)`、`cSticky`、顶指数 `topExp` 及控制标志写入 `s1Reg`。

### 第二流水线级：`FpFmaAddLza`

1. **粗移位与对齐选通**：模块将 `cFine55` 低位补 21 个零恢复为 76 位，按 `cCoarseShift(1:0)` 执行 32 位与 64 位右移，再按 `cAbovePNoZero` 与 `shiftGe76` 选出 `cAligned`，并与 `cSticky` 拼成 77 位 `cExt`。
2. **77 位有效加减法**：模块将 `pExt + cExt` 与 `pExt - cExt` 合并为单条 78 位加减法进位链，并并行计算 77 位 `cExt - pExt`。模块根据 `effSub` 与借位标志 `cGreater` 选出 77 位无符号幅值 `mag77` 与结果符号 `resSign`。
3. **并行抵消判零**：模块复用逐位相等向量 `eVec = ~(pExt ^ cExt)` 并行判定有效减法精确归零（`cancelledZero`）。
4. **单树前导零预测**：模块在 `(pExt, cExt)` 上计算双向 3 位窗口有效减法掩码 `fSub`，并将 `pExt | cExt` 预左移 1 位同时保留最高位以构成有效加法掩码。模块按 `effSub` 选择掩码后送入单棵 128 位对数前导零计数树，输出 `rawLzaShift`。
5. **钳位左移量**：模块按格式的最小合法偏置指数 `minRawExp`（`F8e8m0fnu` 为 `0`，其余格式为 `1`），将 `rawLzaShift` 钳位在 `topExp - minRawExp` 以内，生成 `clampedShift` 与允许 1 位修正标志 `canCorr`，写入 `s2Reg`。

### 第三流水线级：`FpFmaNorm`

1. **桶形左移规格化**：模块使用 7 级 77 位桶形左移器按 `lzaShift` 左移 `mag77`，得到 `preNorm77`。
2. **并行候选指数计算**：模块与左移器并行计算两个偏置指数候选值：`expNoCorr = topExp - lzaShift` 与 `expWithCorr = topExp - lzaShift - 1`。
3. **1 位误差修正与粘滞位提取**：当 `!preNorm77(76) && canCorr` 为真时，模块置位 `needCorr`。模块用 `needCorr` 选出 `resExp`，仅对高 26 位执行 1 位移位选择，并归约 `preNorm77(49:0)` 与 `!needCorr` 时的 `preNorm77(50)` 生成 27 位临时有效尾数 `extSig`。
4. **舍入标志提取**：模块按目标格式的 `fracBits` 从 `extSig` 提取 5 个单比特舍入标志（`lsb`、`guard`、`sticky`、`fracAllOnes`、`fracMaxMinusOne`），连同高 24 位有效尾数 `sig24`、指数与结果状态写入 `s3Reg`。

### 组合比较旁路：`FpCmp`

`FpCmp` 直接消费 `unpackA` 与 `unpackC` 的 `FpInternal` 输出及 4 位条件掩码 `cond`（`[bit3=U, bit2=L, bit1=G, bit0=E]`）：

1. **NaN 与零判定**：`isU = a.isNaN || b.isNaN`；`bothZero = a.isZero && b.isZero`（保证 `+0.0 == -0.0`，而 `F8e8m0fnu` 的 `isZero` 恒为 `false`，`F8e4m3fnuz`/`F8e5m2fnuz` 的 `0x80` 映射至 `isNaN`）。
2. **33 位无符号幅值保序比较**：构造 `magA = Cat(a.isInf, a.rawExp, a.sig)` 与 `magB = Cat(b.isInf, b.rawExp, b.sig)`，在全部 12 种格式（含次正规数、无符号 `F8e8m0fnu` 与无穷大）上严格保序，计算 `magEq = (magA === magB)` 与 `magLt = (magA < magB)`。
3. **关系生成与掩码输出**：当 `!isU` 时，生成 `isE = !isU && (bothZero || ((a.sign === b.sign) && magEq))`、`isL = !isU && !bothZero && Mux(a.sign =/= b.sign, a.sign, !magEq && (a.sign ^ magLt))` 与 `isG = !isU && !isE && !isL`，最终输出 `(cond & Cat(isU, isL, isG, isE)).orR`。

### 第四流水线级：`FpRoundPack`

1. **次正规识别与舍入加法**：第三流水线级已将结果指数钳位至 `minRawExp`。本级不包含次正规右移器，直接通过 `!sig24(23)` 识别次正规数。模块根据第三级传入的舍入标志与 `rounding` 计算 `roundUp`，计算 `sig24 + step25`，并并行判定正规数进位（`normCarry`）与次正规数升级（`subUpgraded`）。
2. **溢出判定**：模块比较 `exp` 与 `maxRawExp` 判定指数溢出。对 `F8e4m3fn`，模块在 `exp == maxRawExp` 时额外检测尾数全 1 或 `frac == 6` 且 `roundUp` 导致的边界溢出。
3. **并行特例/溢出合成与 32 位打包**：模块并行生成输入特例结果（`specialWord`）、溢出回退结果（`overflowWord`）与有限值编码（`finiteWord`）。对无负零格式（`F8e4m3fnuz`、`F8e5m2fnuz`），模块在零结果与次正规下溢归零时输出 `0x00`。模块在 32 位宽度内选出最终结果，并在输出端口执行一次 64 位零扩展。

## 算术与特殊值语义

- **NaN**：任意输入为 NaN，或发生 `0 × Inf`、`(+Inf) + (-Inf)` 无效运算时，具备 NaN 的格式输出该格式的标准 NaN。无 NaN 格式不产生 NaN。
- **无穷大**：仅具备无穷大的 IEEE 格式支持无穷大输入与输出。非无效运算的真无穷大结果保持原符号输出，不受 `sat` 标志影响。
- **零与零符号**：
  - 具备负零的格式：两零相加同号保留原符号，异号仅在 `Rdn` 模式下输出 `-0`；有效减法精确抵消归零时仅在 `Rdn` 模式下输出 `-0`。
  - 无负零格式（`F8e4m3fnuz`、`F8e5m2fnuz`）：所有零结果统一输出 `0x00`，不产生 `0x80`。
  - 无零格式（`F8e8m0fnu`）：两正数相加结果恒不小于 $2^{-127}$，不产生零。
- **次正规数**：具备次正规数的格式完整保留次正规输入与输出，不执行归零截断。
- **0 位尾数中点舍入**：`F8e8m0fnu` 仅有 1 位隐含有效位（恒为奇数 `1`），在 `Rne` 与 `Rmm` 模式下精确中点（$2^k + 2^{k-1}$）向上舍入至 $2^{k+1}$。
- **有限值溢出**：
  - 具备无穷大的格式：`sat = true` 或舍入方向朝零截断（`Rtz`、正溢出的 `Rdn`、负溢出的 `Rup`）时输出带符号最大有限值（`maxFinite`）；其余情况输出带符号无穷大（`infMag`）。
  - 无无穷大、具备 NaN 的格式（`F8e4m3fn`、`F8e4m3fnuz`、`F8e5m2fnuz`、`F8e8m0fnu`）：`sat = true` 或舍入方向朝零截断时输出最大有限值（有符号格式带符号）；其余情况输出标准 NaN。
  - 无无穷大、无 NaN 的格式（`F6e3m2fn`、`F6e2m3fn`、`F4e2m1fn`）：无论 `sat` 与舍入方向如何，一律输出带符号最大有限值。
- **位宽规则**：输入忽略格式有效位以外的高位以及 `Tf32` 低 13 位；结果在 64 位输出中高位零扩展，`Tf32` 低 13 位恒为 0。

## 核心集成与执行时序

浮点单元集成在非流水线状态机核心（`Core`）中：

```mermaid
flowchart LR
  F["sFetch (1)"] --> D["sDecodeRead (1): 译码 fpOp/fpFmtOH"]
  D --> R["sRegRead (1): 读寄存器 / 零扩展 imm"]
  R --> E["sExecute (1): Add 发请求 / Cmp 锁存 cmpResult"]
  E -- "Add" --> W["sFpWait (3): 等待 resp.valid"]
  W --> T["sRetire (1): 写回与更新 PC"]
  E -- "Cmp" --> T
```

- **`sDecodeRead` 状态**：`Decoder` 将 5 位 `opType` 预译码为 12 位 `fpFmtOH` 并生成 `fpOp`（`Add`/`Cmp`）、`isCmp`、`cond` 与 `predWbEn`（`pd == pt` 时屏蔽）。仅针对非比较指令（`!isCmp`）校验舍入模式编码，结果锁存至 `decReg`。
- **`sRegRead` 状态**：`Core` 读取 `rs1` 与 `rs2`。当指令为浮点立即数指令（`decReg.func == Fpu && decReg.useImm`，含 `ADDI` 与 `CMPI`）时，`Core` 将 32 位立即数零扩展为 64 位并写入 `rs2DataReg`。
- **`sExecute` 与 `sFpWait` 状态**：
  - **`FpOp.Add`（`!decReg.isCmp`）**：`Core` 在 `sExecute` 周期向 `Fpu` 发起请求并转入 `sFpWait`。3 个周期后 `resp.valid` 拉高，`Core` 锁存通用寄存器写回数据并转入 `sRetire`。
  - **`FpOp.Cmp`（`decReg.isCmp`）**：`fpu.io.req.valid` 保持低电平，不进入 `sFpWait`；`Core` 在 `sExecute` 单周期直接锁存 `predWbValidReg` 与 `predWbDataReg`（来自 `fpu.io.cmpResult`）并转入 `sRetire`。
- **指令延迟**：在单周期指令存储响应条件下，浮点 `ADD`/`ADDI` 总执行时间为 8 个时钟周期，浮点 `CMP`/`CMPI` 为 5 个时钟周期。

## 模块清单

| 文件 | 模块 / 对象 | 职责 |
|---|---|---|
| `funbox/src/core/fpu/FpFormat.scala` | `FpOp`、`FpInternal`、`NanEncoding`、`FpFormatSpec`、`FpFormatTable` | 定义操作枚举（`Add`、`Cmp`）、内部数据格式、静态格式规格表与表驱动查询工具 |
| `funbox/src/core/fpu/FpUnpack.scala` | `FpUnpack` | 将 64 位输入解包为 `FpInternal` |
| `funbox/src/core/fpu/FpCmp.scala` | `FpCmpIO`、`FpCmp` | 基于 `FpInternal` 与 4 位条件码执行组合浮点比较 |
| `funbox/src/core/fpu/FpFma.scala` | `FpFmaAlign`、`FpFmaAddLza`、`FpFmaNorm`、`FpFma` | 实现 3 级流水线统一乘加核心（第一至第三流水线级） |
| `funbox/src/core/fpu/FpRoundPack.scala` | `FpRoundPack` | 实现舍入、溢出/饱和处理与 64 位零扩展打包（第四流水线级） |
| `funbox/src/core/fpu/Fpu.scala` | `FpuReq`、`FpuIO`、`Fpu` | 封装 4 级流水乘加核心与组合 `FpCmp` 旁路顶层接口 |
| `funbox/src/core/Decoder.scala` | `Decoder` | 译码浮点 `ADD`/`ADDI` 与 `CMP`/`CMPI`，预生成 `fpFmtOH` 并校验格式与合法舍入 |
| `funbox/src/core/Core.scala` | `Core` | 管理立即数零扩展、`Add` 请求/`sFpWait` 等待与 `Cmp` 单周期谓词写回 |
