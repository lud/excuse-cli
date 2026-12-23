use super::*;
use crate::coverage_format::CoverageFormat;

fn parse(text: &str) -> (Frontmatter, &str) {
    match parse_frontmatter(text) {
        Ok(parsed) => parsed,
        Err(err) => panic!("expected {text:?} to parse, got {err:?}"),
    }
}

fn block(toml: &str) -> String {
    format!("+++\n{toml}+++\n")
}

fn config(toml: &str) -> Config {
    parse(&block(toml)).0.config
}

fn unknown_keys(toml: &str) -> Vec<String> {
    parse(&block(toml)).0.unknown_keys
}

fn error(text: &str) -> FrontmatterError {
    match parse_frontmatter(text) {
        Err(err) => err,
        Ok(parsed) => panic!("expected {text:?} to fail, got {parsed:?}"),
    }
}

fn assert_missing(text: &str) {
    let err = error(text);
    assert!(
        matches!(err, FrontmatterError::Missing),
        "{text:?} gave {err:?}"
    );
}

fn assert_unclosed(text: &str) {
    let err = error(text);
    assert!(
        matches!(err, FrontmatterError::Unclosed),
        "{text:?} gave {err:?}"
    );
}

fn assert_invalid_toml(toml: &str) {
    let err = error(&block(toml));
    assert!(
        matches!(err, FrontmatterError::InvalidToml(_)),
        "{toml:?} gave {err:?}"
    );
}

fn assert_missing_version(toml: &str) {
    let err = error(&block(toml));
    assert!(
        matches!(err, FrontmatterError::MissingVersion),
        "{toml:?} gave {err:?}"
    );
}

fn assert_invalid_version(toml: &str) {
    let err = error(&block(toml));
    assert!(
        matches!(err, FrontmatterError::InvalidVersion),
        "{toml:?} gave {err:?}"
    );
}

fn assert_unsupported_version(toml: &str, version: i64) {
    match error(&block(toml)) {
        FrontmatterError::UnsupportedVersion(reported) => assert_eq!(reported, version),
        err => panic!("expected {toml:?} to have an unsupported version, got {err:?}"),
    }
}

fn assert_unknown_format(toml: &str, name: &str) {
    match error(&block(toml)) {
        FrontmatterError::UnknownFormat(reported) => assert_eq!(reported, name, "{toml:?}"),
        err => panic!("expected {toml:?} to have the unknown format {name:?}, got {err:?}"),
    }
}

fn assert_invalid_value(toml: &str, key: &str) {
    match error(&block(toml)) {
        FrontmatterError::InvalidValue(reported) => assert_eq!(reported, key, "{toml:?}"),
        err => panic!("expected {toml:?} to have an invalid {key:?}, got {err:?}"),
    }
}

mod delimiters {
    use super::*;

    #[test]
    fn minimal_frontmatter() {
        let (frontmatter, body) = parse("+++\nversion = 1\n+++\n");
        assert_eq!(frontmatter.raw, "version = 1\n");
        assert_eq!(frontmatter.config.version, 1);
        assert_eq!(body, "");
    }

    #[test]
    fn closing_delimiter_without_final_newline() {
        let (frontmatter, body) = parse("+++\nversion = 1\n+++");
        assert_eq!(frontmatter.raw, "version = 1\n");
        assert_eq!(body, "");
    }

    #[test]
    fn closing_delimiter_ending_with_a_carriage_return() {
        let (frontmatter, body) = parse("+++\r\nversion = 1\r\n+++\r");
        assert_eq!(frontmatter.raw, "version = 1\n");
        assert_eq!(body, "");
    }

    #[test]
    fn lone_carriage_return_does_not_end_the_opening_delimiter() {
        assert_missing("+++\rversion = 1\n+++\n");
    }

    #[test]
    fn empty_file() {
        assert_missing("");
    }

    #[test]
    fn file_without_frontmatter() {
        assert_missing("lib/a.ex:3 a1b2c3d4e5f6 Some reason\n");
        assert_missing("version = 1\n");
        assert_missing("# comment\n+++\nversion = 1\n+++\n");
    }

    #[test]
    fn blank_line_before_the_opening_delimiter() {
        assert_missing("\n+++\nversion = 1\n+++\n");
        assert_missing("   \n+++\nversion = 1\n+++\n");
        assert_missing("\r\n+++\nversion = 1\n+++\n");
    }

    #[test]
    fn indented_opening_delimiter() {
        assert_missing(" +++\nversion = 1\n+++\n");
        assert_missing("\t+++\nversion = 1\n+++\n");
    }

    #[test]
    fn opening_delimiter_with_other_text() {
        assert_missing("++++\nversion = 1\n+++\n");
        assert_missing("++\nversion = 1\n+++\n");
        assert_missing("+++ toml\nversion = 1\n+++\n");
        assert_missing("+++toml\nversion = 1\n+++\n");
        assert_missing("+++version = 1\n+++\n");
        assert_missing("---\nversion = 1\n---\n");
    }

