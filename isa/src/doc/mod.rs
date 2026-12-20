//! Markdown ISA reference manual renderer.

#[cfg(test)]
mod test;

use std::fmt::Write as _;

use crate::{
    AccessWidth, AddressSpace, CachePolicy, Category, Condition, ElementKind,
    Extension, FieldKind, FieldSpec, FormatSpec, GPR_COUNT, GPR_ZERO,
    INSTRUCTIONS, InstructionSpec, Opcode, Operation, PC_BITS, PC_RESET,
    PREDICATE_COUNT, PREDICATE_TRUE, RoundingMode, Type, bytecode,
};

const INSTR_WIDTH: u32 = u64::BITS;
const XLEN: u32 = u64::BITS;

/// Renders the `FunBox` ISA reference manual in Markdown.
#[must_use]
pub fn render() -> String {
    let mut out = String::new();

    let _ = writeln!(out, "# FunBox 指令集参考手册");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "FunBox 采用 {INSTR_WIDTH} 位定长指令和小端序编码。架构使用显式谓词寄存器控制条件执行，不设隐式状态标志。"
    );
    let _ = writeln!(out);

    write_overview(&mut out);
    write_encoding_tables(&mut out);
    write_instructions(&mut out);

    out
}

fn field_width_or(kind: FieldKind, fallback: usize) -> usize {
    for spec in INSTRUCTIONS {
        for field in spec.format.fields {
            if field.kind == kind {
                return field.width() as usize;
            }
        }
    }
    fallback
}

fn write_overview(out: &mut String) {
    let last_gpr = GPR_COUNT.saturating_sub(1);
    let last_pred = PREDICATE_TRUE.saturating_sub(1);

    let _ = writeln!(out, "## 1. 架构概览");
    let _ = writeln!(out);
    let _ = writeln!(out, "| 项目 | 规格 |");
    let _ = writeln!(out, "| --- | --- |");
    let _ = writeln!(
        out,
        "| 指令字宽 | {INSTR_WIDTH} 位（{} 字节），小端序 |",
        bytecode::WIDTH
    );
    let _ = writeln!(
        out,
        "| 程序计数器 | {PC_BITS} 位字节地址，复位值 `{PC_RESET:#x}` |"
    );
    let _ = writeln!(
        out,
        "| 通用寄存器 | `r0`–`r{last_gpr}`（{GPR_COUNT} 个，{XLEN} 位）；`r{GPR_ZERO}` 恒为 `0`，写入无效 |"
    );
    let _ = writeln!(
        out,
        "| 谓词寄存器 | `p0`–`p{last_pred}`、`pt`（{PREDICATE_COUNT} 个，1 位）；`pt` 恒为真，写入无效 |"
    );
    let _ = writeln!(out);
}

fn write_encoding_tables(out: &mut String) {
    let opcode_w = field_width_or(FieldKind::Opcode, 9);
    let type_w = field_width_or(FieldKind::Type, 5);
    let round_w = field_width_or(FieldKind::Rounding, 3);
    let cond_w = field_width_or(FieldKind::Condition, 4);
    let space_w = field_width_or(FieldKind::Space, 3);
    let width_w = field_width_or(FieldKind::Width, 2);
    let ext_w = field_width_or(FieldKind::Extension, 1);
    let cache_w = field_width_or(FieldKind::Cache, 3);

    let _ = writeln!(out, "## 2. 编码表");
    let _ = writeln!(out);

    write_opcode_table(out, opcode_w);
    write_type_table(out, type_w);
    write_rounding_table(out, round_w);
    write_condition_table(out, cond_w);
    write_memory_tables(out, space_w, width_w, ext_w, cache_w);
}

fn opcode_lsb_or(fallback: u32) -> u32 {
    for spec in INSTRUCTIONS {
        for field in spec.format.fields {
            if field.kind == FieldKind::Opcode {
                return field.lsb;
            }
        }
    }
    fallback
}

