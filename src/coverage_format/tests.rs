use super::*;

fn file(path: &str, lines: &[(u32, bool)]) -> ReportFile {
    ReportFile {
        path: path.to_string(),
        lines: lines.to_vec(),
    }
}

mod names {
    use super::*;

    #[test]
    fn format_names() {
        assert_eq!(CoverageFormat::Lcov.name(), "lcov");
    }

    #[test]
    fn registered_formats_in_order() {
        let names: Vec<&str> = CoverageFormat::ALL.iter().map(|f| f.name()).collect();
        assert_eq!(names, vec!["lcov"]);
    }

    #[test]
    fn formats_are_found_by_name() {
        assert_eq!(
            CoverageFormat::from_name("lcov"),
            Some(CoverageFormat::Lcov)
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
    }

    #[test]
    fn formats_without_a_parser_are_unknown() {
        assert_eq!(CoverageFormat::from_name("cobertura"), None);
    }

    #[test]
    fn names_are_case_sensitive() {
        assert_eq!(CoverageFormat::from_name("LCOV"), None);
        assert_eq!(CoverageFormat::from_name("Lcov"), None);
    }

    #[test]
    fn names_are_not_trimmed() {
        assert_eq!(CoverageFormat::from_name(" lcov"), None);
        assert_eq!(CoverageFormat::from_name("lcov "), None);
        assert_eq!(CoverageFormat::from_name("lcov\n"), None);
    }
}

mod parse {
    use super::*;

    #[test]
    fn lcov_report() {
        let report = b"TN:\nSF:lib/a.ex\nDA:1,3\nDA:2,0\nend_of_record\nSF:/abs/b.ex\nDA:7,1\nend_of_record\n";
        assert_eq!(
            CoverageFormat::Lcov.parse(report),
            Ok(vec![
                file("lib/a.ex", &[(1, true), (2, false)]),
                file("/abs/b.ex", &[(7, true)]),
            ])
        );
    }

    #[test]
    fn lcov_report_keeps_repeats_in_report_order() {
        let report = b"SF:b.ex\nDA:2,0\nDA:1,1\nend_of_record\nSF:a.ex\nend_of_record\nSF:b.ex\nDA:2,4\nend_of_record\n";
        assert_eq!(
            CoverageFormat::Lcov.parse(report),
            Ok(vec![
                file("b.ex", &[(2, false), (1, true)]),
                file("a.ex", &[]),
                file("b.ex", &[(2, true)]),
            ])
        );
    }

    #[test]
    fn empty_lcov_report() {
        assert_eq!(CoverageFormat::Lcov.parse(b""), Ok(vec![]));
    }

    #[test]
    fn lcov_errors_are_the_lcov_parser_errors() {
        assert_eq!(
            CoverageFormat::Lcov.parse(b"SF:a.ex\nDA:1,1\nDA:x,1\nend_of_record\n"),
            Err(ReportParseError::from(LcovError::InvalidLineRecord {
                line: 3
            }))
        );
        assert_eq!(
            CoverageFormat::Lcov.parse(b"SF:a.ex\nDA:1,1\n"),
            Err(ReportParseError::from(LcovError::UnclosedSection {
                opened_at: 1
            }))
        );
    }

    #[test]
    fn parse_errors_read_as_the_parser_error() {
        let error = ReportParseError::from(LcovError::InvalidLineRecord { line: 3 });
        assert_eq!(error.to_string(), "line 3: invalid DA record");
        assert!(std::error::Error::source(&error).is_none());
    }
}