    #[test]
    fn opening_delimiter_alone() {
        assert_unclosed("+++");
        assert_unclosed("+++\n");
        assert_unclosed("+++\n\n");
    }

    #[test]
    fn missing_closing_delimiter() {
        assert_unclosed("+++\nversion = 1\n");
        assert_unclosed("+++\nversion = 1");
        assert_unclosed("+++\nversion = 1\nlib/a.ex:3 a1b2c3d4e5f6 Some reason\n");
    }

    #[test]
    fn indented_closing_delimiter_does_not_close() {
        assert_unclosed("+++\nversion = 1\n +++\n");
        assert_unclosed("+++\nversion = 1\n\t+++\n");
    }

    #[test]
    fn closing_delimiter_with_other_text_does_not_close() {
        assert_unclosed("+++\nversion = 1\n++++\n");
        assert_unclosed("+++\nversion = 1\n+++ toml\n");
        assert_unclosed("+++\nversion = 1\n+++toml\n");
        assert_unclosed("+++\nversion = 1\n++\n");
    }

    #[test]
    fn later_delimiter_closes_after_a_malformed_one() {
        let (frontmatter, body) = parse("+++\nversion = 1\n# +++\n+++\nbody\n");
        assert_eq!(frontmatter.raw, "version = 1\n# +++\n");
        assert_eq!(body, "body\n");
    }

    #[test]
    fn trailing_spaces_and_tabs_on_delimiters() {
        let (frontmatter, body) = parse("+++ \t\nversion = 1\n+++\t \nbody\n");
        assert_eq!(frontmatter.raw, "version = 1\n");
        assert_eq!(body, "body\n");

        let (frontmatter, body) = parse("+++  \nversion = 1\n+++  ");
        assert_eq!(frontmatter.raw, "version = 1\n");
        assert_eq!(body, "");
    }

    #[test]
    fn empty_block_has_no_version() {
        assert_missing_version("");
        assert_missing_version("\n\n");
        assert_missing_version("# only a comment\n");
    }
}

mod bom {
    use super::*;

    #[test]
    fn leading_bom_is_accepted_and_left_out() {
        let (frontmatter, body) = parse("\u{feff}+++\nversion = 1\n+++\nbody\n");
        assert_eq!(frontmatter.raw, "version = 1\n");
        assert_eq!(frontmatter.config.version, 1);
        assert_eq!(body, "body\n");
    }

    #[test]
    fn bom_alone() {
        assert_missing("\u{feff}");
    }

    #[test]
    fn two_boms() {
        assert_missing("\u{feff}\u{feff}+++\nversion = 1\n+++\n");
    }

    #[test]
    fn bom_after_a_blank_line() {
        assert_missing("\n\u{feff}+++\nversion = 1\n+++\n");
    }

    #[test]
    fn bom_before_the_closing_delimiter_does_not_close() {
        assert_unclosed("+++\nversion = 1\n\u{feff}+++\n");
    }
}

mod body {
    use super::*;

    #[test]
    fn body_is_everything_after_the_closing_delimiter_line() {
        let (_, body) = parse("+++\nversion = 1\n+++\nlib/a.ex:3 a1b2c3d4e5f6 r\n# c\n");
        assert_eq!(body, "lib/a.ex:3 a1b2c3d4e5f6 r\n# c\n");
    }

    #[test]
    fn body_without_final_newline() {
        let (_, body) = parse("+++\nversion = 1\n+++\nlib/a.ex:3 a1b2c3d4e5f6 r");
        assert_eq!(body, "lib/a.ex:3 a1b2c3d4e5f6 r");
    }

    #[test]
    fn body_is_kept_as_is() {
        let (_, body) = parse("+++\nversion = 1\n+++\n\n  a \t\r\n\r\n# c  \n");
        assert_eq!(body, "\n  a \t\r\n\r\n# c  \n");
    }

    #[test]
    fn delimiter_lines_in_the_body_are_body() {
        let (frontmatter, body) = parse("+++\nversion = 1\n+++\nx\n+++\ny\n+++\n");
        assert_eq!(frontmatter.raw, "version = 1\n");
        assert_eq!(body, "x\n+++\ny\n+++\n");
    }

    #[test]
    fn body_that_would_confuse_a_toml_reader() {
        let text = "+++\nversion = 1\n+++\nlib/a.ex:3 a1b2c3d4e5f6 it's \"\"\" a reason\n";
        let (_, body) = parse(text);
        assert_eq!(body, "lib/a.ex:3 a1b2c3d4e5f6 it's \"\"\" a reason\n");
    }
}

mod line_count {
    use super::*;

    #[test]
    fn minimal_frontmatter() {
        assert_eq!(parse("+++\nversion = 1\n+++\n").0.line_count, 3);
        assert_eq!(parse("+++\nversion = 1\n+++").0.line_count, 3);
        assert_eq!(parse("+++\nversion = 1\n+++\nbody\nbody\n").0.line_count, 3);
    }