fn write_opcode_table(out: &mut String, width: usize) {
    let base = opcode_lsb_or(55);
    let vector_bit = base + Opcode::VECTOR_BIT;
    let group_start = base + Opcode::GROUP_LSB;
    let group_end = group_start + Opcode::GROUP_WIDTH - 1;
    let minor_start = base + Opcode::MINOR_LSB;
    let minor_end = minor_start + Opcode::MINOR_WIDTH - 1;

    let _ = writeln!(out, "### 2.1 操作码（`opcode`，{width} 位）");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "操作码位于指令字 `[{vector_bit}:{base}]`，采用 `1 + {} + {}` 结构：`V`（1 位，`0` 表示标量指令）、`group`（{} 位，功能分组）与 `minor`（{} 位，组内操作码）。`{:#05x}` 与 `{:#05x}` 为保留非法操作码。",
        Opcode::GROUP_WIDTH,
        Opcode::MINOR_WIDTH,
        Opcode::GROUP_WIDTH,
        Opcode::MINOR_WIDTH,
        Opcode::RESERVED_ZERO,
        Opcode::RESERVED_MAX,
    );
    let _ = writeln!(out);

    let vector_range = format!("{vector_bit}");
    let group_range = format!("{group_end}:{group_start}");
    let minor_range = format!("{minor_end}:{minor_start}");
    write_bitfield_cells(
        out,
        &[
            (&vector_range, "V"),
            (&group_range, "group"),
            (&minor_range, "minor"),
        ],
    );
    let _ = writeln!(out);

    let _ = writeln!(out, "| `group` | 二进制 | 分类 | 当前指令 |");
    let _ = writeln!(out, "| --- | --- | --- | --- |");

    for category in Category::ALL.iter().copied() {
        let code = category.code();
        let inst_list = format_group_instructions(category);
        let _ = writeln!(
            out,
            "| `{code}` | `0b{code:03b}` | {} | {inst_list} |",
            category_name(category),
        );
    }
    let _ = writeln!(out);
}

fn format_group_instructions(category: Category) -> String {
    let mut grouped: Vec<(&'static str, Vec<u64>)> = Vec::new();
    for spec in INSTRUCTIONS.iter().copied() {
        if spec.category != category {
            continue;
        }
        if let Some((_, codes)) =
            grouped.iter_mut().find(|(name, _)| *name == spec.name)
        {
            codes.push(spec.opcode.code());
        } else {
            grouped.push((spec.name, vec![spec.opcode.code()]));
        }
    }

    let entries: Vec<String> = grouped
        .into_iter()
        .map(|(name, codes)| {
            let code_list: Vec<String> =
                codes.into_iter().map(|c| format!("`{c:#05x}`")).collect();
            format!("`{name}`（{}）", code_list.join("、"))
        })
        .collect();

    entries.join("、")
}

fn write_type_table(out: &mut String, width: usize) {
    let _ = writeln!(out, "### 2.2 操作数类型（`type`，{width} 位）");
    let _ = writeln!(out);
    let _ = writeln!(out, "| 名称 | 编码 | 位宽 | 说明 |");
    let _ = writeln!(out, "| --- | --- | --- | --- |");

    for ty in Type::ALL.iter().copied() {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | {} 位 | {} |",
            ty.name(),
            ty.code(),
            ty.width(),
            type_desc(ty)
        );
    }
    let _ = writeln!(out);
}

fn write_rounding_table(out: &mut String, width: usize) {
    let _ = writeln!(out, "### 2.3 舍入模式（`rounding`，{width} 位）");
    let _ = writeln!(out);
    let _ = writeln!(out, "| 修饰符 | 编码 | 说明 |");
    let _ = writeln!(out, "| --- | --- | --- |");

    for mode in RoundingMode::ALL.iter().copied() {
        let _ = writeln!(
            out,
            "| `{}` | `{}` | {} |",
            mode.name(),
            mode.code(),
            rounding_desc(mode)
        );
    }
    let _ = writeln!(out);
}

