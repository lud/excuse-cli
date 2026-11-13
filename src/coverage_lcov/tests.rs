use super::*;

const HIT: bool = true;
const NOT_HIT: bool = false;

fn escaped(bytes: &[u8]) -> String {
    bytes.escape_ascii().to_string()
}

fn file(path: &str, lines: &[(u32, bool)]) -> ReportFile {
    ReportFile {
        path: path.to_string(),
        lines: lines.to_vec(),
    }
}

fn assert_files(bytes: &[u8], expected: &[ReportFile]) {
    match parse_lcov(bytes) {
        Ok(files) => assert_eq!(files, expected, "files of b\"{}\"", escaped(bytes)),
        Err(err) => panic!("parsing b\"{}\" failed: {err:?}", escaped(bytes)),
    }
}

fn assert_error(bytes: &[u8], expected: LcovError) {
    match parse_lcov(bytes) {
        Err(err) => assert_eq!(err, expected, "error of b\"{}\"", escaped(bytes)),
        Ok(files) => panic!(
            "expected b\"{}\" to fail with {expected:?}, got {files:?}",
            escaped(bytes)
        ),
    }
}

mod sections {
    use super::*;

    #[test]
    fn one_section() {
        assert_files(
            b"SF:lib/a.ex\nDA:3,2\nDA:4,0\nend_of_record\n",
            &[file("lib/a.ex", &[(3, HIT), (4, NOT_HIT)])],
        );
    }

    #[test]
    fn sections_are_returned_in_report_order() {
        assert_files(
            b"SF:lib/b.ex\nDA:1,1\nend_of_record\nSF:lib/a.ex\nDA:2,0\nend_of_record\n",
            &[
                file("lib/b.ex", &[(1, HIT)]),
                file("lib/a.ex", &[(2, NOT_HIT)]),
            ],
        );
    }

    #[test]
    fn lines_are_returned_in_report_order() {
        assert_files(
            b"SF:lib/a.ex\nDA:30,1\nDA:4,0\nDA:10,1\nend_of_record\n",
            &[file("lib/a.ex", &[(30, HIT), (4, NOT_HIT), (10, HIT)])],
        );
    }

    #[test]
    fn section_without_lines_is_returned_empty() {
        assert_files(b"SF:lib/a.ex\nend_of_record\n", &[file("lib/a.ex", &[])]);
        assert_files(
            b"SF:lib/a.ex\nLF:0\nLH:0\nend_of_record\nSF:lib/b.ex\nDA:1,1\nend_of_record\n",
            &[file("lib/a.ex", &[]), file("lib/b.ex", &[(1, HIT)])],
        );
    }

    #[test]
    fn file_listed_in_several_sections_is_returned_once_per_section() {
        assert_files(
            b"SF:lib/a.ex\nDA:1,0\nend_of_record\nSF:lib/b.ex\nDA:1,1\nend_of_record\nSF:lib/a.ex\nDA:1,5\nDA:2,0\nend_of_record\n",
            &[
                file("lib/a.ex", &[(1, NOT_HIT)]),
                file("lib/b.ex", &[(1, HIT)]),
                file("lib/a.ex", &[(1, HIT), (2, NOT_HIT)]),
            ],
        );
    }

    #[test]
    fn line_listed_several_times_is_returned_each_time() {
        assert_files(
            b"SF:lib/a.ex\nDA:3,0\nDA:3,4\nDA:3,0\nend_of_record\n",
            &[file("lib/a.ex", &[(3, NOT_HIT), (3, HIT), (3, NOT_HIT)])],
        );
    }

    #[test]
    fn empty_report_has_no_files() {
        assert_files(b"", &[]);
    }

    #[test]
    fn report_of_blank_lines_has_no_files() {
        assert_files(b"\n", &[]);
        assert_files(b"\n\n  \n\t\n\r\n", &[]);
    }

    #[test]
    fn report_of_skipped_records_has_no_files() {
        assert_files(b"TN:\nTN:unit\n", &[]);
    }
}

mod hit_counts {
    use super::*;