    #[test]
    fn blank_lines_and_comments_count() {
        assert_eq!(parse("+++\n\n# c\nversion = 1\n\n+++\n").0.line_count, 6);
    }

    #[test]
    fn multi_line_strings_count_their_lines() {
        let text = "+++\nversion = 1\nnote = \"\"\"\na\nb\n\"\"\"\n+++\n";
        assert_eq!(parse(text).0.line_count, 7);
    }

    #[test]
    fn crlf_lines_count_once() {
        assert_eq!(parse("+++\r\nversion = 1\r\n+++\r\n").0.line_count, 3);
    }

    #[test]
    fn bom_does_not_count() {
        assert_eq!(parse("\u{feff}+++\nversion = 1\n+++\n").0.line_count, 3);
    }
}

mod raw {
    use super::*;

    #[test]
    fn comments_blank_lines_and_spacing_are_kept() {
        let toml = "# Excuse file\n\nversion   =   1  \n\n  # indented comment\nformat=\"lcov\" # trailing\n";
        assert_eq!(parse(&block(toml)).0.raw, toml);
    }

    #[test]
    fn unknown_keys_are_kept() {
        let toml = "version = 1\nfoo = \"bar\"\n\n[section]\nkey = 1\n";
        assert_eq!(parse(&block(toml)).0.raw, toml);
    }

    #[test]
    fn crlf_is_written_as_lf() {
        let (frontmatter, body) = parse("+++\r\nversion = 1\r\n# c\r\n+++\r\nbody\r\n");
        assert_eq!(frontmatter.raw, "version = 1\n# c\n");
        assert_eq!(body, "body\r\n");
    }

    #[test]
    fn mixed_line_endings() {
        let (frontmatter, _) = parse("+++\r\nversion = 1\n# c\r\n+++\n");
        assert_eq!(frontmatter.raw, "version = 1\n# c\n");
    }

    #[test]
    fn crlf_inside_a_multi_line_string_is_written_as_lf() {
        let (frontmatter, _) =
            parse("+++\r\nversion = 1\r\nnote = \"\"\"\r\na\r\n\"\"\"\r\n+++\r\n");
        assert_eq!(frontmatter.raw, "version = 1\nnote = \"\"\"\na\n\"\"\"\n");
    }

    #[test]
    fn unicode_is_kept() {
        let toml = "version = 1\n# café 日本語 😀\nreport = \"cover/café.info\"\n";
        assert_eq!(parse(&block(toml)).0.raw, toml);
    }
}

mod delimiter_inside_strings {
    use super::*;

    #[test]
    fn delimiter_line_inside_a_multi_line_basic_string() {
        let toml = "version = 1\nnote = \"\"\"\nfirst\n+++\nlast\n\"\"\"\n";
        let text = format!("{}body\n", block(toml));
        let (frontmatter, body) = parse(&text);
        assert_eq!(frontmatter.raw, toml);
        assert_eq!(frontmatter.unknown_keys, ["note"]);
        assert_eq!(body, "body\n");
    }

    #[test]
    fn delimiter_line_inside_a_multi_line_literal_string() {
        let toml = "version = 1\nnote = '''\nfirst\n+++\nlast\n'''\n";
        let text = format!("{}body\n", block(toml));
        let (frontmatter, body) = parse(&text);
        assert_eq!(frontmatter.raw, toml);
        assert_eq!(body, "body\n");
    }

    #[test]
    fn delimiter_line_right_after_the_opening_quotes() {
        let toml = "version = 1\nnote = \"\"\"\n+++\n\"\"\"\n";
        assert_eq!(parse(&block(toml)).0.raw, toml);
    }

    #[test]
    fn several_delimiter_lines_inside_a_string() {
        let toml = "version = 1\nnote = '''\n+++\n+++\n+++\n'''\n";
        assert_eq!(parse(&block(toml)).0.raw, toml);
    }

    #[test]
    fn escaped_quotes_do_not_end_a_multi_line_basic_string() {
        let toml = "version = 1\nnote = \"\"\"\na \\\"\"\"\n+++\n\"\"\"\n";
        assert_eq!(parse(&block(toml)).0.raw, toml);
    }

    #[test]
    fn quotes_of_the_other_kind_do_not_end_a_multi_line_string() {
        let toml = "version = 1\nnote = '''\n\"\"\"\n+++\n'''\n";
        assert_eq!(parse(&block(toml)).0.raw, toml);

        let toml = "version = 1\nnote = \"\"\"\n'''\n+++\n\"\"\"\n";
        assert_eq!(parse(&block(toml)).0.raw, toml);
    }

    #[test]
    fn quotes_in_a_comment_do_not_open_a_string() {
        let text = "+++\nversion = 1\n# \"\"\" not a string\n+++\nbody\n";
        let (frontmatter, body) = parse(text);
        assert_eq!(frontmatter.raw, "version = 1\n# \"\"\" not a string\n");
        assert_eq!(body, "body\n");
    }