fn write_condition_table(out: &mut String, width: usize) {
    let _ =
        writeln!(out, "### 2.4 比较条件（`cond`，{width} 位 `[U, L, G, E]`）");
    let _ = writeln!(out);
    let _ = writeln!(out, "| 编码 | `ULGE` | 浮点名 | 整数名 | 说明 |");
    let _ = writeln!(out, "| --- | --- | --- | --- | --- |");

    for cond in Condition::ALL.iter().copied() {
        let code = cond.code();
        let int_cell = cond
            .int_name()
            .map_or_else(|| "—".to_owned(), |name| format!("`{name}`"));
        let _ = writeln!(
            out,
            "| `{code}` | `{code:0width$b}` | `{}` | {int_cell} | {} |",
            cond.float_name(),
            condition_desc(cond)
        );
    }
    let _ = writeln!(out);
}

fn write_memory_tables(
    out: &mut String,
    space_w: usize,
    width_w: usize,
    ext_w: usize,
    cache_w: usize,
) {
    let _ = writeln!(out, "### 2.5 访存编码");
    let _ = writeln!(out);

    let _ = writeln!(out, "#### 地址空间（`space`，{space_w} 位）");
    let _ = writeln!(out);
    let _ = writeln!(out, "| 名称 | 编码 | 权限 | 说明 |");
    let _ = writeln!(out, "| --- | --- | --- | --- |");
    for space in AddressSpace::ALL.iter().copied() {
        let access = if space.is_writable() {
            "读写"
        } else {
            "只读"
        };
        let _ = writeln!(
            out,
            "| `{}` | `{}` | {access} | {} |",
            space.name(),
            space.code(),
            space_desc(space)
        );
    }
    let _ = writeln!(out);

    let _ = writeln!(
        out,
        "#### 访问宽度（`width`，{width_w} 位）与扩展方式（`ext`，{ext_w} 位）"
    );
    let _ = writeln!(out);
    let _ = writeln!(out, "| 字段 | 编码 | 含义 |");
    let _ = writeln!(out, "| --- | --- | --- |");
    for width in AccessWidth::ALL.iter().copied() {
        let _ = writeln!(
            out,
            "| `width` | `{}` | {} 位（{} 字节） |",
            width.code(),
            width.bits(),
            width.bytes()
        );
    }
    for ext in Extension::ALL.iter().copied() {
        let desc = match ext {
            Extension::Zero => format!("零扩展至 {XLEN} 位"),
            Extension::Sign => format!("符号扩展至 {XLEN} 位"),
        };
        let _ = writeln!(out, "| `ext` | `{}` | {desc} |", ext.code());
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "#### 缓存策略（`cache`，{cache_w} 位）");
    let _ = writeln!(out);
    let _ = writeln!(out, "| 修饰符 | 编码 | 适用指令 | 说明 |");
    let _ = writeln!(out, "| --- | --- | --- | --- |");
    for policy in CachePolicy::ALL.iter().copied() {
        let ops = cache_ops(policy);
        let default_note = if CachePolicy::default_for(Operation::Load)
            == Some(policy)
        {
            "（`load` 默认）"
        } else if CachePolicy::default_for(Operation::Store) == Some(policy) {
            "（`store` 默认）"
        } else {
            ""
        };
        let _ = writeln!(
            out,
            "| `{}` | `{}` | {ops} | {}{default_note} |",
            policy.name(),
            policy.code(),
            cache_desc(policy)
        );
    }
    let _ = writeln!(out);
}

