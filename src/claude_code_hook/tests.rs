use std::error::Error as _;
use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

use super::*;
use crate::mailbox;
use crate::test_support::{Locked, TestDir};

struct FailingReader;

impl Read for FailingReader {
    fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
        Err(io::Error::other("the pipe broke"))
    }
}

fn session_id_of(input: &[u8]) -> Result<String, Error> {
    read_session_id(&mut &input[..])
}

fn input_cause(result: Result<String, Error>) -> String {
    match result {
        Err(error @ Error::HookInputInvalid { .. }) => {
            assert_eq!(error.code(), "hook_input_invalid");
            error.source().expect("a cause").to_string()
        }
        other => panic!("expected hook_input_invalid, got {other:?}"),
    }
}

// What serde_json says of a document it cannot parse, whatever the code under
// test does with a document it can.
fn json_error(input: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(input)
        .expect_err("an invalid JSON document")
        .to_string()
}

const UUID: &str = "1b7e3c2a-58f4-4c0e-9a51-6d2f0b9e7a13";

mod session_id {
    use super::*;

    #[test]
    fn reads_the_session_id_of_a_claude_code_input() {
        let input = format!(
            r#"{{"session_id":"{UUID}","transcript_path":"/home/u/.claude/projects/p/{UUID}.jsonl","cwd":"/home/u/p","hook_event_name":"UserPromptSubmit","prompt":"hello"}}"#
        );
        assert_eq!(session_id_of(input.as_bytes()).expect("a session id"), UUID);
    }

    #[test]
    fn surrounding_whitespace_and_a_trailing_newline_are_accepted() {
        let input = format!("\n  {{\"session_id\": \"{UUID}\"}}\n");
        assert_eq!(session_id_of(input.as_bytes()).expect("a session id"), UUID);
    }