    #[test]
    fn delimiter_after_a_closed_multi_line_string_closes() {
        let text = "+++\nversion = 1\nnote = \"\"\"\na\n\"\"\"\n+++\nx\n+++\n";
        let (frontmatter, body) = parse(text);
        assert_eq!(frontmatter.raw, "version = 1\nnote = \"\"\"\na\n\"\"\"\n");
        assert_eq!(body, "x\n+++\n");
    }

    #[test]
    fn unterminated_multi_line_string_leaves_the_block_unclosed() {
        assert_unclosed("+++\nversion = 1\nnote = \"\"\"\na\n+++\nlib/a.ex:3 a1b2c3d4e5f6 r\n");
        assert_unclosed("+++\nversion = 1\nnote = '''\na\n+++\nlib/a.ex:3 a1b2c3d4e5f6 r\n");
    }

    #[test]
    fn unterminated_single_line_string_does_not_hide_the_delimiter() {
        assert_invalid_toml("version = 1\nnote = \"abc\n");
        assert_invalid_toml("version = 1\nnote = 'abc\n");
    }
}

mod config_values {
    use super::*;

    #[test]
    fn defaults() {
        assert_eq!(
            config("version = 1\n"),
            Config {
                version: 1,
                format: None,
                report: None,
                coverage_command: None,
                max_coverage_problems_shown: 100,
                max_entry_problems_shown: 5,
            }
        );
    }

    #[test]
    fn default_constants() {
        assert_eq!(SUPPORTED_VERSION, 2);
        assert_eq!(DEFAULT_MAX_COVERAGE_PROBLEMS_SHOWN, 100);
        assert_eq!(DEFAULT_MAX_ENTRY_PROBLEMS_SHOWN, 5);
    }

    #[test]
    fn every_key() {
        let toml = "version = 1\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\ncoverage_command = \"mix coveralls.lcov\"\nmax_coverage_problems_shown = 20\nmax_entry_problems_shown = 7\n";
        assert_eq!(
            config(toml),
            Config {
                version: 1,
                format: Some(CoverageFormat::Lcov),
                report: Some("cover/lcov.info".to_string()),
                coverage_command: Some("mix coveralls.lcov".to_string()),
                max_coverage_problems_shown: 20,
                max_entry_problems_shown: 7,
            }
        );
    }

    #[test]
    fn key_order_does_not_matter() {
        let toml = "max_entry_problems_shown = 7\nreport = \"r\"\nversion = 1\nformat = \"lcov\"\n";
        let config = config(toml);
        assert_eq!(config.version, 1);
        assert_eq!(config.format, Some(CoverageFormat::Lcov));
        assert_eq!(config.report.as_deref(), Some("r"));
        assert_eq!(config.max_entry_problems_shown, 7);
    }

    #[test]
    fn format_without_report_and_report_without_format() {
        let only_format = config("version = 1\nformat = \"lcov\"\n");
        assert_eq!(only_format.format, Some(CoverageFormat::Lcov));
        assert_eq!(only_format.report, None);

        let only_report = config("version = 1\nreport = \"cover/lcov.info\"\n");
        assert_eq!(only_report.format, None);
        assert_eq!(only_report.report.as_deref(), Some("cover/lcov.info"));
    }

    #[test]
    fn registered_format_names() {
        assert_eq!(
            config("version = 1\nformat = \"lcov\"\n").format,
            Some(CoverageFormat::Lcov)
        );
        assert_eq!(
            config("version = 1\nformat = 'lcov'\n").format,
            Some(CoverageFormat::Lcov)
        );
    }

    #[test]
    fn report_path_is_kept_as_written() {
        let toml = "version = 1\nreport = \"../my cover/café.info\"\n";
        assert_eq!(
            config(toml).report.as_deref(),
            Some("../my cover/café.info")
        );

        let toml = "version = 1\nreport = 'C:\\cover\\lcov.info'\n";
        assert_eq!(config(toml).report.as_deref(), Some("C:\\cover\\lcov.info"));
    }

    #[test]
    fn coverage_command_is_kept_as_written() {
        for (toml, expected) in [
            (
                "coverage_command = \"cd .. && mix coveralls.lcov\"\n",
                "cd .. && mix coveralls.lcov",
            ),
            (
                "coverage_command = \"(cd .. && mix coveralls.lcov)\"\n",
                "(cd .. && mix coveralls.lcov)",
            ),
            (
                "coverage_command = 'cargo llvm-cov --lcov --output-path \"my cover/lcov.info\"'\n",
                "cargo llvm-cov --lcov --output-path \"my cover/lcov.info\"",
            ),
            (
                "coverage_command = \"echo 'it''s' \\\\ $HOME\"\n",
                "echo 'it''s' \\ $HOME",
            ),
            ("coverage_command = \"  npm test  \"\n", "  npm test  "),
            ("coverage_command = \" \"\n", " "),
            ("coverage_command = \"tést ✓\"\n", "tést ✓"),
            (
                "coverage_command = \"\"\"\nmix test\nmix coveralls.lcov\"\"\"\n",
                "mix test\nmix coveralls.lcov",
            ),
            ("coverage_command = \"a\\tb\\u0001c\"\n", "a\tb\u{1}c"),
        ] {
            let toml = format!("version = 1\n{toml}");
            assert_eq!(
                config(&toml).coverage_command.as_deref(),
                Some(expected),
                "{toml:?}"
            );
        }
    }

