use super::*;
use crate::check::EntryRef;
use crate::exit_codes::Status;
use crate::show::{CodeLine, EntryCode, Pages, ShownEntry};
use std::num::NonZeroU32;

fn entry_ref(range: &str, line: u32, reason: &str) -> EntryRef {
    EntryRef {
        line,
        range: range.to_string(),
        path: "unused".to_string(),
        start: 0,
        end: 0,
        hash: "000000000000".to_string(),
        reason: reason.to_string(),
    }
}

fn shown(range: &str, line: u32, reason: &str, code: Option<EntryCode>) -> ShownEntry {
    ShownEntry {
        entry: entry_ref(range, line, reason),
        code,
    }
}

fn page(page: u32, per_page: u32) -> Pages {
    Pages::Page {
        page: NonZeroU32::new(page).expect("a page"),
        per_page: NonZeroU32::new(per_page).expect("a page size"),
    }
}

fn response(entries: Vec<ShownEntry>, matching: usize, pages: Pages) -> ShowResponse {
    ShowResponse {
        status: Status::Ok,
        excuse_file: "test-excuses.txt".to_string(),
        entries,
        matching,
        pages,
    }
}

fn code_line(number: u32, text: &str, excused: bool) -> CodeLine {
    CodeLine {
        number,
        text: text.to_string(),
        excused,
    }
}

// Lines `number` to `number + texts.len() - 1`; those of `excused` are excused.
fn code_lines(first: u32, texts: &[&str], excused: std::ops::RangeInclusive<u32>) -> Vec<CodeLine> {
    texts
        .iter()
        .zip(first..)
        .map(|(text, number)| code_line(number, text, excused.contains(&number)))
        .collect()
}

// One entry on a page of one, so the text is its block then `Page 1 of 1 (entry 1 of 1).`
fn alone(code: Option<EntryCode>) -> ShowResponse {
    response(
        vec![shown("lib/a.ex:10-12", 12, "a reason", code)],
        1,
        page(1, 5),
    )
}

const HEAD: &str = "lib/a.ex:10-12\n  line: 12\n  reason: a reason\n";
const LAST: &str = "\nPage 1 of 1 (entry 1 of 1).\n";

mod blocks {
    use super::*;