fn write_instructions(out: &mut String) {
    let opcode_w = field_width_or(FieldKind::Opcode, 9);

    let _ = writeln!(out, "## 3. 指令参考");
    let _ = writeln!(out);
    let _ = writeln!(out, "### 3.1 总览");
    let _ = writeln!(out);
    let _ = writeln!(out, "| 分类 | 助记符 | 操作码 | 语法 | 说明 |");
    let _ = writeln!(out, "| --- | --- | --- | --- | --- |");

    for spec in INSTRUCTIONS {
        let sig = spec.format.syntax.render_signature(spec.name);
        let _ = writeln!(
            out,
            "| {} | `{}` | `{:#05x}` | `{sig}` | {} |",
            category_name(spec.category),
            spec.name,
            spec.opcode.code(),
            spec.summary
        );
    }
    let _ = writeln!(out);

    let categories = [
        Category::Arithmetic,
        Category::Memory,
        Category::Comparison,
        Category::Control,
    ];

    let mut section = 2_usize;
    for category in categories {
        let group: Vec<&InstructionSpec> = INSTRUCTIONS
            .iter()
            .copied()
            .filter(|spec| spec.category == category)
            .collect();
        if group.is_empty() {
            continue;
        }
        let _ =
            writeln!(out, "### 3.{section} {}指令", category_name(category));
        let _ = writeln!(out);
        for spec in group {
            write_instruction_detail(out, spec, opcode_w);
        }
        section += 1;
    }
}

fn write_instruction_detail(
    out: &mut String,
    spec: &InstructionSpec,
    opcode_w: usize,
) {
    let title = instruction_heading(spec);
    let sig = spec.format.syntax.render_signature(spec.name);

    let _ = writeln!(out, "#### {title}");
    let _ = writeln!(out);
    let _ = writeln!(out, "{}。", spec.summary.trim_end_matches('。'));
    let _ = writeln!(out);
    let _ = writeln!(out, "```text");
    let _ = writeln!(out, "{sig}");
    let _ = writeln!(out, "```");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "操作码：`{:#05x}`（`{:0opcode_w$b}`）。",
        spec.opcode.code(),
        spec.opcode.code()
    );
    let _ = writeln!(out);

    write_ascii_bitfield_box(out, spec.format);
    let _ = writeln!(out);

    write_field_summary(out, spec.operation, spec.format);
    let _ = writeln!(out);
}

fn instruction_heading(spec: &InstructionSpec) -> String {
    let overloaded = INSTRUCTIONS
        .iter()
        .filter(|other| other.name == spec.name)
        .count()
        > 1;
    if !overloaded {
        return format!("`{}`", spec.name);
    }
    let has_imm = spec
        .format
        .fields
        .iter()
        .any(|field| field.kind == FieldKind::Immediate);
    let form = if has_imm { "立即数" } else { "寄存器" };
    format!("`{}`（{form}）", spec.name)
}

fn write_field_summary(
    out: &mut String,
    operation: Operation,
    format: &FormatSpec,
) {
    let active_fields: Vec<&FieldSpec> = format
        .fields
        .iter()
        .filter(|field| {
            !matches!(field.kind, FieldKind::Opcode | FieldKind::Reserved)
        })
        .collect();

    if !active_fields.is_empty() {
        let _ = writeln!(out, "| 字段 | 位域 | 说明 |");
        let _ = writeln!(out, "| --- | --- | --- |");
        for field in active_fields {
            let range = if field.msb == field.lsb {
                format!("`[{}]`", field.msb)
            } else {
                format!("`[{}:{}]`", field.msb, field.lsb)
            };
            let _ = writeln!(
                out,
                "| `{}` | {range} | {} |",
                field.name,
                field_desc(operation, field)
            );
        }
    }

    if !format.elements.is_empty() {
        let _ = writeln!(out);
        for element in format.elements {
            let (kind_desc, parts) = match element.kind {
                ElementKind::AccessType {
                    width,
                    extension: Some(ext),
                } => ("访存类型", format!("`{width}`、`{ext}`")),
                ElementKind::AccessType {
                    width,
                    extension: None,
                } => ("访存类型", format!("`{width}`")),
                ElementKind::Address {
                    space,
                    base,
                    offset,
                } => ("内存地址", format!("`{space}`、`{base}`、`{offset}`")),
            };
            let _ = writeln!(
                out,
                "- `{{{}}}`（{kind_desc}）：由 {parts} 组成。",
                element.label
            );
        }
    }
}