    #[test]
    fn coverage_command_without_the_report() {
        let config = config("version = 1\ncoverage_command = \"make cover\"\n");
        assert_eq!(config.coverage_command.as_deref(), Some("make cover"));
        assert_eq!(config.format, None);
        assert_eq!(config.report, None);
    }

    #[test]
    fn limits_of_zero() {
        let toml = "version = 1\nmax_coverage_problems_shown = 0\nmax_entry_problems_shown = 0\n";
        let config = config(toml);
        assert_eq!(config.max_coverage_problems_shown, 0);
        assert_eq!(config.max_entry_problems_shown, 0);
    }

    #[test]
    fn largest_limits() {
        let toml = "version = 1\nmax_coverage_problems_shown = 4294967295\n";
        assert_eq!(config(toml).max_coverage_problems_shown, u32::MAX);
    }

    #[test]
    fn both_versions() {
        assert_eq!(config("version = 1\n").version, 1);
        assert_eq!(config("version = 2\n").version, 2);
    }

    #[test]
    fn version_written_in_other_integer_forms() {
        assert_eq!(config("version = +1\n").version, 1);
        assert_eq!(config("version = 0x1\n").version, 1);
        assert_eq!(config("version = +2\n").version, 2);
        assert_eq!(config("version = 0b10\n").version, 2);
    }

    #[test]
    fn quoted_keys() {
        assert_eq!(config("\"version\" = 1\n").version, 1);
        assert_eq!(
            config("'version' = 1\n\"format\" = \"lcov\"\n").format,
            Some(CoverageFormat::Lcov)
        );
    }
}

mod version_errors {
    use super::*;

    #[test]
    fn missing_version() {
        assert_missing_version("format = \"lcov\"\n");
        assert_missing_version("Version = 1\n");
        assert_missing_version("[section]\nversion = 1\n");
    }

    #[test]
    fn zero_and_negative_versions() {
        assert_invalid_version("version = 0\n");
        assert_invalid_version("version = -1\n");
        assert_invalid_version("version = -9223372036854775808\n");
    }

    #[test]
    fn version_of_another_type() {
        assert_invalid_version("version = \"1\"\n");
        assert_invalid_version("version = 1.0\n");
        assert_invalid_version("version = true\n");
        assert_invalid_version("version = [1]\n");
        assert_invalid_version("version = { major = 1 }\n");
        assert_invalid_version("version = 2026-11-12\n");
        assert_invalid_version("[version]\nmajor = 1\n");
        assert_invalid_version("version.major = 1\n");
    }

    #[test]
    fn newer_version() {
        assert_unsupported_version("version = 3\n", 3);
        assert_unsupported_version("version = 999\n", 999);
        assert_unsupported_version("version = 4294967296\n", 4294967296);
        assert_unsupported_version("version = 9223372036854775807\n", i64::MAX);
    }

    #[test]
    fn newer_version_is_reported_before_invalid_values() {
        assert_unsupported_version("version = 3\nmax_entry_problems_shown = \"x\"\n", 3);
        assert_unsupported_version("report = 3\nversion = 3\n", 3);
    }

    #[test]
    fn invalid_version_is_reported_before_invalid_values() {
        assert_invalid_version("version = 0\nreport = 3\n");
        assert_missing_version("report = 3\n");
    }
}

mod value_errors {
    use super::*;

    #[test]
    fn format_of_another_type() {
        assert_invalid_value("version = 1\nformat = 3\n", "format");
        assert_invalid_value("version = 1\nformat = true\n", "format");
        assert_invalid_value("version = 1\nformat = [\"lcov\"]\n", "format");
        assert_invalid_value("version = 1\n[format]\nname = \"lcov\"\n", "format");
    }

    #[test]
    fn report_of_another_type() {
        assert_invalid_value("version = 1\nreport = 3\n", "report");
        assert_invalid_value("version = 1\nreport = [\"a\", \"b\"]\n", "report");
    }

    #[test]
    fn empty_format() {
        assert_unknown_format("version = 1\nformat = \"\"\n", "");
        assert_unknown_format("version = 1\nformat = ''\n", "");
    }

    #[test]
    fn unknown_format() {
        assert_unknown_format("version = 1\nformat = \"nope\"\n", "nope");
        assert_unknown_format("version = 1\nformat = \"json\"\n", "json");
    }

    #[test]
    fn formats_without_a_parser_are_unknown() {
        assert_unknown_format("version = 1\nformat = \"cobertura\"\n", "cobertura");
    }