    #[test]
    fn the_event_name_of_the_input_is_not_read() {
        let input = format!(r#"{{"session_id":"{UUID}","hook_event_name":"Stop"}}"#);
        assert_eq!(session_id_of(input.as_bytes()).expect("a session id"), UUID);
    }

    #[test]
    fn other_fields_may_hold_anything() {
        let input = format!(r#"{{"cwd":null,"extra":[1,{{"a":true}}],"session_id":"{UUID}"}}"#);
        assert_eq!(session_id_of(input.as_bytes()).expect("a session id"), UUID);
    }

    #[test]
    fn ids_of_1_to_128_letters_digits_dashes_and_underscores() {
        let long = "Z".repeat(128);
        for id in ["a", "0", "-", "_", "aZ09-_", long.as_str()] {
            let input = format!(r#"{{"session_id":"{id}"}}"#);
            assert_eq!(session_id_of(input.as_bytes()).expect("a session id"), id);
        }
    }

    #[test]
    fn a_session_id_written_with_json_escapes_is_read_decoded() {
        assert_eq!(
            session_id_of(br#"{"session_id":"abc"}"#).expect("a session id"),
            "abc"
        );
    }
}

mod invalid_input {
    use super::*;

    const INVALID_ID: &str = "session_id must be 1 to 128 ASCII letters, digits, - or _";

    #[test]
    fn input_that_cannot_be_read() {
        assert_eq!(
            input_cause(read_session_id(&mut FailingReader)),
            "cannot read the input: the pipe broke"
        );
    }

    #[test]
    fn input_that_is_not_json() {
        for input in [
            &b""[..],
            b"   \n",
            b"session_id=abc",
            b"{\"session_id\":\"abc\"",
            b"{\"session_id\":\"abc\"} trailing",
            b"{\"session_id\":\"abc\"}{\"session_id\":\"def\"}",
            b"{\"session_id\":\"a\xffb\"}",
            b"\xff\xfe{}",
        ] {
            assert_eq!(
                input_cause(session_id_of(input)),
                format!("not JSON: {}", json_error(input)),
                "input {:?}",
                String::from_utf8_lossy(input)
            );
        }
    }

    #[test]
    fn json_without_a_session_id_string() {
        for input in [
            "{}",
            "[]",
            "null",
            "\"abc\"",
            "42",
            r#"[{"session_id":"abc"}]"#,
            r#"{"session_id":null}"#,
            r#"{"session_id":42}"#,
            r#"{"session_id":["abc"]}"#,
            r#"{"session_id":{"id":"abc"}}"#,
            r#"{"Session_Id":"abc"}"#,
            r#"{"data":{"session_id":"abc"}}"#,
        ] {
            assert_eq!(
                input_cause(session_id_of(input.as_bytes())),
                "no session_id string",
                "input {input}"
            );
        }
    }

    #[test]
    fn session_ids_that_cannot_be_a_path_segment() {
        let too_long = "a".repeat(129);
        for id in [
            "",
            too_long.as_str(),
            ".",
            "..",
            "../x",
            "a/b",
            "a\\\\b",
            "a b",
            " abc",
            "abc\\n",
            "a.b",
            "a:b",
            "é",
            "abc\\u0000",
            "~",
        ] {
            let input = format!(r#"{{"session_id":"{id}"}}"#);
            assert_eq!(
                input_cause(session_id_of(input.as_bytes())),
                INVALID_ID,
                "input {input}"
            );
        }
    }
}

mod user_prompt_submit_command {
    use super::*;

    struct Setup {
        tmp: TestDir,
        uid: u32,
    }

    impl Setup {
        fn new() -> Setup {
            let tmp = TestDir::new();
            tmp.dir("temp");
            let uid = fs::metadata(tmp.path(""))
                .expect("reading the test directory")
                .uid();
            Setup { tmp, uid }
        }

        fn options(&self) -> UserPromptSubmitOptions {
            UserPromptSubmitOptions {
                temp_dir: self.tmp.path("temp"),
                uid: self.uid,
            }
        }

        fn root(&self) -> String {
            self.tmp.path(&format!("temp/excuse-{}", self.uid))
        }

        fn session(&self, id: &str) -> String {
            format!("{}/claude-code/{id}", self.root())
        }

        fn mailbox(&self, id: &str) -> String {
            format!("{}/mailbox", self.session(id))
        }

        // Builds the session directory by hand, so these tests do not rely on the
        // code under test to prepare their state.
        fn post(&self, id: &str, message: &str) {
            fs::create_dir_all(self.session(id)).expect("creating the session directory");
            fs::set_permissions(self.root(), fs::Permissions::from_mode(0o700))
                .expect("setting the mode");
            mailbox::post(&self.mailbox(id), message).expect("posting a message");
        }

        fn submit(&self, id: &str) -> Result<UserPromptSubmitResponse, Error> {
            let input = format!(r#"{{"session_id":"{id}","prompt":"go on"}}"#);
            user_prompt_submit(&self.options(), &mut input.as_bytes())
        }

        fn context(&self, id: &str) -> Option<String> {
            self.submit(id)
                .expect("the hook answers")
                .additional_context
        }

        fn pending(&self, id: &str) -> Vec<String> {
            mailbox::take(&self.mailbox(id)).expect("taking the messages left")
        }
    }

    #[test]
    fn no_message_gives_no_context_and_prepares_the_session_directory() {
        let setup = Setup::new();
        assert_eq!(setup.context("abc"), None);
        assert!(
            fs::metadata(setup.session("abc"))
                .expect("the session")
                .is_dir()
        );
    }

    #[test]
    fn one_message_is_the_context() {
        let setup = Setup::new();
        setup.post("abc", "excuse check could not run");
        assert_eq!(
            setup.context("abc").as_deref(),
            Some("excuse check could not run")
        );
    }

    #[test]
    fn messages_are_given_oldest_first_separated_by_a_blank_line() {
        let setup = Setup::new();
        setup.post("abc", "first");
        setup.post("abc", "second");
        setup.post("abc", "third");
        assert_eq!(
            setup.context("abc").as_deref(),
            Some("first\n\nsecond\n\nthird")
        );
    }

    #[test]
    fn line_breaks_at_the_end_of_each_message_are_removed() {
        let setup = Setup::new();
        setup.post("abc", "lf\n");
        setup.post("abc", "crlf\r\n");
        setup.post("abc", "several\n\n\n");
        setup.post("abc", "several crlf\r\n\r\n");
        setup.post("abc", "lone cr\r");
        assert_eq!(
            setup.context("abc").as_deref(),
            Some("lf\n\ncrlf\n\nseveral\n\nseveral crlf\n\nlone cr")
        );
    }

    #[test]
    fn the_rest_of_a_message_is_kept_as_posted() {
        let setup = Setup::new();
        setup.post("abc", "\n  leading\r\ninner\n\nlines\ttrailing spaces  \n");
        assert_eq!(
            setup.context("abc").as_deref(),
            Some("\n  leading\r\ninner\n\nlines\ttrailing spaces  ")
        );
    }

    #[test]
    fn an_empty_message_is_a_message() {
        let setup = Setup::new();
        setup.post("abc", "");
        assert_eq!(setup.context("abc").as_deref(), Some(""));
    }

    #[test]
    fn a_message_made_of_line_breaks_is_an_empty_message() {
        let setup = Setup::new();
        setup.post("abc", "\r\n\n");
        setup.post("abc", "after");
        assert_eq!(setup.context("abc").as_deref(), Some("\n\nafter"));
    }

    #[test]
    fn messages_are_delivered_once() {
        let setup = Setup::new();
        setup.post("abc", "once");
        assert_eq!(setup.context("abc").as_deref(), Some("once"));
        assert_eq!(setup.context("abc"), None);
        assert_eq!(setup.pending("abc"), Vec::<String>::new());
    }

    #[test]
    fn only_the_messages_of_the_session_are_delivered() {
        let setup = Setup::new();
        setup.post("abc", "for abc");
        setup.post("def", "for def");
        assert_eq!(setup.context("abc").as_deref(), Some("for abc"));
        assert_eq!(setup.pending("def"), ["for def"]);
    }

    #[test]
    fn invalid_input_creates_nothing() {
        let setup = Setup::new();
        let result = user_prompt_submit(&setup.options(), &mut &br#"{"session_id":"../x"}"#[..]);
        assert_eq!(
            input_cause(result.map(|_| String::new())),
            "session_id must be 1 to 128 ASCII letters, digits, - or _"
        );
        assert!(!fs::exists(setup.root()).expect("looking"));
    }

    #[test]
    fn invalid_input_is_reported_before_a_refused_directory() {
        let setup = Setup::new();
        fs::create_dir_all(setup.root()).expect("creating the user directory");
        fs::set_permissions(setup.root(), fs::Permissions::from_mode(0o777))
            .expect("setting the mode");
        let result = user_prompt_submit(&setup.options(), &mut &b"{}"[..]);
        assert_eq!(
            input_cause(result.map(|_| String::new())),
            "no session_id string"
        );
    }

    #[test]
    fn a_refused_directory_delivers_nothing_and_keeps_the_messages() {
        let setup = Setup::new();
        setup.post("abc", "kept");
        fs::set_permissions(setup.root(), fs::Permissions::from_mode(0o777))
            .expect("setting the mode");
        match setup.submit("abc") {
            Err(Error::HookStateUnusable { path, source }) => {
                assert_eq!(path, setup.root());
                assert_eq!(source.to_string(), "can be written by other users");
            }
            other => panic!("expected hook_state_unusable, got {other:?}"),
        }
        assert_eq!(setup.pending("abc"), ["kept"]);
    }

    #[test]
    fn an_unreadable_mailbox_keeps_the_messages() {
        let setup = Setup::new();
        setup.post("abc", "kept");
        let mailbox = setup.mailbox("abc");
        {
            let _locked = Locked::new(&mailbox);
            match setup.submit("abc") {
                Err(Error::HookStateUnusable { path, .. }) => assert_eq!(path, mailbox),
                other => panic!("expected hook_state_unusable, got {other:?}"),
            }
        }
        assert_eq!(setup.pending("abc"), ["kept"]);
    }
}

const CANNOT_RUN_INTRO: &str = "excuse check --run-coverage could not run, so the coverage of the code is not checked. Fix it if it belongs to the current work, otherwise tell the user.";

mod cannot_run_message_text {
    use super::*;

    const CWD: &str = "/home/user/proj";
    const TAIL: &str = "End of the output of the coverage command:";

    fn failed(exit_code: i32) -> Error {
        Error::CoverageCommandFailed {
            command: "mix test".to_string(),
            exit_code: Some(exit_code),
            signal: None,
            source: None,
        }
    }

    fn numbered(count: usize) -> String {
        (1..=count).map(|n| format!("line {n}\n")).collect()
    }

    #[test]
    fn an_error_without_output() {
        assert_eq!(
            cannot_run_message(&Error::CoverageCommandNotConfigured, CWD, b""),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the excuse file does not configure a coverage command, add coverage_command to its frontmatter"
            )
        );
    }

    #[test]
    fn the_error_keeps_its_causes_and_relative_paths() {
        assert_eq!(
            cannot_run_message(
                &Error::ExcuseFileUnreadable {
                    path: format!("{CWD}/test-excuses.txt"),
                    source: io::Error::new(io::ErrorKind::PermissionDenied, "permission denied"),
                },
                CWD,
                b""
            ),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: cannot read the excuse file test-excuses.txt\n  caused by: permission denied"
            )
        );
    }

    #[test]
    fn a_failed_command_gives_the_end_of_its_output() {
        assert_eq!(
            cannot_run_message(&failed(2), CWD, b"compiling\ntest failed: a_test\n"),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 2\n\n{TAIL}\ncompiling\ntest failed: a_test"
            )
        );
    }

    #[test]
    fn a_failed_command_that_wrote_nothing_has_no_output_section() {
        assert_eq!(
            cannot_run_message(&failed(2), CWD, b""),
            format!("{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 2")
        );
    }

    #[test]
    fn other_errors_leave_the_output_out() {
        let error = Error::CoverageReportNotUpdated {
            path: format!("{CWD}/cover/lcov.info"),
        };
        assert_eq!(
            cannot_run_message(&error, CWD, b"some output\n"),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command did not write the coverage report cover/lcov.info"
            )
        );
    }

    #[test]
    fn fifty_lines_are_given_whole() {
        let output = numbered(50);
        assert_eq!(
            cannot_run_message(&failed(1), CWD, output.as_bytes()),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1\n\n{TAIL}\n{}",
                output.trim_end()
            )
        );
    }

    #[test]
    fn one_line_more_is_counted_in_the_plural() {
        let kept: String = (2..=51).map(|n| format!("line {n}\n")).collect();
        assert_eq!(
            cannot_run_message(&failed(1), CWD, numbered(51).as_bytes()),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1\n\n{TAIL}\n\u{2026} 1 earlier lines left out\n{}",
                kept.trim_end()
            )
        );
    }

    #[test]
    fn only_the_last_fifty_lines_are_kept() {
        let kept: String = (71..=120).map(|n| format!("line {n}\n")).collect();
        assert_eq!(
            cannot_run_message(&failed(1), CWD, numbered(120).as_bytes()),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1\n\n{TAIL}\n\u{2026} 70 earlier lines left out\n{}",
                kept.trim_end()
            )
        );
    }