fn write_ascii_bitfield_box(out: &mut String, format: &FormatSpec) {
    let ranges: Vec<(String, &'static str)> = format
        .fields
        .iter()
        .map(|field| {
            let range = if field.msb == field.lsb {
                format!("{}", field.msb)
            } else {
                format!("{}:{}", field.msb, field.lsb)
            };
            (range, field.name)
        })
        .collect();
    let pairs: Vec<(&str, &str)> = ranges
        .iter()
        .map(|(range, name)| (range.as_str(), *name))
        .collect();
    write_bitfield_cells(out, &pairs);
}

fn write_bitfield_cells(out: &mut String, pairs: &[(&str, &str)]) {
    let cells: Vec<(&str, &str, usize)> = pairs
        .iter()
        .map(|&(range, name)| (range, name, range.len().max(name.len())))
        .collect();

    let mut border = String::from("+");
    for &(_, _, width) in &cells {
        for _ in 0..(width + 2) {
            border.push('-');
        }
        border.push('+');
    }

    let mut range_row = String::from("|");
    let mut name_row = String::from("|");
    for (range, name, width) in &cells {
        push_centered(&mut range_row, range, *width);
        push_centered(&mut name_row, name, *width);
    }

    let _ = writeln!(out, "```text");
    let _ = writeln!(out, "{border}");
    let _ = writeln!(out, "{range_row}");
    let _ = writeln!(out, "{border}");
    let _ = writeln!(out, "{name_row}");
    let _ = writeln!(out, "{border}");
    let _ = writeln!(out, "```");
}

fn push_centered(row: &mut String, text: &str, width: usize) {
    let pad = width.saturating_sub(text.len());
    let left = pad / 2;
    let right = pad - left;
    row.push(' ');
    for _ in 0..left {
        row.push(' ');
    }
    row.push_str(text);
    for _ in 0..right {
        row.push(' ');
    }
    row.push_str(" |");
}

const fn category_name(category: Category) -> &'static str {
    match category {
        Category::Arithmetic => "算术",
        Category::Memory => "访存",
        Category::Comparison => "比较",
        Category::Control => "控制",
    }
}

fn field_desc(operation: Operation, field: &FieldSpec) -> String {
    match field.kind {
        FieldKind::Opcode => "操作码".to_owned(),
        FieldKind::Type => "操作数类型".to_owned(),
        FieldKind::Rounding => "舍入模式".to_owned(),
        FieldKind::Condition => "比较条件".to_owned(),
        FieldKind::Bool => match field.name {
            "sat" => "饱和标志".to_owned(),
            "pred_inv" => "谓词取反标志".to_owned(),
            _ => "布尔标志".to_owned(),
        },
        FieldKind::Reserved => "保留位".to_owned(),
        FieldKind::Gpr => "通用寄存器索引".to_owned(),
        FieldKind::Predicate => "谓词寄存器索引".to_owned(),
        FieldKind::Immediate => format!("{} 位立即数", field.width()),
        FieldKind::Space => "地址空间".to_owned(),
        FieldKind::Width => "访问宽度".to_owned(),
        FieldKind::Cache => "缓存策略".to_owned(),
        FieldKind::Extension => "扩展方式".to_owned(),
        FieldKind::Offset => match operation {
            Operation::Br => format!("{} 位有符号指令数偏移", field.width()),
            Operation::Load | Operation::Store => {
                format!("{} 位有符号字节偏移", field.width())
            }
            _ => format!("{} 位有符号偏移", field.width()),
        },
    }
}