    #[test]
    fn unknown_format_message_lists_the_supported_formats() {
        assert_eq!(
            FrontmatterError::UnknownFormat("nope".to_string()).to_string(),
            "unknown coverage format \"nope\" in the frontmatter, supported formats: lcov"
        );
        assert_eq!(
            FrontmatterError::UnknownFormat(String::new()).to_string(),
            "unknown coverage format \"\" in the frontmatter, supported formats: lcov"
        );
    }

    #[test]
    fn format_names_are_case_sensitive_and_not_trimmed() {
        assert_unknown_format("version = 1\nformat = \"LCOV\"\n", "LCOV");
        assert_unknown_format("version = 1\nformat = \"Lcov\"\n", "Lcov");
        assert_unknown_format("version = 1\nformat = \" lcov\"\n", " lcov");
        assert_unknown_format("version = 1\nformat = \"lcov \"\n", "lcov ");
    }

    #[test]
    fn unknown_format_is_reported_after_the_version() {
        assert_unsupported_version("version = 3\nformat = \"nope\"\n", 3);
        assert_invalid_version("version = 0\nformat = \"nope\"\n");
        assert_missing_version("format = \"nope\"\n");
    }

    #[test]
    fn empty_report() {
        assert_invalid_value("version = 1\nreport = \"\"\n", "report");
        assert_invalid_value("version = 1\nreport = ''\n", "report");
    }

    #[test]
    fn coverage_command_of_another_type() {
        for toml in [
            "coverage_command = 3\n",
            "coverage_command = true\n",
            "coverage_command = [\"mix\", \"coveralls.lcov\"]\n",
            "coverage_command = []\n",
            "[coverage_command]\nrun = \"mix coveralls.lcov\"\n",
            "coverage_command.run = \"mix coveralls.lcov\"\n",
        ] {
            assert_invalid_value(&format!("version = 1\n{toml}"), "coverage_command");
        }
    }

    #[test]
    fn empty_coverage_command() {
        assert_invalid_value("version = 1\ncoverage_command = \"\"\n", "coverage_command");
        assert_invalid_value("version = 1\ncoverage_command = ''\n", "coverage_command");
        assert_invalid_value(
            "version = 1\ncoverage_command = \"\"\"\"\"\"\n",
            "coverage_command",
        );
    }

    #[test]
    fn coverage_command_holding_a_nul_character() {
        for toml in [
            "coverage_command = \"true \\u0000\"\n",
            "coverage_command = \"\\u0000\"\n",
            "coverage_command = \"mix test\\u0000; mix coveralls.lcov\"\n",
        ] {
            assert_invalid_value(&format!("version = 1\n{toml}"), "coverage_command");
        }
    }

    #[test]
    fn invalid_coverage_command_is_reported_after_the_version() {
        assert_unsupported_version("version = 3\ncoverage_command = \"\"\n", 3);
        assert_invalid_version("version = 0\ncoverage_command = 3\n");
        assert_missing_version("coverage_command = \"\"\n");
    }

    #[test]
    fn limit_of_another_type() {
        assert_invalid_value(
            "version = 1\nmax_coverage_problems_shown = \"100\"\n",
            "max_coverage_problems_shown",
        );
        assert_invalid_value(
            "version = 1\nmax_coverage_problems_shown = 1.5\n",
            "max_coverage_problems_shown",
        );
        assert_invalid_value(
            "version = 1\nmax_entry_problems_shown = true\n",
            "max_entry_problems_shown",
        );
        assert_invalid_value(
            "version = 1\nmax_entry_problems_shown = \"x\"\n",
            "max_entry_problems_shown",
        );
    }

    #[test]
    fn negative_limit() {
        assert_invalid_value(
            "version = 1\nmax_coverage_problems_shown = -1\n",
            "max_coverage_problems_shown",
        );
        assert_invalid_value(
            "version = 1\nmax_entry_problems_shown = -5\n",
            "max_entry_problems_shown",
        );
    }

    #[test]
    fn limit_too_large() {
        assert_invalid_value(
            "version = 1\nmax_entry_problems_shown = 4294967296\n",
            "max_entry_problems_shown",
        );
    }
}

mod toml_errors {
    use super::*;

    #[test]
    fn syntax_errors() {
        assert_invalid_toml("version = \n");
        assert_invalid_toml("version 1\n");
        assert_invalid_toml("version = 1 format = \"lcov\"\n");
        assert_invalid_toml("= 1\n");
        assert_invalid_toml("version = 1\nnot toml at all\n");
    }

    #[test]
    fn duplicate_key() {
        assert_invalid_toml("version = 1\nversion = 1\n");
        assert_invalid_toml("version = 1\nformat = \"a\"\nformat = \"b\"\n");
    }

    #[test]
    fn entry_line_inside_the_block() {
        assert_invalid_toml("version = 1\nlib/a.ex:3 a1b2c3d4e5f6 Some reason\n");
    }

    #[test]
    fn delimiter_used_as_a_key() {
        assert_invalid_toml("version = 1\n+++ = 1\n");
    }