    #[test]
    fn a_last_line_without_a_newline_counts() {
        let mut output = numbered(50);
        output.push_str("unterminated");
        let kept: String = (2..=50).map(|n| format!("line {n}\n")).collect();
        assert_eq!(
            cannot_run_message(&failed(1), CWD, output.as_bytes()),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1\n\n{TAIL}\n\u{2026} 1 earlier lines left out\n{kept}unterminated"
            )
        );
    }

    #[test]
    fn crlf_line_ends_lose_their_carriage_return() {
        let mut output = String::new();
        for n in 1..=51 {
            output.push_str(&format!("line {n}\r\n"));
        }
        let kept: String = (2..=51).map(|n| format!("line {n}\n")).collect();
        assert_eq!(
            cannot_run_message(&failed(1), CWD, output.as_bytes()),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1\n\n{TAIL}\n\u{2026} 1 earlier lines left out\n{}",
                kept.trim_end()
            )
        );
    }

    #[test]
    fn empty_lines_at_the_end_are_removed_before_counting() {
        let mut output = numbered(50);
        output.push_str("\n\r\n\n");
        assert_eq!(
            cannot_run_message(&failed(1), CWD, output.as_bytes()),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1\n\n{TAIL}\n{}",
                numbered(50).trim_end()
            )
        );

        let mut output = numbered(51);
        output.push_str("\n\n");
        let kept: String = (2..=51).map(|n| format!("line {n}\n")).collect();
        assert_eq!(
            cannot_run_message(&failed(1), CWD, output.as_bytes()),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1\n\n{TAIL}\n\u{2026} 1 earlier lines left out\n{}",
                kept.trim_end()
            )
        );
    }

    #[test]
    fn empty_lines_inside_the_output_are_kept() {
        assert_eq!(
            cannot_run_message(&failed(1), CWD, b"first\n\n\nlast\n"),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1\n\n{TAIL}\nfirst\n\n\nlast"
            )
        );
    }

    #[test]
    fn an_output_of_empty_lines_only_is_no_output() {
        assert_eq!(
            cannot_run_message(&failed(1), CWD, b"\n\r\n\n"),
            format!("{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1")
        );
    }

    #[test]
    fn a_lone_carriage_return_stays_inside_its_line() {
        assert_eq!(
            cannot_run_message(&failed(1), CWD, b"10%\r50%\r100%\ndone\n"),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1\n\n{TAIL}\n10%\r50%\r100%\ndone"
            )
        );
    }

    #[test]
    fn bytes_that_are_not_utf8_are_replaced() {
        assert_eq!(
            cannot_run_message(&failed(1), CWD, b"caf\xe9 failed\n"),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1\n\n{TAIL}\ncaf\u{fffd} failed"
            )
        );
    }

    #[test]
    fn a_command_killed_by_a_signal_also_gives_its_output() {
        let error = Error::CoverageCommandFailed {
            command: "mix test".to_string(),
            exit_code: None,
            signal: Some(9),
            source: None,
        };
        assert_eq!(
            cannot_run_message(&error, CWD, b"running\n"),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command was killed by signal 9\n\n{TAIL}\nrunning"
            )
        );
    }
}