    fn assert_hit(count: &str, expected: bool) {
        let report = format!("SF:lib/a.ex\nDA:7,{count}\nend_of_record\n");
        assert_files(report.as_bytes(), &[file("lib/a.ex", &[(7, expected)])]);
    }

    #[test]
    fn zero_is_not_hit() {
        assert_hit("0", NOT_HIT);
    }

    #[test]
    fn any_other_count_is_hit() {
        assert_hit("1", HIT);
        assert_hit("2", HIT);
        assert_hit("20011", HIT);
    }

    #[test]
    fn zero_with_leading_zeros_is_not_hit() {
        assert_hit("00", NOT_HIT);
        assert_hit("0000000000000000000000000000", NOT_HIT);
    }

    #[test]
    fn count_with_leading_zeros_is_hit() {
        assert_hit("01", HIT);
        assert_hit("0010", HIT);
    }

    #[test]
    fn count_ending_with_zero_is_hit() {
        assert_hit("10", HIT);
        assert_hit("100000", HIT);
    }

    #[test]
    fn count_larger_than_any_integer_type() {
        assert_hit("18446744073709551615", HIT);
        assert_hit("18446744073709551616", HIT);
        assert_hit("340282366920938463463374607431768211456", HIT);
        assert_hit(&"9".repeat(200), HIT);
        assert_hit(&format!("1{}", "0".repeat(200)), HIT);
    }

    #[test]
    fn checksum_after_the_count_is_ignored() {
        assert_hit("1,PF4Rz2r7RTliO9u6bZ7h6g", HIT);
        assert_hit("0,PF4Rz2r7RTliO9u6bZ7h6g", NOT_HIT);
        assert_hit("0,1", NOT_HIT);
        assert_hit("3,", HIT);
        assert_hit("3,a,b,c", HIT);
        assert_hit("0,with spaces: and colons", NOT_HIT);
    }

    #[test]
    fn checksum_that_is_not_utf8_is_ignored() {
        assert_files(
            b"SF:lib/a.ex\nDA:7,1,\xff\xfe\nend_of_record\n",
            &[file("lib/a.ex", &[(7, HIT)])],
        );
    }
}

mod line_numbers {
    use super::*;

    #[test]
    fn first_line() {
        assert_files(
            b"SF:lib/a.ex\nDA:1,1\nend_of_record\n",
            &[file("lib/a.ex", &[(1, HIT)])],
        );
    }

    #[test]
    fn largest_line_number() {
        assert_files(
            b"SF:lib/a.ex\nDA:4294967295,0\nend_of_record\n",
            &[file("lib/a.ex", &[(u32::MAX, NOT_HIT)])],
        );
    }

    #[test]
    fn leading_zeros_are_dropped() {
        assert_files(
            b"SF:lib/a.ex\nDA:007,1\nDA:00000000000000000004294967295,0\nend_of_record\n",
            &[file("lib/a.ex", &[(7, HIT), (u32::MAX, NOT_HIT)])],
        );
    }

    #[test]
    fn line_zero_is_an_error() {
        assert_error(
            b"SF:lib/a.ex\nDA:0,1\nend_of_record\n",
            LcovError::LineZero { line: 2 },
        );
        assert_error(
            b"SF:lib/a.ex\nDA:1,1\nDA:0,0\nend_of_record\n",
            LcovError::LineZero { line: 3 },
        );
        assert_error(
            b"SF:lib/a.ex\nDA:000,1\nend_of_record\n",
            LcovError::LineZero { line: 2 },
        );
    }

    #[test]
    fn line_number_past_u32_is_an_error() {
        assert_error(
            b"SF:lib/a.ex\nDA:4294967296,1\nend_of_record\n",
            LcovError::InvalidLineRecord { line: 2 },
        );
        assert_error(
            b"SF:lib/a.ex\nDA:99999999999999999999999999,1\nend_of_record\n",
            LcovError::InvalidLineRecord { line: 2 },
        );
    }
}

mod invalid_line_records {
    use super::*;

    fn assert_invalid(record: &[u8]) {
        let mut report = b"SF:lib/a.ex\nDA:1,1\n".to_vec();
        report.extend_from_slice(record);
        report.extend_from_slice(b"\nend_of_record\n");
        assert_error(&report, LcovError::InvalidLineRecord { line: 3 });
    }