    #[test]
    fn the_example_of_the_spec() {
        let first = shown(
            "lib/a.ex:10-12",
            12,
            "Defensive clause for a state the supervisor never produces",
            Some(EntryCode::Stale(code_lines(
                7,
                &[
                    "  def handle(state) do",
                    "    case state do",
                    "      :ok -> :ok",
                    "      {:error, :corrupted} ->",
                    "        Logger.error(\"corrupted state\")",
                    "        raise \"corrupted\"",
                    "    end",
                    "  end",
                    "",
                ],
                10..=12,
            ))),
        );
        let second = shown(
            "lib/b.ex:4",
            13,
            "Debug helper",
            Some(EntryCode::MissingFile),
        );
        assert_eq!(
            render_show(&response(vec![first, second], 6, page(1, 2)), true),
            "\
lib/a.ex:10-12
  line: 12
  reason: Defensive clause for a state the supervisor never produces
  state: stale, the code changed since the entry was recorded

   7 |   def handle(state) do
   8 |     case state do
   9 |       :ok -> :ok
  10 >       {:error, :corrupted} ->
  11 >         Logger.error(\"corrupted state\")
  12 >         raise \"corrupted\"
  13 |     end
  14 |   end
  15 |

lib/b.ex:4
  line: 13
  reason: Debug helper
  state: missing_file, no such file

Page 1 of 3 (entries 1-2 of 6). Next: --page 2
"
        );
    }

    #[test]
    fn a_sound_entry_has_no_state_line() {
        let code = EntryCode::Sound(code_lines(10, &["a", "b", "c"], 10..=12));
        assert_eq!(
            render_show(&alone(Some(code)), true),
            format!("{HEAD}\n  10 > a\n  11 > b\n  12 > c\n{LAST}")
        );
    }

    #[test]
    fn numbers_are_right_aligned_to_the_widest_of_the_snippet() {
        let code = EntryCode::Sound(code_lines(98, &["a", "b", "c", "d"], 99..=100));
        assert_eq!(
            render_show(&alone(Some(code)), true),
            format!("{HEAD}\n   98 | a\n   99 > b\n  100 > c\n  101 | d\n{LAST}")
        );
    }

    #[test]
    fn the_width_is_the_one_of_each_snippet() {
        let first = shown(
            "a.ex:9",
            6,
            "r",
            Some(EntryCode::Sound(code_lines(9, &["x", "y"], 9..=9))),
        );
        let second = shown(
            "b.ex:1",
            7,
            "r",
            Some(EntryCode::Sound(code_lines(1, &["z"], 1..=1))),
        );
        assert_eq!(
            render_show(&response(vec![first, second], 2, page(1, 5)), true),
            "a.ex:9\n  line: 6\n  reason: r\n\n   9 > x\n  10 | y\n\nb.ex:1\n  line: 7\n  reason: r\n\n  1 > z\n\nPage 1 of 1 (entries 1-2 of 2).\n"
        );
    }

    #[test]
    fn without_line_numbers_the_gutter_stays() {
        let code = EntryCode::Sound(code_lines(9, &["a", "b", "c"], 10..=10));
        assert_eq!(
            render_show(&alone(Some(code)), false),
            format!("{HEAD}\n  | a\n  > b\n  | c\n{LAST}")
        );
    }

    #[test]
    fn a_line_without_text_ends_with_its_gutter() {
        let code = EntryCode::Sound(code_lines(1, &["", "a", ""], 2..=3));
        assert_eq!(
            render_show(&alone(Some(code.clone())), true),
            format!("{HEAD}\n  1 |\n  2 > a\n  3 >\n{LAST}")
        );
        assert_eq!(
            render_show(&alone(Some(code)), false),
            format!("{HEAD}\n  |\n  > a\n  >\n{LAST}")
        );
    }

    #[test]
    fn the_text_of_a_line_is_written_as_it_is() {
        let code = EntryCode::Sound(vec![code_line(1, "\tif x  then # \u{e9}\r100%", true)]);
        assert_eq!(
            render_show(&alone(Some(code)), true),
            format!("{HEAD}\n  1 > \tif x  then # \u{e9}\r100%\n{LAST}")
        );
    }

    #[test]
    fn a_stale_entry_shows_its_state_then_its_code() {
        let code = EntryCode::Stale(code_lines(10, &["a"], 10..=10));
        assert_eq!(
            render_show(&alone(Some(code)), true),
            format!(
                "{HEAD}  state: stale, the code changed since the entry was recorded\n\n  10 > a\n{LAST}"
            )
        );
    }

    #[test]
    fn states_without_code() {
        for (code, state) in [
            (
                EntryCode::OutsideRoot,
                "outside_root, outside the directory of the excuse file",
            ),
            (EntryCode::NotAFile, "not_a_file, not a file"),
            (EntryCode::MissingFile, "missing_file, no such file"),
            (
                EntryCode::PastEndOfFile { file_lines: 40 },
                "past_end_of_file, the file has 40 lines",
            ),
            (
                EntryCode::PastEndOfFile { file_lines: 1 },
                "past_end_of_file, the file has 1 line",
            ),
            (
                EntryCode::PastEndOfFile { file_lines: 0 },
                "past_end_of_file, the file has 0 lines",
            ),
        ] {
            assert_eq!(
                render_show(&alone(Some(code)), true),
                format!("{HEAD}  state: {state}\n{LAST}")
            );
        }
    }

    #[test]
    fn without_snippets_a_block_is_the_entry_alone() {
        let entries = vec![
            shown("lib/a.ex:10-12", 12, "a reason", None),
            shown("\"lib/my file.ex\":3", 13, "another # reason", None),
        ];
        assert_eq!(
            render_show(&response(entries, 2, page(1, 5)), true),
            "lib/a.ex:10-12\n  line: 12\n  reason: a reason\n\n\"lib/my file.ex\":3\n  line: 13\n  reason: another # reason\n\nPage 1 of 1 (entries 1-2 of 2).\n"
        );
    }

    #[test]
    fn line_numbers_do_not_matter_without_snippets() {
        let entries = vec![shown("lib/a.ex:10-12", 12, "a reason", None)];
        let response = response(entries, 1, page(1, 5));
        assert_eq!(render_show(&response, true), render_show(&response, false));
    }
}

mod last_line {
    use super::*;