const fn type_desc(ty: Type) -> &'static str {
    match ty {
        Type::U64 => "64 位无符号整数",
        Type::S64 => "64 位有符号整数",
        Type::U32 => "32 位无符号整数",
        Type::S32 => "32 位有符号整数",
        Type::U16 => "16 位无符号整数",
        Type::S16 => "16 位有符号整数",
        Type::U8 => "8 位无符号整数",
        Type::S8 => "8 位有符号整数",
        Type::F32 => "单精度浮点（IEEE 754 binary32）",
        Type::Tf32 => "TensorFloat-32（10 位尾数）",
        Type::F16 => "半精度浮点（IEEE 754 binary16）",
        Type::Bf16 => "Brain Float 16（8 位指数、7 位尾数）",
        Type::F8e8m0fnu => "FP8 E8M0 无符号缩放因子",
        Type::F8e5m2 => "FP8 E5M2 浮点",
        Type::F8e5m2fnuz => "FP8 E5M2FNUZ 浮点",
        Type::F8e4m3fn => "FP8 E4M3FN 浮点",
        Type::F8e4m3fnuz => "FP8 E4M3FNUZ 浮点",
        Type::F6e3m2fn => "FP6 E3M2 浮点",
        Type::F6e2m3fn => "FP6 E2M3 浮点",
        Type::F4e2m1fn => "FP4 E2M1 浮点",
        Type::Bool => "1 位布尔真值",
    }
}

const fn rounding_desc(mode: RoundingMode) -> &'static str {
    match mode {
        RoundingMode::None => "无舍入（用于整数）",
        RoundingMode::Rne => "就近舍入，偶数优先",
        RoundingMode::Rtz => "向零舍入",
        RoundingMode::Rdn => "向负无穷舍入",
        RoundingMode::Rup => "向正无穷舍入",
        RoundingMode::Rmm => "就近舍入，远离零优先",
    }
}

const fn condition_desc(cond: Condition) -> &'static str {
    match cond {
        Condition::False => "恒假",
        Condition::Oeq => "有序且相等",
        Condition::Ogt => "有序且大于",
        Condition::Oge => "有序且大于等于",
        Condition::Olt => "有序且小于",
        Condition::Ole => "有序且小于等于",
        Condition::One => "有序且不相等",
        Condition::Ord => "有序（两操作数均非 NaN）",
        Condition::Uno => "无序（存在 NaN）",
        Condition::Ueq => "无序或相等",
        Condition::Ugt => "无序或大于",
        Condition::Uge => "无序或大于等于",
        Condition::Ult => "无序或小于",
        Condition::Ule => "无序或小于等于",
        Condition::Une => "无序或不相等",
        Condition::True => "恒真",
    }
}

const fn space_desc(space: AddressSpace) -> &'static str {
    match space {
        AddressSpace::Generic => "通用地址空间",
        AddressSpace::Global => "全局内存空间",
        AddressSpace::Shared => "共享内存空间",
        AddressSpace::Local => "局部内存空间",
        AddressSpace::Const => "常量内存空间",
        AddressSpace::Param => "参数内存空间",
    }
}

const fn cache_ops(policy: CachePolicy) -> &'static str {
    match (
        policy.supports(Operation::Load),
        policy.supports(Operation::Store),
    ) {
        (true, true) => "`load`、`store`",
        (true, false) => "`load`",
        (false, true) => "`store`",
        (false, false) => "—",
    }
}

const fn cache_desc(policy: CachePolicy) -> &'static str {
    match policy {
        CachePolicy::Ca => "各级缓存均缓存",
        CachePolicy::Cg => "仅在全局级缓存",
        CachePolicy::Cs => "流式访问，优先驱逐",
        CachePolicy::Lu => "最后一次使用提示",
        CachePolicy::Cv => "绕过缓存直接读取",
        CachePolicy::Wb => "写回缓存",
        CachePolicy::Wt => "直写内存",
    }
}