    #[test]
    fn missing_fields() {
        assert_invalid(b"DA:");
        assert_invalid(b"DA:3");
        assert_invalid(b"DA:3,");
        assert_invalid(b"DA:,1");
        assert_invalid(b"DA:,");
        assert_invalid(b"DA:3,,abc");
    }

    #[test]
    fn line_number_that_is_not_a_number() {
        assert_invalid(b"DA:x,1");
        assert_invalid(b"DA:3x,1");
        assert_invalid(b"DA:0x10,1");
        assert_invalid(b"DA:3.0,1");
        assert_invalid(b"DA:1e3,1");
    }

    #[test]
    fn signed_line_number() {
        assert_invalid(b"DA:-3,1");
        assert_invalid(b"DA:+3,1");
        assert_invalid(b"DA:-0,1");
    }

    #[test]
    fn count_that_is_not_a_number() {
        assert_invalid(b"DA:3,x");
        assert_invalid(b"DA:3,1x");
        assert_invalid(b"DA:3,0x1");
        assert_invalid(b"DA:3,-");
        assert_invalid(b"DA:3,true");
    }

    #[test]
    fn signed_count() {
        assert_invalid(b"DA:3,-1");
        assert_invalid(b"DA:3,+1");
        assert_invalid(b"DA:3,-0");
    }

    #[test]
    fn count_with_a_decimal_part() {
        assert_invalid(b"DA:3,1.5");
        assert_invalid(b"DA:3,0.0");
        assert_invalid(b"DA:3,1e3");
    }

    #[test]
    fn spaces_inside_the_record() {
        assert_invalid(b"DA: 3,1");
        assert_invalid(b"DA:3 ,1");
        assert_invalid(b"DA:3, 1");
        assert_invalid(b"DA:3,1 ,abc");
        assert_invalid(b"DA:3\t,1");
    }

    #[test]
    fn digits_that_are_not_ascii() {
        assert_invalid("DA:٣,1".as_bytes());
        assert_invalid("DA:3,١".as_bytes());
    }

    #[test]
    fn bytes_that_are_not_utf8() {
        assert_invalid(b"DA:\xff,1");
        assert_invalid(b"DA:3,\xff");
    }

    #[test]
    fn other_separators() {
        assert_invalid(b"DA:3;1");
        assert_invalid(b"DA:3:1");
        assert_invalid(b"DA:3 1");
    }
}

mod paths {
    use super::*;

    fn assert_path(record: &[u8], expected: &str) {
        let mut report = record.to_vec();
        report.extend_from_slice(b"\nDA:1,1\nend_of_record\n");
        assert_files(&report, &[file(expected, &[(1, HIT)])]);
    }

    #[test]
    fn paths_are_returned_as_written() {
        assert_path(b"SF:lib/a.ex", "lib/a.ex");
        assert_path(b"SF:./lib/a.ex", "./lib/a.ex");
        assert_path(b"SF:lib/../lib/a.ex", "lib/../lib/a.ex");
        assert_path(b"SF:../other/a.ex", "../other/a.ex");
        assert_path(b"SF:lib//a.ex", "lib//a.ex");
        assert_path(b"SF:lib/a/", "lib/a/");
    }

    #[test]
    fn absolute_path() {
        assert_path(
            b"SF:/home/user/ark/lib/ark/opts.ex",
            "/home/user/ark/lib/ark/opts.ex",
        );
    }

    #[test]
    fn path_with_colons() {
        assert_path(b"SF:lib/a:b.ex", "lib/a:b.ex");
        assert_path(b"SF:C:\\project\\lib\\a.ex", "C:\\project\\lib\\a.ex");
        assert_path(b"SF:SF:a.ex", "SF:a.ex");
        assert_path(b"SF::", ":");
    }

    #[test]
    fn path_with_spaces_quotes_hash_and_commas() {
        assert_path(b"SF:docs/my file.ex", "docs/my file.ex");
        assert_path(b"SF:docs/\"quoted\".ex", "docs/\"quoted\".ex");
        assert_path(b"SF:docs/#1,2.ex", "docs/#1,2.ex");
        assert_path(b"SF:a\tb.ex", "a\tb.ex");
    }