    #[test]
    fn lone_carriage_return_is_not_a_line_ending() {
        assert_invalid_toml("version = 1\r# comment\n");
        assert_invalid_toml("version = 1\rformat = \"lcov\"\n");
    }

    #[test]
    fn delimiter_inside_an_unfinished_array_closes_the_block() {
        let err = error("+++\nversion = 1\nitems = [\n+++\n]\n");
        assert!(matches!(err, FrontmatterError::InvalidToml(_)), "{err:?}");
    }

    #[test]
    fn toml_error_is_reported_before_the_version() {
        assert_invalid_toml("version = 2\nformat = \n");
        assert_invalid_toml("format = \n");
    }
}

mod unknown_key_names {
    use super::*;

    #[test]
    fn no_unknown_keys() {
        assert!(unknown_keys("version = 1\n").is_empty());
        let toml = "version = 1\nformat = \"lcov\"\nreport = \"r\"\ncoverage_command = \"c\"\nmax_coverage_problems_shown = 1\nmax_entry_problems_shown = 1\n";
        assert!(unknown_keys(toml).is_empty());
    }

    #[test]
    fn unknown_key() {
        assert_eq!(unknown_keys("version = 1\nfoo = \"bar\"\n"), ["foo"]);
    }

    #[test]
    fn unknown_keys_are_in_file_order() {
        assert_eq!(
            unknown_keys("zeta = 1\nversion = 1\nalpha = 2\nmid = 3\n"),
            ["zeta", "alpha", "mid"]
        );
    }

    #[test]
    fn unknown_keys_do_not_change_the_config() {
        assert_eq!(config("version = 1\nfoo = 1\n"), config("version = 1\n"));
    }

    #[test]
    fn key_names_are_case_sensitive() {
        assert_eq!(unknown_keys("version = 1\nFormat = \"lcov\"\n"), ["Format"]);
        assert_eq!(config("version = 1\nFormat = \"lcov\"\n").format, None);
    }

    #[test]
    fn similar_key_names() {
        assert_eq!(
            unknown_keys("version = 1\nmax_entry_problem_shown = 1\nreports = \"r\"\n"),
            ["max_entry_problem_shown", "reports"]
        );
        assert_eq!(
            unknown_keys(
                "version = 1\ncoverage-command = \"c\"\ncoverage_commands = \"c\"\ncommand = \"c\"\n"
            ),
            ["coverage-command", "coverage_commands", "command"]
        );
        assert_eq!(
            config("version = 1\ncoverage-command = \"c\"\n").coverage_command,
            None
        );
    }

    #[test]
    fn table_counts_once() {
        assert_eq!(
            unknown_keys("version = 1\n[section]\na = 1\nb = 2\n"),
            ["section"]
        );
    }

    #[test]
    fn nested_tables_count_once() {
        assert_eq!(
            unknown_keys("version = 1\n[section]\na = 1\n[section.sub]\nb = 2\n[other]\nc = 3\n"),
            ["section", "other"]
        );
    }

    #[test]
    fn dotted_key_counts_once() {
        assert_eq!(unknown_keys("version = 1\na.b = 1\na.c = 2\n"), ["a"]);
    }

    #[test]
    fn array_of_tables_counts_once() {
        assert_eq!(
            unknown_keys("version = 1\n[[items]]\na = 1\n[[items]]\na = 2\n"),
            ["items"]
        );
    }

    #[test]
    fn known_key_names_inside_a_table_are_not_known_keys() {
        assert_eq!(
            unknown_keys("version = 1\n[section]\nformat = \"lcov\"\n"),
            ["section"]
        );
        assert_eq!(
            config("version = 1\n[section]\nformat = \"lcov\"\n").format,
            None
        );
    }

    #[test]
    fn quoted_and_unicode_key_names() {
        assert_eq!(
            unknown_keys("version = 1\n\"my key\" = 1\n\"clé\" = 2\n"),
            ["my key", "clé"]
        );
    }
}

mod formatting {
    use super::*;

    #[test]
    fn minimal_frontmatter() {
        let (frontmatter, _) = parse("+++\nversion = 2\n+++\n");
        assert_eq!(format_frontmatter(&frontmatter), "+++\nversion = 2\n+++\n");
    }

    #[test]
    fn block_is_written_as_read() {
        let text = "+++\n# Excuse file\n\nversion   =   2  \nfoo = '''\n+++\n'''\n+++\n";
        let (frontmatter, _) = parse(text);
        assert_eq!(format_frontmatter(&frontmatter), text);
    }

    #[test]
    fn body_is_not_written() {
        let (frontmatter, _) = parse("+++\nversion = 2\n+++\nlib/a.ex:3 a1b2c3d4e5f6 r\n");
        assert_eq!(format_frontmatter(&frontmatter), "+++\nversion = 2\n+++\n");
    }