mod stop_command {
    use super::*;
    use crate::test_support::{committed_repo, git};
    use crate::warning::Warning;

    // Hash of the lines `a` and `b`, established in the hasher tests.
    const A_B: &str = "c60f8ba575c1";
    // `lib/a.ex`: lines 2 and 3 (`a`, `b`) uncovered.
    const SOURCE: &str = "x\na\nb\ny\n";
    const REPORT: &str = "SF:lib/a.ex\nDA:1,1\nDA:2,0\nDA:3,0\nDA:4,1\nend_of_record\n";
    // Counts its runs in a file outside the repository.
    const COVERAGE: &str = "echo run >> ../runs.log; mkdir -p cover && cp lcov.src cover/lcov.info";

    fn excuse_file(command: &str, entries: &str) -> String {
        format!(
            "+++\nversion = 1\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\ncoverage_command = \"{command}\"\n+++\n{entries}"
        )
    }

    struct Project {
        tmp: TestDir,
        uid: u32,
    }

    impl Project {
        fn in_repo(command: &str, entries: &str) -> Project {
            let tmp = TestDir::new();
            let excuses = excuse_file(command, entries);
            committed_repo(
                &tmp,
                "proj",
                &[
                    ("lib/a.ex", SOURCE),
                    ("lcov.src", REPORT),
                    (".gitignore", "cover/\n"),
                    ("test-excuses.txt", &excuses),
                ],
            );
            Project::around(tmp)
        }

        fn around(tmp: TestDir) -> Project {
            tmp.dir("temp");
            let uid = fs::metadata(tmp.path(""))
                .expect("reading the test directory")
                .uid();
            Project { tmp, uid }
        }

        fn cwd(&self) -> String {
            self.tmp.path("proj")
        }

        fn options(&self) -> StopOptions {
            StopOptions {
                cwd: self.cwd(),
                exfile: None,
                temp_dir: self.tmp.path("temp"),
                uid: self.uid,
                git: "git".to_string(),
            }
        }

        fn root(&self) -> String {
            self.tmp.path(&format!("temp/excuse-{}", self.uid))
        }

        fn session(&self, id: &str) -> String {
            format!("{}/claude-code/{id}", self.root())
        }

        fn stop_as(&self, options: &StopOptions, id: &str) -> Result<StopResponse, Error> {
            let input = format!(r#"{{"session_id":"{id}","stop_hook_active":false}}"#);
            stop(options, &mut input.as_bytes(), &mut |_| {})
        }

        fn stop_with(&self, input: &str) -> Result<StopResponse, Error> {
            stop(&self.options(), &mut input.as_bytes(), &mut |_| {})
        }

        fn stop(&self) -> StopResponse {
            self.stop_as(&self.options(), "abc")
                .expect("the hook answers")
        }

        // A turn end after a Stop hook sent the agent back to work.
        fn continued_stop(&self) -> StopResponse {
            self.stop_with(r#"{"session_id":"abc","stop_hook_active":true}"#)
                .expect("the hook answers")
        }

        // A change of the tree, so that the check runs again.
        fn change_tree(&self) {
            let n = fs::read_dir(self.cwd())
                .expect("listing the project")
                .count();
            self.tmp.file(&format!("proj/work{n}.txt"), "work\n");
        }

        fn blocks_file(&self) -> String {
            format!("{}/stop-blocks", self.session("abc"))
        }

        fn set_blocks(&self, content: &str) {
            fs::create_dir_all(self.session("abc")).expect("creating the session directory");
            fs::set_permissions(self.root(), fs::Permissions::from_mode(0o700))
                .expect("setting the mode");
            fs::write(self.blocks_file(), content).expect("writing the count of blocks");
        }

        // Sends the agent back the 5 times a turn allows.
        fn reach_the_cap(&self) {
            assert_eq!(sent_back(&self.stop().outcome), 1);
            for n in 2..=5 {
                self.change_tree();
                assert_eq!(sent_back(&self.continued_stop().outcome), n);
            }
        }

        fn runs(&self) -> usize {
            fs::read_to_string(self.tmp.path("runs.log"))
                .map(|text| text.lines().count())
                .unwrap_or(0)
        }

        fn messages(&self) -> Vec<String> {
            mailbox::take(&format!("{}/mailbox", self.session("abc"))).expect("taking the messages")
        }

        // A session directory prepared by hand, that the hook cannot write to.
        fn read_only_session(&self) -> Locked {
            fs::create_dir_all(self.session("abc")).expect("creating the session directory");
            fs::set_permissions(self.root(), fs::Permissions::from_mode(0o700))
                .expect("setting the mode");
            Locked::read_only(&self.session("abc"))
        }
    }

    fn uncovered_ranges(outcome: &StopOutcome) -> Vec<String> {
        match outcome {
            StopOutcome::ProblemsFound { response, .. } | StopOutcome::ProblemsLeft(response) => {
                problem_ranges(response)
            }
            other => panic!("expected problems, got {other:?}"),
        }
    }

    fn sent_back(outcome: &StopOutcome) -> u32 {
        match outcome {
            StopOutcome::ProblemsFound { sent_back, .. } => *sent_back,
            other => panic!("expected the agent sent back, got {other:?}"),
        }
    }

    fn left_problems(outcome: &StopOutcome) -> &CheckResponse {
        match outcome {
            StopOutcome::ProblemsLeft(response) => response,
            other => panic!("expected the agent let go with problems, got {other:?}"),
        }
    }

    fn problem_ranges(response: &CheckResponse) -> Vec<String> {
        response
            .coverage_problems
            .iter()
            .map(|problem| match problem {
                crate::check::CoverageProblemReport::Uncovered { range, .. } => range.clone(),
                other => panic!("unexpected problem {other:?}"),
            })
            .collect()
    }

    fn cannot_run_code(outcome: &StopOutcome) -> &'static str {
        match outcome {
            StopOutcome::CannotRun(error) => error.code(),
            other => panic!("expected an error of the check, got {other:?}"),
        }
    }