    #[test]
    fn spaces_around_the_path_belong_to_it() {
        assert_path(b"SF: lib/a.ex", " lib/a.ex");
        assert_path(b"SF:lib/a.ex ", "lib/a.ex ");
        assert_path(b"SF:lib/a.ex\t", "lib/a.ex\t");
    }

    #[test]
    fn unicode_path() {
        assert_path("SF:lib/été/日本.ex".as_bytes(), "lib/été/日本.ex");
    }

    #[test]
    fn path_named_like_a_record() {
        assert_path(b"SF:end_of_record", "end_of_record");
        assert_path(b"SF:DA:1,1", "DA:1,1");
    }

    #[test]
    fn lone_carriage_return_stays_in_the_path() {
        assert_path(b"SF:lib/a\rb.ex", "lib/a\rb.ex");
    }

    #[test]
    fn empty_path_is_an_error() {
        assert_error(
            b"SF:\nDA:1,1\nend_of_record\n",
            LcovError::EmptySourcePath { line: 1 },
        );
        assert_error(
            b"SF:lib/a.ex\nend_of_record\nSF:\r\nend_of_record\n",
            LcovError::EmptySourcePath { line: 3 },
        );
        assert_error(b"SF:", LcovError::EmptySourcePath { line: 1 });
    }

    #[test]
    fn path_that_is_not_utf8_is_an_error() {
        assert_error(
            b"SF:lib/\xff.ex\nDA:1,1\nend_of_record\n",
            LcovError::SourcePathNotUtf8 { line: 1 },
        );
        assert_error(
            b"TN:\nSF:lib/caf\xe9.ex\nend_of_record\n",
            LcovError::SourcePathNotUtf8 { line: 2 },
        );
    }
}

mod skipped_lines {
    use super::*;

    #[test]
    fn records_of_other_kinds_are_skipped() {
        let report = b"TN:unit
SF:lib/a.ex
VER:1a2b3c
FN:3,run
FN:3,9,run
FNL:0,3,9
FNA:0,2,run
FNDA:2,run
FNF:1
FNH:1
BRDA:4,0,0,1
BRDA:4,0,1,-
BRDA:4,e0,2,0
BRF:3
BRH:1
MCDC:4,2,t,1,0,a
MCF:1
MCH:1
DA:3,2
DA:4,0
LF:2
LH:1
end_of_record
";
        assert_files(report, &[file("lib/a.ex", &[(3, HIT), (4, NOT_HIT)])]);
    }

    #[test]
    fn unknown_lines_are_skipped() {
        let report = b"# comment
SF:lib/a.ex
#DA:1,1
NEW:whatever
no colon at all
:
DA
DAX:2,1
da:3,1
sf:lib/b.ex
End_Of_Record
end_of_record_
end_of_recordx
DA:4,1
end_of_record
";
        assert_files(report, &[file("lib/a.ex", &[(4, HIT)])]);
    }

    #[test]
    fn skipped_lines_are_allowed_outside_sections() {
        assert_files(
            b"TN:\nLF:1\nSF:lib/a.ex\nDA:1,1\nend_of_record\nTN:\nLH:1\n# end\n",
            &[file("lib/a.ex", &[(1, HIT)])],
        );
    }

    #[test]
    fn skipped_lines_may_hold_any_bytes() {
        assert_files(
            b"TN:\xff\xfe\nSF:lib/a.ex\nFN:1,caf\xe9\n\x00\x01\x02\nDA:1,1\nend_of_record\n",
            &[file("lib/a.ex", &[(1, HIT)])],
        );
    }

    #[test]
    fn blank_lines_are_skipped() {
        assert_files(
            b"\n\nSF:lib/a.ex\n\nDA:1,1\n   \n\t\nDA:2,0\n\nend_of_record\n\n\n",
            &[file("lib/a.ex", &[(1, HIT), (2, NOT_HIT)])],
        );
    }
}

mod spacing_and_line_endings {
    use super::*;

