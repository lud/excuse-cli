use super::*;

#[test]
fn format_names() {
    assert_eq!(CoverageFormat::Lcov.name(), "lcov");
    assert_eq!(CoverageFormat::Cobertura.name(), "cobertura");
}

#[test]
fn formats_are_found_by_name() {
    assert_eq!(
        CoverageFormat::from_name("lcov"),
        Some(CoverageFormat::Lcov)
    );
    assert_eq!(
        CoverageFormat::from_name("cobertura"),
        Some(CoverageFormat::Cobertura)
    );
}

#[test]
fn every_format_is_found_by_its_own_name() {
    for format in CoverageFormat::ALL {
        assert_eq!(CoverageFormat::from_name(format.name()), Some(format));
    }
}

#[test]
fn format_names_are_unique() {
    for (i, a) in CoverageFormat::ALL.iter().enumerate() {
        for b in &CoverageFormat::ALL[i + 1..] {
            assert_ne!(a.name(), b.name());
        }
    }
}

#[test]
fn unknown_names() {
    assert_eq!(CoverageFormat::from_name(""), None);
    assert_eq!(CoverageFormat::from_name("nope"), None);
    assert_eq!(CoverageFormat::from_name("json"), None);
    assert_eq!(CoverageFormat::from_name("lcov.info"), None);
    assert_eq!(CoverageFormat::from_name("cobertura.xml"), None);
}

#[test]
fn names_are_case_sensitive() {
    assert_eq!(CoverageFormat::from_name("LCOV"), None);
    assert_eq!(CoverageFormat::from_name("Lcov"), None);
    assert_eq!(CoverageFormat::from_name("Cobertura"), None);
}

#[test]
fn names_are_not_trimmed() {
    assert_eq!(CoverageFormat::from_name(" lcov"), None);
    assert_eq!(CoverageFormat::from_name("lcov "), None);
    assert_eq!(CoverageFormat::from_name("lcov\n"), None);
}
