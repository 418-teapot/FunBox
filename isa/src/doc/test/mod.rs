use crate::{
    AddressSpace, CachePolicy, Category, Condition, INSTRUCTIONS, RoundingMode,
    Type, doc,
};

#[test]
fn renders_all_specs_encodings_and_aligned_bitfield_boxes() {
    let md = doc::render();
    assert_eq!(md, doc::render());

    for ty in Type::ALL {
        assert!(md.contains(&format!("| `{}` |", ty.name())));
    }
    for mode in RoundingMode::ALL {
        assert!(md.contains(&format!("| `{}` |", mode.name())));
    }
    for cond in Condition::ALL {
        assert!(md.contains(&format!("`{}`", cond.float_name())));
    }
    for space in AddressSpace::ALL {
        assert!(md.contains(&format!("| `{}` |", space.name())));
    }
    for policy in CachePolicy::ALL {
        assert!(md.contains(&format!("| `{}` |", policy.name())));
    }

    for spec in INSTRUCTIONS {
        assert!(md.contains(&spec.format.syntax.render_signature(spec.name)));
        assert!(md.contains(spec.summary));
        assert!(md.contains(&format!("{:#05x}", spec.opcode.code())));
    }

    for category in Category::ALL {
        assert!(md.contains(&format!(
            "| `{}` | `0b{:03b}` |",
            category.code(),
            category.code()
        )));
    }

    let ordered_specs: Vec<_> = [
        Category::Arithmetic,
        Category::Memory,
        Category::Comparison,
        Category::Control,
    ]
    .into_iter()
    .flat_map(|category| {
        INSTRUCTIONS
            .iter()
            .copied()
            .filter(move |spec| spec.category == category)
    })
    .collect();

    let boxes = extract_bitfield_boxes(&md);
    assert_eq!(boxes.len(), 1 + ordered_specs.len());

    assert_aligned_box_contains(&boxes[0], &["V", "group", "minor"]);

    for (boxed, spec) in boxes[1..].iter().zip(ordered_specs.iter()) {
        let field_names: Vec<&str> =
            spec.format.fields.iter().map(|f| f.name).collect();
        assert_aligned_box_contains(boxed, &field_names);
    }
}

fn assert_aligned_box_contains(boxed: &[String], expected_cells: &[&str]) {
    assert_eq!(boxed.len(), 5);
    let width = boxed[0].len();
    for line in boxed {
        assert_eq!(line.len(), width, "misaligned box line: {line}");
    }
    let cells: Vec<&str> = boxed[3].split('|').map(str::trim).collect();
    for &expected in expected_cells {
        assert!(
            cells.contains(&expected),
            "missing cell {expected} in {cells:?}"
        );
    }
}

fn extract_bitfield_boxes(md: &str) -> Vec<Vec<String>> {
    let mut boxes = Vec::new();
    let mut in_text = false;
    let mut current: Vec<String> = Vec::new();

    for line in md.lines() {
        if line == "```text" {
            in_text = true;
            current.clear();
            continue;
        }
        if line == "```" && in_text {
            in_text = false;
            if current.first().is_some_and(|first| first.starts_with('+')) {
                boxes.push(current.clone());
            }
            continue;
        }
        if in_text {
            current.push(line.to_owned());
        }
    }

    boxes
}