    #[test]
    fn last_line_without_newline() {
        assert_files(
            b"SF:lib/a.ex\nDA:1,1\nend_of_record",
            &[file("lib/a.ex", &[(1, HIT)])],
        );
    }

    #[test]
    fn crlf_line_endings() {
        assert_files(
            b"TN:\r\nSF:lib/a.ex\r\nDA:1,1\r\nDA:2,0\r\nend_of_record\r\n",
            &[file("lib/a.ex", &[(1, HIT), (2, NOT_HIT)])],
        );
    }

    #[test]
    fn mixed_line_endings() {
        assert_files(
            b"SF:lib/a.ex\r\nDA:1,1\nDA:2,0\r\nend_of_record\nSF:lib/b.ex\nDA:3,1\r\nend_of_record\r\n",
            &[
                file("lib/a.ex", &[(1, HIT), (2, NOT_HIT)]),
                file("lib/b.ex", &[(3, HIT)]),
            ],
        );
    }

    #[test]
    fn crlf_on_a_last_line_without_newline() {
        assert_files(
            b"SF:lib/a.ex\r\nDA:1,1\r\nend_of_record\r",
            &[file("lib/a.ex", &[(1, HIT)])],
        );
    }

    #[test]
    fn leading_bom_is_skipped() {
        assert_files(
            b"\xEF\xBB\xBFSF:lib/a.ex\nDA:1,1\nend_of_record\n",
            &[file("lib/a.ex", &[(1, HIT)])],
        );
        assert_files(b"\xEF\xBB\xBF", &[]);
    }

    #[test]
    fn spaces_and_tabs_around_a_record_are_dropped() {
        assert_files(
            b"  SF:lib/a.ex\n\tDA:1,1\nDA:2,0  \n \t DA:3,1,sum \t \n  end_of_record\t\n",
            &[file("lib/a.ex", &[(1, HIT), (2, NOT_HIT), (3, HIT)])],
        );
    }

    #[test]
    fn indented_record_errors_are_reported() {
        assert_error(
            b"SF:lib/a.ex\n  DA:0,1\nend_of_record\n",
            LcovError::LineZero { line: 2 },
        );
        assert_error(
            b"  DA:1,1\n",
            LcovError::LineRecordOutsideSection { line: 1 },
        );
    }
}

mod structure_errors {
    use super::*;

    #[test]
    fn line_record_before_any_section() {
        assert_error(
            b"DA:1,1\nSF:lib/a.ex\nend_of_record\n",
            LcovError::LineRecordOutsideSection { line: 1 },
        );
        assert_error(
            b"TN:\n\nDA:1,1\n",
            LcovError::LineRecordOutsideSection { line: 3 },
        );
    }

    #[test]
    fn line_record_between_two_sections() {
        assert_error(
            b"SF:lib/a.ex\nDA:1,1\nend_of_record\nDA:2,1\nSF:lib/b.ex\nend_of_record\n",
            LcovError::LineRecordOutsideSection { line: 4 },
        );
    }

    #[test]
    fn line_record_after_the_last_section() {
        assert_error(
            b"SF:lib/a.ex\nDA:1,1\nend_of_record\nDA:2,1\n",
            LcovError::LineRecordOutsideSection { line: 4 },
        );
    }

    #[test]
    fn line_record_outside_a_section_is_reported_even_when_invalid() {
        assert_error(b"DA:x\n", LcovError::LineRecordOutsideSection { line: 1 });
        assert_error(b"DA:0,1\n", LcovError::LineRecordOutsideSection { line: 1 });
    }

    #[test]
    fn end_of_record_before_any_section() {
        assert_error(
            b"end_of_record\nSF:lib/a.ex\nend_of_record\n",
            LcovError::EndOutsideSection { line: 1 },
        );
    }

    #[test]
    fn end_of_record_twice() {
        assert_error(
            b"SF:lib/a.ex\nDA:1,1\nend_of_record\nend_of_record\n",
            LcovError::EndOutsideSection { line: 4 },
        );
    }