    fn entries(count: usize) -> Vec<ShownEntry> {
        (0..count)
            .map(|n| shown(&format!("lib/{n}.ex:1"), 6, "r", None))
            .collect()
    }

    fn last_line(response: &ShowResponse) -> String {
        let text = render_show(response, true);
        assert!(text.ends_with('\n') && !text.ends_with("\n\n"), "{text:?}");
        text.trim_end_matches('\n')
            .rsplit('\n')
            .next()
            .expect("a last line")
            .to_string()
    }

    #[test]
    fn a_page_with_pages_after_it() {
        assert_eq!(
            last_line(&response(entries(5), 42, page(2, 5))),
            "Page 2 of 9 (entries 6-10 of 42). Next: --page 3"
        );
    }

    #[test]
    fn the_last_page() {
        assert_eq!(
            last_line(&response(entries(2), 42, page(9, 5))),
            "Page 9 of 9 (entries 41-42 of 42)."
        );
    }

    #[test]
    fn a_last_page_that_is_full() {
        assert_eq!(
            last_line(&response(entries(5), 10, page(2, 5))),
            "Page 2 of 2 (entries 6-10 of 10)."
        );
    }

    #[test]
    fn a_page_of_one_entry() {
        assert_eq!(
            last_line(&response(entries(1), 41, page(9, 5))),
            "Page 9 of 9 (entry 41 of 41)."
        );
        assert_eq!(
            last_line(&response(entries(1), 3, page(2, 1))),
            "Page 2 of 3 (entry 2 of 3). Next: --page 3"
        );
    }

    #[test]
    fn a_single_page() {
        assert_eq!(
            last_line(&response(entries(3), 3, page(1, 5))),
            "Page 1 of 1 (entries 1-3 of 3)."
        );
    }

    #[test]
    fn a_page_after_the_last_one() {
        let text = render_show(&response(vec![], 42, page(12, 5)), true);
        assert_eq!(text, "No page 12, there are 9.\n");
        let text = render_show(&response(vec![], 3, page(2, 5)), true);
        assert_eq!(text, "No page 2, there is 1.\n");
    }

    #[test]
    fn huge_numbers() {
        assert_eq!(
            last_line(&response(entries(5), 5, page(1, u32::MAX))),
            "Page 1 of 1 (entries 1-5 of 5)."
        );
        let text = render_show(&response(vec![], 5, page(u32::MAX, u32::MAX)), true);
        assert_eq!(text, format!("No page {}, there is 1.\n", u32::MAX));
        let text = render_show(&response(vec![], 10, page(u32::MAX, 1)), true);
        assert_eq!(text, format!("No page {}, there are 10.\n", u32::MAX));
    }

    #[test]
    fn no_entries() {
        assert_eq!(
            render_show(&response(vec![], 0, page(1, 5)), true),
            "No entries.\n"
        );
        assert_eq!(
            render_show(&response(vec![], 0, page(3, 5)), true),
            "No entries.\n"
        );
        assert_eq!(
            render_show(&response(vec![], 0, Pages::All), true),
            "No entries.\n"
        );
    }

    #[test]
    fn all() {
        assert_eq!(
            last_line(&response(entries(42), 42, Pages::All)),
            "42 entries."
        );
        assert_eq!(last_line(&response(entries(1), 1, Pages::All)), "1 entry.");
    }

    #[test]
    fn a_blank_line_comes_before_the_last_line() {
        let text = render_show(&response(entries(1), 1, Pages::All), true);
        assert_eq!(text, "lib/0.ex:1\n  line: 6\n  reason: r\n\n1 entry.\n");
    }
}