    #[test]
    fn delimiters_and_line_endings_are_normalized() {
        let (frontmatter, _) = parse("\u{feff}+++ \t\r\nversion = 2\r\n+++  ");
        assert_eq!(format_frontmatter(&frontmatter), "+++\nversion = 2\n+++\n");
    }

    #[test]
    fn written_frontmatter_parses_back() {
        let text = "+++\r\n# c\r\nversion = 2\r\nfoo = 1\r\nformat = \"lcov\"\r\n+++\r\nbody\r\n";
        let (frontmatter, _) = parse(text);
        let written = format_frontmatter(&frontmatter);
        let (reparsed, body) = parse(&written);
        assert_eq!(reparsed, frontmatter);
        assert_eq!(body, "");
    }
}

mod version_written {
    use super::*;

    // The TOML block written for a frontmatter read with this block.
    fn written(toml: &str) -> String {
        let text = format_frontmatter(&parse(&block(toml)).0);
        text.strip_prefix("+++\n")
            .and_then(|text| text.strip_suffix("+++\n"))
            .unwrap_or_else(|| panic!("expected two delimiters, got {text:?}"))
            .to_string()
    }

    #[test]
    fn version_1_becomes_2() {
        assert_eq!(written("version = 1\n"), "version = 2\n");
    }

    #[test]
    fn rest_of_the_line_is_kept() {
        assert_eq!(written("version=1\n"), "version=2\n");
        assert_eq!(
            written("  version \t =   1  # version = 1\n"),
            "  version \t =   2  # version = 1\n"
        );
    }

    #[test]
    fn rest_of_the_block_is_kept() {
        assert_eq!(
            written(
                "# version = 1\n\nformat=\"lcov\" # c\nmax_entry_problems_shown = 1\nversion = 1\nreport = \"1\"\n"
            ),
            "# version = 1\n\nformat=\"lcov\" # c\nmax_entry_problems_shown = 1\nversion = 2\nreport = \"1\"\n"
        );
    }

    #[test]
    fn other_forms_of_the_integer() {
        for one in ["+1", "0x1", "0x01", "0o1", "0b1", "0b0_1"] {
            assert_eq!(
                written(&format!("version = {one} # c\n")),
                "version = 2 # c\n",
                "{one:?}"
            );
        }
    }

    #[test]
    fn quoted_keys() {
        assert_eq!(written("\"version\" = 1\n"), "\"version\" = 2\n");
        assert_eq!(written("'version' = 1\n"), "'version' = 2\n");
        assert_eq!(
            written("\"\\u0076ersion\" = 1\n"),
            "\"\\u0076ersion\" = 2\n"
        );
    }

    #[test]
    fn version_in_a_string_is_not_the_version() {
        assert_eq!(
            written("note = \"\"\"\nversion = 1\n\"\"\"\nversion = 1\n"),
            "note = \"\"\"\nversion = 1\n\"\"\"\nversion = 2\n"
        );
        assert_eq!(
            written("version = 1\nnote = '''\nversion = 1\n'''\n"),
            "version = 2\nnote = '''\nversion = 1\n'''\n"
        );
    }

    #[test]
    fn version_of_a_table_is_not_the_version() {
        assert_eq!(
            written(
                "tool = { version = 1 }\nother.version = 1\nversion = 1\n\n[section]\nversion = 1\n"
            ),
            "tool = { version = 1 }\nother.version = 1\nversion = 2\n\n[section]\nversion = 1\n"
        );
    }

    #[test]
    fn non_ascii_text_before_the_version() {
        assert_eq!(
            written("# café 日本語 😀\nversion = 1\n"),
            "# café 日本語 😀\nversion = 2\n"
        );
    }

    #[test]
    fn crlf_block_with_a_bom() {
        let (frontmatter, _) = parse("\u{feff}+++\r\n# c\r\nfoo = 1\r\nversion = 1\r\n+++\r\n");
        assert_eq!(
            format_frontmatter(&frontmatter),
            "+++\n# c\nfoo = 1\nversion = 2\n+++\n"
        );
    }

    #[test]
    fn version_2_is_written_as_read() {
        for toml in ["version = 2\n", "version = 0x2 # c\n", "version=+2\n"] {
            assert_eq!(written(toml), toml);
        }
    }

    #[test]
    fn writing_does_not_change_what_was_read() {
        let (frontmatter, _) = parse(&block("version = 1\n"));
        let _ = format_frontmatter(&frontmatter);
        assert_eq!(frontmatter.raw, "version = 1\n");
        assert_eq!(frontmatter.config.version, 1);
    }

    #[test]
    fn written_version_is_the_only_change_when_read_again() {
        let (before, _) = parse(&block("version = 1\nformat = \"lcov\"\nfoo = 1\n"));
        let (after, _) = parse(&format_frontmatter(&before));
        assert_eq!(
            after.config,
            Config {
                version: 2,
                ..before.config.clone()
            }
        );
        assert_eq!(after.unknown_keys, before.unknown_keys);
        assert_eq!(after.line_count, before.line_count);
    }
}