    #[test]
    fn section_opened_inside_a_section() {
        assert_error(
            b"SF:lib/a.ex\nDA:1,1\nSF:lib/b.ex\nDA:1,1\nend_of_record\n",
            LcovError::SectionInsideSection {
                line: 3,
                opened_at: 1,
            },
        );
        assert_error(
            b"TN:\nSF:lib/a.ex\nend_of_record\nTN:\nSF:lib/b.ex\nDA:1,1\n\nSF:lib/b.ex\n",
            LcovError::SectionInsideSection {
                line: 8,
                opened_at: 5,
            },
        );
    }

    #[test]
    fn section_inside_a_section_is_reported_even_when_its_path_is_invalid() {
        assert_error(
            b"SF:lib/a.ex\nSF:\n",
            LcovError::SectionInsideSection {
                line: 2,
                opened_at: 1,
            },
        );
    }

    #[test]
    fn section_still_open_at_the_end_of_the_report() {
        assert_error(
            b"SF:lib/a.ex\nDA:1,1\n",
            LcovError::UnclosedSection { opened_at: 1 },
        );
        assert_error(b"SF:lib/a.ex", LcovError::UnclosedSection { opened_at: 1 });
        assert_error(
            b"SF:lib/a.ex\nDA:1,1\nend_of_record\nTN:\nSF:lib/b.ex\nDA:1,1\nLF:1\n\n",
            LcovError::UnclosedSection { opened_at: 5 },
        );
    }

    #[test]
    fn report_cut_in_the_middle_of_end_of_record() {
        assert_error(
            b"SF:lib/a.ex\nDA:1,1\nend_of_rec",
            LcovError::UnclosedSection { opened_at: 1 },
        );
    }

    #[test]
    fn only_the_first_error_is_reported() {
        assert_error(
            b"SF:lib/a.ex\nDA:x,1\nDA:0,1\nSF:\n",
            LcovError::InvalidLineRecord { line: 2 },
        );
        assert_error(
            b"SF:lib/a.ex\nDA:0,1\nDA:x,1\n",
            LcovError::LineZero { line: 2 },
        );
        assert_error(
            b"SF:lib/a.ex\nDA:1,1\nend_of_record\nend_of_record\nDA:1,1\n",
            LcovError::EndOutsideSection { line: 4 },
        );
    }

    #[test]
    fn line_numbers_count_blank_skipped_and_crlf_lines() {
        assert_error(
            b"\xEF\xBB\xBF\r\nTN:\r\n\r\n# comment\r\nSF:lib/a.ex\r\nFN:1,run\r\n\r\nDA:0,1\r\n",
            LcovError::LineZero { line: 8 },
        );
    }

    #[test]
    fn lone_carriage_return_does_not_end_a_line() {
        assert_error(
            b"SF:lib/a.ex\nTN:\rTN:\nDA:0,1\n",
            LcovError::LineZero { line: 3 },
        );
    }
}

mod review_additions {
    use super::*;

    #[test]
    fn invalid_syntax_is_reported_before_line_zero() {
        assert_error(
            b"SF:lib/a.ex\nDA:0,x\nend_of_record\n",
            LcovError::InvalidLineRecord { line: 2 },
        );
        assert_error(
            b"SF:lib/a.ex\nDA:0\nend_of_record\n",
            LcovError::InvalidLineRecord { line: 2 },
        );
        assert_error(
            b"SF:lib/a.ex\nDA:0,-1\nend_of_record\n",
            LcovError::InvalidLineRecord { line: 2 },
        );
    }

    #[test]
    fn line_zero_with_a_checksum() {
        assert_error(
            b"SF:lib/a.ex\nDA:0,1,sum\nend_of_record\n",
            LcovError::LineZero { line: 2 },
        );
    }

    #[test]
    fn any_ascii_whitespace_around_a_record_is_dropped() {
        assert_files(
            b"\x0CSF:lib/a.ex\n\rDA:1,1\nDA:2,0\x0C\nDA:3,1\r\r\n\x0C end_of_record \x0C\r\r\n",
            &[file("lib/a.ex", &[(1, HIT), (2, NOT_HIT), (3, HIT)])],
        );
    }

    #[test]
    fn carriage_return_before_a_record_does_not_hide_its_errors() {
        assert_error(
            b"SF:lib/a.ex\nTN:\n\rDA:0,1\n",
            LcovError::LineZero { line: 3 },
        );
    }