    fn unusable_path(error: &Error) -> String {
        match error {
            Error::HookStateUnusable { path, .. } => path.clone(),
            other => panic!("expected hook_state_unusable, got {other:?}"),
        }
    }

    mod outcomes {
        use super::*;

        #[test]
        fn problems_are_found_at_the_first_turn_end() {
            let project = Project::in_repo(COVERAGE, "");
            let response = project.stop();
            assert_eq!(uncovered_ranges(&response.outcome), ["lib/a.ex:2-3"]);
            assert!(response.failures.is_empty(), "{:?}", response.failures);
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_check_without_problems_is_ok() {
            let project = Project::in_repo(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
            let response = project.stop();
            assert!(matches!(response.outcome, StopOutcome::Ok), "{response:?}");
            assert!(response.failures.is_empty());
            assert_eq!(project.runs(), 1);
            assert_eq!(project.messages(), Vec::<String>::new());
        }

        #[test]
        fn a_failed_coverage_command_posts_a_message() {
            let project = Project::in_repo("echo compiling; echo boom >&2; exit 3", "");
            let response = project.stop();
            assert_eq!(
                cannot_run_code(&response.outcome),
                "coverage_command_failed"
            );
            assert!(response.failures.is_empty(), "{:?}", response.failures);
            assert_eq!(
                project.messages(),
                [format!(
                    "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 3\n\nEnd of the output of the coverage command:\ncompiling\nboom"
                )]
            );
        }

        #[test]
        fn a_project_without_an_excuse_file_posts_a_message() {
            let tmp = TestDir::new();
            committed_repo(&tmp, "proj", &[("lib/a.ex", SOURCE)]);
            let project = Project::around(tmp);
            let response = project.stop();
            assert_eq!(cannot_run_code(&response.outcome), "excuse_file_not_found");
            assert_eq!(
                project.messages(),
                [format!(
                    "{CANNOT_RUN_INTRO}\n\nerror: no test-excuses.txt found in . or its parent directories"
                )]
            );
        }

        #[test]
        fn the_check_runs_from_a_subdirectory_of_the_project() {
            let project = Project::in_repo(COVERAGE, "");
            let mut options = project.options();
            options.cwd = project.tmp.dir("proj/lib");
            let response = project.stop_as(&options, "abc").expect("the hook answers");
            assert_eq!(uncovered_ranges(&response.outcome), ["a.ex:2-3"]);
        }

        #[test]
        fn the_excuse_file_option_is_given_to_the_check() {
            let tmp = TestDir::new();
            let excuses = excuse_file(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
            committed_repo(
                &tmp,
                "proj",
                &[
                    ("lib/a.ex", SOURCE),
                    ("lcov.src", REPORT),
                    (".gitignore", "cover/\n"),
                    ("other-excuses.txt", &excuses),
                ],
            );
            let project = Project::around(tmp);
            let mut options = project.options();
            options.exfile = Some("other-excuses.txt".to_string());
            let response = project.stop_as(&options, "abc").expect("the hook answers");
            assert!(matches!(response.outcome, StopOutcome::Ok), "{response:?}");
        }

        #[test]
        fn warnings_go_to_the_callback() {
            let tmp = TestDir::new();
            let excuses = excuse_file(COVERAGE, "").replacen("+++\n", "+++\nfoo = 1\n", 1);
            committed_repo(
                &tmp,
                "proj",
                &[
                    ("lib/a.ex", SOURCE),
                    ("lcov.src", REPORT),
                    (".gitignore", "cover/\n"),
                    ("test-excuses.txt", &excuses),
                ],
            );
            let project = Project::around(tmp);
            let mut warnings = Vec::new();
            let input = br#"{"session_id":"abc"}"#;
            stop(&project.options(), &mut &input[..], &mut |warning| {
                warnings.push(warning)
            })
            .expect("the hook answers");
            assert_eq!(
                warnings,
                [Warning::UnknownFrontmatterKey {
                    key: "foo".to_string()
                }]
            );
        }
    }

    mod changes_of_the_tree {
        use super::*;

        #[test]
        fn an_unchanged_tree_skips_the_check() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            let response = project.stop();
            assert!(
                matches!(response.outcome, StopOutcome::Skipped),
                "{response:?}"
            );
            assert!(response.failures.is_empty());
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_tree_that_was_ok_and_did_not_change_is_skipped() {
            let project = Project::in_repo(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
            project.stop();
            assert!(matches!(project.stop().outcome, StopOutcome::Skipped));
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_changed_tree_runs_the_check_again() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            project.tmp.file("proj/lib/a.ex", "x\na\nb\nz\n");
            let response = project.stop();
            assert_eq!(uncovered_ranges(&response.outcome), ["lib/a.ex:2-3"]);
            assert_eq!(project.runs(), 2);
        }

        #[test]
        fn a_new_untracked_file_runs_the_check_again() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            project.tmp.file("proj/test/a_test.exs", "test\n");
            project.stop();
            assert_eq!(project.runs(), 2);
        }

        #[test]
        fn a_change_to_an_ignored_file_does_not_run_the_check() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            project.tmp.file("proj/cover/other.info", "ignored\n");
            assert!(matches!(project.stop().outcome, StopOutcome::Skipped));
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn files_the_coverage_command_writes_are_part_of_the_recorded_state() {
            let project = Project::in_repo(&format!("date +%s%N > stamp.txt; {COVERAGE}"), "");
            project.stop();
            assert!(fs::exists(project.tmp.path("proj/stamp.txt")).expect("looking"));
            assert!(matches!(project.stop().outcome, StopOutcome::Skipped));
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_check_that_could_not_run_posts_once_per_state_of_the_tree() {
            let project = Project::in_repo("echo failing; exit 1", "");
            assert_eq!(
                cannot_run_code(&project.stop().outcome),
                "coverage_command_failed"
            );
            assert_eq!(project.messages().len(), 1);

            assert!(matches!(project.stop().outcome, StopOutcome::Skipped));
            assert_eq!(project.messages(), Vec::<String>::new());

            project.tmp.file("proj/lib/a.ex", "x\na\nb\nz\n");
            assert_eq!(
                cannot_run_code(&project.stop().outcome),
                "coverage_command_failed"
            );
            let again = project.messages();
            assert_eq!(again.len(), 1);
            assert!(again[0].ends_with("\nfailing"), "{again:?}");
        }

        #[test]
        fn each_session_has_its_own_record() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            let other = project
                .stop_as(&project.options(), "other")
                .expect("the hook answers");
            assert_eq!(uncovered_ranges(&other.outcome), ["lib/a.ex:2-3"]);
            assert_eq!(project.runs(), 2);
        }

        #[test]
        fn a_repository_without_commits() {
            let tmp = TestDir::new();
            let dir = tmp.dir("proj");
            git(&dir, &["init", "--quiet"]);
            tmp.file("proj/lib/a.ex", SOURCE);
            tmp.file("proj/lcov.src", REPORT);
            tmp.file("proj/.gitignore", "cover/\n");
            tmp.file("proj/test-excuses.txt", excuse_file(COVERAGE, ""));
            let project = Project::around(tmp);
            assert_eq!(uncovered_ranges(&project.stop().outcome), ["lib/a.ex:2-3"]);
            assert!(matches!(project.stop().outcome, StopOutcome::Skipped));
            assert_eq!(project.runs(), 1);
        }
    }

    mod blocks_of_a_turn {
        use super::*;
        use crate::check_text::render_check;

        const LEFT_INTRO: &str = "excuse check still found problems in the coverage of the code after sending you back 5 times in your previous turn. Fix them if they belong to the current work, otherwise tell the user.";

        fn left_message(response: &CheckResponse) -> String {
            format!(
                "{LEFT_INTRO}\n\n{}",
                render_check(response).trim_end_matches('\n')
            )
        }

        #[test]
        fn the_first_block_of_a_turn_is_the_first_time_sent_back() {
            let project = Project::in_repo(COVERAGE, "");
            let response = project.stop();
            assert_eq!(sent_back(&response.outcome), 1);
            assert_eq!(uncovered_ranges(&response.outcome), ["lib/a.ex:2-3"]);
        }

        #[test]
        fn each_block_of_a_continued_turn_counts_one_more() {
            let project = Project::in_repo(COVERAGE, "");
            project.reach_the_cap();
            assert_eq!(project.runs(), 5);
            assert_eq!(project.messages(), Vec::<String>::new());
        }

        #[test]
        fn after_five_blocks_the_agent_is_let_go_and_told_at_its_next_turn() {
            let project = Project::in_repo(COVERAGE, "");
            project.reach_the_cap();
            project.change_tree();
            let response = project.continued_stop();
            let left = left_problems(&response.outcome);
            assert_eq!(problem_ranges(left), ["lib/a.ex:2-3"]);
            assert!(response.failures.is_empty(), "{:?}", response.failures);
            assert_eq!(project.messages(), [left_message(left)]);
            assert_eq!(project.runs(), 6);
        }

        #[test]
        fn the_message_holds_the_problems_with_the_limits_of_the_frontmatter() {
            let tmp = TestDir::new();
            let excuses = excuse_file(COVERAGE, "").replacen(
                "+++\n",
                "+++\nmax_coverage_problems_shown = 0\n",
                1,
            );
            committed_repo(
                &tmp,
                "proj",
                &[
                    ("lib/a.ex", SOURCE),
                    ("lcov.src", REPORT),
                    (".gitignore", "cover/\n"),
                    ("test-excuses.txt", &excuses),
                ],
            );
            let project = Project::around(tmp);
            project.set_blocks("5");
            let response = project.continued_stop();
            let messages = project.messages();
            assert_eq!(messages, [left_message(left_problems(&response.outcome))]);
            assert!(!messages[0].contains("lib/a.ex:2-3"), "{messages:?}");
        }

        #[test]
        fn at_the_cap_the_count_stays_and_a_changed_tree_tells_again() {
            let project = Project::in_repo(COVERAGE, "");
            project.reach_the_cap();
            for _ in 0..2 {
                project.change_tree();
                let response = project.continued_stop();
                assert_eq!(
                    project.messages(),
                    [left_message(left_problems(&response.outcome))]
                );
            }
            assert!(matches!(
                project.continued_stop().outcome,
                StopOutcome::Skipped
            ));
            assert_eq!(project.messages(), Vec::<String>::new());
        }

        #[test]
        fn a_count_above_the_cap_lets_the_agent_go_and_stays() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("7");
            let response = project.continued_stop();
            left_problems(&response.outcome);
            assert_eq!(
                fs::read_to_string(project.blocks_file()).expect("the count"),
                "7"
            );
        }

        #[test]
        fn a_continued_turn_goes_on_from_the_recorded_count() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("3");
            assert_eq!(sent_back(&project.continued_stop().outcome), 4);
        }

        #[test]
        fn a_prompt_of_the_user_starts_a_new_count() {
            let project = Project::in_repo(COVERAGE, "");
            project.reach_the_cap();
            project.change_tree();
            assert_eq!(sent_back(&project.stop().outcome), 1);
            project.change_tree();
            assert_eq!(sent_back(&project.continued_stop().outcome), 2);
        }

        #[test]
        fn the_count_is_reset_even_when_the_check_is_skipped() {
            let project = Project::in_repo(COVERAGE, "");
            project.reach_the_cap();
            assert!(matches!(project.stop().outcome, StopOutcome::Skipped));
            project.change_tree();
            assert_eq!(sent_back(&project.continued_stop().outcome), 1);
        }

        #[test]
        fn only_a_true_stop_hook_active_continues_the_turn() {
            let project = Project::in_repo(COVERAGE, "");
            for active in ["false", "null", "1", r#""true""#, "[true]"] {
                project.set_blocks("3");
                project.change_tree();
                let input = format!(r#"{{"session_id":"abc","stop_hook_active":{active}}}"#);
                let response = project.stop_with(&input).expect("the hook answers");
                assert_eq!(
                    sent_back(&response.outcome),
                    1,
                    "stop_hook_active: {active}"
                );
            }
            project.set_blocks("3");
            project.change_tree();
            let response = project
                .stop_with(r#"{"session_id":"abc"}"#)
                .expect("the hook answers");
            assert_eq!(sent_back(&response.outcome), 1, "no stop_hook_active");
        }

        #[test]
        fn a_count_that_is_not_a_decimal_number_reads_as_0() {
            let project = Project::in_repo(COVERAGE, "");
            for content in [
                "",
                "x",
                "-1",
                "+3",
                "3.5",
                "0x3",
                "3\n",
                " 3",
                "99999999999999999999",
            ] {
                project.set_blocks(content);
                project.change_tree();
                assert_eq!(
                    sent_back(&project.continued_stop().outcome),
                    1,
                    "count {content:?}"
                );
            }
        }

        #[test]
        fn a_count_that_cannot_be_read_reads_as_0() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("3");
            fs::remove_file(project.blocks_file()).expect("removing the count");
            fs::create_dir(project.blocks_file()).expect("a directory in place of the count");
            for (input, label) in [
                (
                    r#"{"session_id":"abc","stop_hook_active":true}"#,
                    "continued",
                ),
                (
                    r#"{"session_id":"abc","stop_hook_active":false}"#,
                    "new turn",
                ),
            ] {
                project.change_tree();
                let response = project.stop_with(input).expect("the hook answers");
                assert_eq!(sent_back(&response.outcome), 1, "{label}");
                let paths: Vec<String> = response.failures.iter().map(unusable_path).collect();
                assert_eq!(paths, [project.blocks_file()], "{label}");
            }
        }

        #[test]
        fn a_check_without_problems_leaves_the_count() {
            let project = Project::in_repo(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
            project.set_blocks("3");
            assert!(matches!(project.continued_stop().outcome, StopOutcome::Ok));
            assert_eq!(
                fs::read_to_string(project.blocks_file()).expect("the count"),
                "3"
            );
        }

        #[test]
        fn a_check_that_could_not_run_leaves_the_count() {
            let project = Project::in_repo("exit 1", "");
            project.set_blocks("3");
            assert_eq!(
                cannot_run_code(&project.continued_stop().outcome),
                "coverage_command_failed"
            );
            assert_eq!(
                fs::read_to_string(project.blocks_file()).expect("the count"),
                "3"
            );
        }

        #[test]
        fn each_session_has_its_own_count() {
            let project = Project::in_repo(COVERAGE, "");
            project.reach_the_cap();
            let other = project
                .stop_with(r#"{"session_id":"other","stop_hook_active":true}"#)
                .expect("the hook answers");
            assert_eq!(sent_back(&other.outcome), 1);
        }
    }

    mod outside_a_repository {
        use super::*;

        #[test]
        fn nothing_runs_nothing_is_created_and_nothing_is_said() {
            let tmp = TestDir::new();
            tmp.file("proj/lib/a.ex", SOURCE);
            tmp.file("proj/lcov.src", REPORT);
            tmp.file("proj/test-excuses.txt", excuse_file(COVERAGE, ""));
            let project = Project::around(tmp);
            for _ in 0..2 {
                let response = project.stop();
                assert!(
                    matches!(response.outcome, StopOutcome::Skipped),
                    "{response:?}"
                );
                assert!(response.failures.is_empty());
            }
            assert_eq!(project.runs(), 0);
            assert!(!fs::exists(project.root()).expect("looking"));
        }
    }

    mod failures_before_the_check {
        use super::*;

        #[test]
        fn invalid_input() {
            let project = Project::in_repo(COVERAGE, "");
            let result = stop(&project.options(), &mut &b"{}"[..], &mut |_| {});
            assert!(
                matches!(result, Err(Error::HookInputInvalid { .. })),
                "{result:?}"
            );
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn git_that_cannot_run() {
            let project = Project::in_repo(COVERAGE, "");
            let mut options = project.options();
            options.git = "/nonexistent/git".to_string();
            let result = project.stop_as(&options, "abc");
            assert!(
                matches!(result, Err(Error::GitUnavailable { .. })),
                "{result:?}"
            );
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn a_broken_repository() {
            let tmp = TestDir::new();
            tmp.file("proj/lib/a.ex", SOURCE);
            tmp.file("proj/lcov.src", REPORT);
            tmp.file("proj/test-excuses.txt", excuse_file(COVERAGE, ""));
            tmp.dir("proj/.git");
            let project = Project::around(tmp);
            let result = project.stop_as(&project.options(), "abc");
            assert!(
                matches!(result, Err(Error::GitUnavailable { .. })),
                "{result:?}"
            );
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn a_refused_session_directory() {
            let project = Project::in_repo(COVERAGE, "");
            fs::create_dir_all(project.root()).expect("creating the user directory");
            fs::set_permissions(project.root(), fs::Permissions::from_mode(0o777))
                .expect("setting the mode");
            let result = project.stop_as(&project.options(), "abc");
            assert!(
                matches!(result, Err(Error::HookStateUnusable { .. })),
                "{result:?}"
            );
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn a_count_that_cannot_be_reset() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("3");
            let _locked = project.read_only_session();
            match project.stop_as(&project.options(), "abc") {
                Err(error) => assert_eq!(unusable_path(&error), project.blocks_file()),
                other => panic!("expected hook_state_unusable, got {other:?}"),
            }
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn a_count_of_0_needs_no_reset() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("0");
            let _locked = project.read_only_session();
            let response = project.stop();
            assert_eq!(sent_back(&response.outcome), 1);
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_recorded_state_that_cannot_be_read() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            let record = format!("{}/stop-state", project.session("abc"));
            assert!(
                fs::exists(&record).expect("looking"),
                "the state is recorded"
            );
            fs::remove_file(&record).expect("removing the record");
            fs::create_dir(&record).expect("a directory in place of the record");
            project.tmp.file("proj/lib/a.ex", "x\na\nb\nz\n");
            match project.stop_as(&project.options(), "abc") {
                Err(error) => assert_eq!(unusable_path(&error), record),
                other => panic!("expected hook_state_unusable, got {other:?}"),
            }
            assert_eq!(project.runs(), 1);
        }
    }

    mod failures_after_the_check {
        use super::*;

        #[test]
        fn a_repository_removed_by_the_coverage_command_records_nothing() {
            let project = Project::in_repo(&format!("rm -rf .git; {COVERAGE}"), "");
            let response = project.stop();
            assert_eq!(uncovered_ranges(&response.outcome), ["lib/a.ex:2-3"]);
            assert!(response.failures.is_empty(), "{:?}", response.failures);
            assert!(
                !fs::exists(format!("{}/stop-state", project.session("abc"))).expect("looking")
            );
        }

        #[test]
        fn a_repository_broken_by_the_coverage_command_keeps_the_problems() {
            let project = Project::in_repo(&format!("rm -rf .git && mkdir .git; {COVERAGE}"), "");
            let response = project.stop();
            assert_eq!(uncovered_ranges(&response.outcome), ["lib/a.ex:2-3"]);
            assert_eq!(
                response
                    .failures
                    .iter()
                    .map(Error::code)
                    .collect::<Vec<_>>(),
                ["git_unavailable"]
            );
            assert!(
                !fs::exists(format!("{}/stop-state", project.session("abc"))).expect("looking")
            );
        }

        #[test]
        fn a_state_that_cannot_be_recorded_keeps_the_problems() {
            let project = Project::in_repo(COVERAGE, "");
            let _locked = project.read_only_session();
            let response = project.stop();
            assert_eq!(uncovered_ranges(&response.outcome), ["lib/a.ex:2-3"]);
            assert_eq!(sent_back(&response.outcome), 1);
            let paths: Vec<String> = response.failures.iter().map(unusable_path).collect();
            assert_eq!(
                paths,
                [
                    format!("{}/stop-state", project.session("abc")),
                    project.blocks_file(),
                ]
            );
        }

        #[test]
        fn at_the_cap_a_message_that_cannot_be_posted_keeps_the_problems() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("5");
            let _locked = project.read_only_session();
            let response = project.continued_stop();
            assert_eq!(
                problem_ranges(left_problems(&response.outcome)),
                ["lib/a.ex:2-3"]
            );
            let paths: Vec<String> = response.failures.iter().map(unusable_path).collect();
            assert_eq!(
                paths,
                [
                    format!("{}/stop-state", project.session("abc")),
                    format!("{}/mailbox", project.session("abc")),
                ]
            );
        }

        #[test]
        fn a_message_that_cannot_be_posted_keeps_the_error_of_the_check() {
            let project = Project::in_repo("exit 1", "");
            let _locked = project.read_only_session();
            let response = project.stop();
            assert_eq!(
                cannot_run_code(&response.outcome),
                "coverage_command_failed"
            );
            let paths: Vec<String> = response.failures.iter().map(unusable_path).collect();
            assert_eq!(
                paths,
                [
                    format!("{}/stop-state", project.session("abc")),
                    format!("{}/mailbox", project.session("abc")),
                ]
            );
        }
    }
}
