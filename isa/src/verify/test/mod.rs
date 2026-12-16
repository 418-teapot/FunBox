use super::{ExpectedDiagnostic, parse_expectations, verify_diagnostics};
use crate::test::TestResult;

#[test]
fn parses_expectations_with_inline_and_relative_offsets() -> TestResult {
    let source = "\
# leading comment
# expected-error@+1 {{next line error}}
bad_instr
add.gpr.u128 r1, r2, r3 # expected-error {{inline error}}
other_instr
# expected-error@-1 {{previous line error}}
# expected-error {{single } brace inside message}}
#expected-error{{no space before braces}}
";

    let parsed = parse_expectations(source)?;
    assert_eq!(
        parsed,
        vec![
            ExpectedDiagnostic {
                source_line: 2,
                target_line: 3,
                message: "next line error".to_owned(),
            },
            ExpectedDiagnostic {
                source_line: 4,
                target_line: 4,
                message: "inline error".to_owned(),
            },
            ExpectedDiagnostic {
                source_line: 6,
                target_line: 5,
                message: "previous line error".to_owned(),
            },
            ExpectedDiagnostic {
                source_line: 7,
                target_line: 7,
                message: "single } brace inside message".to_owned(),
            },
            ExpectedDiagnostic {
                source_line: 8,
                target_line: 8,
                message: "no space before braces".to_owned(),
            },
        ]
    );
    Ok(())
}

#[test]
fn rejects_malformed_directives_and_empty_specs() {
    let bad_cases = [
        "# expected-error@+0 {{zero}}",
        "# expected-error@-0 {{zero}}",
        "# expected-error@-1 {{before line 1}}",
        "# expected-error@1 {{missing sign}}",
        "# expected-error@+ {{missing digits}}",
        "# expected-error@",
        "# expected-error",
        "# expected-error ",
        "# expected-error missing braces",
        "# expected-error {{unterminated",
        "# expected-error {{   }}",
        "# expected-error {{}}}",
        "# expected-error {{ok}} trailing",
        "# no expectations here",
        "# unexpected-error {{wrong directive name}}",
        "# expected-error-extra {{wrong directive suffix}}",
    ];
    for case in bad_cases {
        assert!(
            parse_expectations(case).is_err(),
            "expected failure for {case:?}"
        );
    }
}

#[test]
fn verifies_diagnostics_with_one_to_one_greedy_matching() -> TestResult {
    let expected = parse_expectations(
        "\
# expected-error@+1 {{unknown type}}
bad1
bad2 # expected-error {{unknown instruction}}
",
    )?;

    verify_diagnostics(
        &expected,
        &[
            (2, "test.s:2:9: unknown type \"u128\"".to_owned()),
            (3, "test.s:3:1: unknown instruction \"bad2\"".to_owned()),
        ],
    )?;

    // Wrong line must fail.
    assert!(
        verify_diagnostics(
            &expected,
            &[
                (99, "test.s:99:9: unknown type \"u128\"".to_owned()),
                (3, "test.s:3:1: unknown instruction \"bad2\"".to_owned()),
            ],
        )
        .is_err()
    );

    // Wrong message must fail.
    assert!(
        verify_diagnostics(
            &expected,
            &[
                (2, "test.s:2:9: something else".to_owned()),
                (3, "test.s:3:1: unknown instruction \"bad2\"".to_owned()),
            ],
        )
        .is_err()
    );

    // Empty actual diagnostics (unexpected success) must fail.
    assert!(verify_diagnostics(&expected, &[]).is_err());

    // Unexpected extra diagnostic must fail.
    assert!(
        verify_diagnostics(
            &expected,
            &[
                (2, "unknown type".to_owned()),
                (3, "unknown instruction".to_owned()),
                (4, "extra error".to_owned()),
            ],
        )
        .is_err()
    );

    // Duplicate expectation requires two distinct matching diagnostics.
    let dup = parse_expectations(
        "# expected-error {{boom}}\n# expected-error@-1 {{boom}}\n",
    )?;
    assert!(verify_diagnostics(&dup, &[(1, "boom".to_owned())]).is_err());
    verify_diagnostics(
        &dup,
        &[(1, "boom 1".to_owned()), (1, "boom 2".to_owned())],
    )?;

    Ok(())
}