    #[test]
    fn vertical_tab_is_not_whitespace() {
        assert_files(
            b"SF:lib/a.ex\n\x0BDA:0,1\nDA:1,1\nend_of_record\n",
            &[file("lib/a.ex", &[(1, HIT)])],
        );
        assert_error(
            b"SF:lib/a.ex\nDA:1,1\x0B\nend_of_record\n",
            LcovError::InvalidLineRecord { line: 2 },
        );
    }

    #[test]
    fn only_one_carriage_return_is_dropped_from_a_path() {
        assert_files(
            b"SF:lib/a.ex\r\r\nend_of_record\n",
            &[file("lib/a.ex\r", &[])],
        );
    }
}

mod real_reports {
    use super::*;

    // Excerpt of a report written by excoveralls 0.18.5 (`mix coveralls.lcov`),
    // with the project directory shortened.
    const EXCOVERALLS: &[u8] = b"TN:
SF:/home/user/ark/lib/ark/opts/error.ex
DA:26,103
DA:27,103
DA:31,78
DA:32,78
DA:36,53
DA:40,4
DA:44,11
DA:48,21
DA:49,21
DA:54,234
DA:57,18
DA:62,3
DA:66,252
end_of_record
TN:
SF:/home/user/ark/test/support/pg_repo.ex
LF:0
LH:0
end_of_record
TN:
SF:/home/user/ark/test/support/test_repos.ex
DA:3,3
DA:11,2
LF:2
LH:2
end_of_record
TN:
SF:/home/user/ark/dev/ark_readme.ex
DA:8,0
DA:9,0
DA:10,0
DA:12,0
LF:4
LH:0
end_of_record
TN:
SF:/home/user/ark/lib/ark/binary_search.ex
DA:41,0
DA:65,20011
DA:66,20011
DA:67,1
DA:68,4942
LF:5
LH:4
end_of_record
";

    #[test]
    fn excoveralls() {
        assert_files(
            EXCOVERALLS,
            &[
                file(
                    "/home/user/ark/lib/ark/opts/error.ex",
                    &[
                        (26, HIT),
                        (27, HIT),
                        (31, HIT),
                        (32, HIT),
                        (36, HIT),
                        (40, HIT),
                        (44, HIT),
                        (48, HIT),
                        (49, HIT),
                        (54, HIT),
                        (57, HIT),
                        (62, HIT),
                        (66, HIT),
                    ],
                ),
                file("/home/user/ark/test/support/pg_repo.ex", &[]),
                file(
                    "/home/user/ark/test/support/test_repos.ex",
                    &[(3, HIT), (11, HIT)],
                ),
                file(
                    "/home/user/ark/dev/ark_readme.ex",
                    &[(8, NOT_HIT), (9, NOT_HIT), (10, NOT_HIT), (12, NOT_HIT)],
                ),
                file(
                    "/home/user/ark/lib/ark/binary_search.ex",
                    &[(41, NOT_HIT), (65, HIT), (66, HIT), (67, HIT), (68, HIT)],
                ),
            ],
        );
    }

    #[test]
    fn very_long_report() {
        let mut report = Vec::new();
        for section in 1..=200u32 {
            report.extend_from_slice(format!("TN:\nSF:lib/file_{section}.ex\n").as_bytes());
            for line in 1..=1000u32 {
                report.extend_from_slice(format!("DA:{line},{}\n", line % 2).as_bytes());
            }
            report.extend_from_slice(b"LF:1000\nLH:500\nend_of_record\n");
        }

        let files = match parse_lcov(&report) {
            Ok(files) => files,
            Err(err) => panic!("parsing the long report failed: {err:?}"),
        };
        assert_eq!(files.len(), 200);
        assert_eq!(files[0].path, "lib/file_1.ex");
        assert_eq!(files[199].path, "lib/file_200.ex");
        for file in &files {
            assert_eq!(file.lines.len(), 1000);
            assert_eq!(file.lines[0], (1, HIT));
            assert_eq!(file.lines[1], (2, NOT_HIT));
            assert_eq!(file.lines[999], (1000, NOT_HIT));
        }
    }
}
