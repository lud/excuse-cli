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

mod receive_command {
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

        fn options(&self) -> ReceiveOptions {
            ReceiveOptions {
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

        fn receive_as(&self, id: &str) -> Result<ReceiveResponse, Error> {
            let input = format!(r#"{{"session_id":"{id}","prompt":"go on"}}"#);
            receive(&self.options(), &mut input.as_bytes())
        }

        fn context(&self, id: &str) -> Option<String> {
            self.receive_as(id)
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
        let result = receive(&setup.options(), &mut &br#"{"session_id":"../x"}"#[..]);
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
        let result = receive(&setup.options(), &mut &b"{}"[..]);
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
        match setup.receive_as("abc") {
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
            match setup.receive_as("abc") {
                Err(Error::HookStateUnusable { path, .. }) => assert_eq!(path, mailbox),
                other => panic!("expected hook_state_unusable, got {other:?}"),
            }
        }
        assert_eq!(setup.pending("abc"), ["kept"]);
    }
}

const CANNOT_RUN_INTRO: &str = "excuse check --run-coverage could not run, so the coverage of the code is not checked. Fix it if it belongs to the current work, otherwise report it.";

mod cannot_run_message_text {
    use super::*;

    const CWD: &str = "/home/user/proj";
    const TAIL: &str = "End of the output of the coverage command:";

    fn failed(exit_code: i32, output: Option<&str>) -> Error {
        Error::CoverageCommandFailed {
            command: "mix test".to_string(),
            exit_code: Some(exit_code),
            signal: None,
            source: None,
            output: output.map(str::to_string),
        }
    }

    fn not_updated(output: Option<&str>) -> Error {
        Error::CoverageReportNotUpdated {
            path: format!("{CWD}/cover/lcov.info"),
            output: output.map(str::to_string),
        }
    }

    #[test]
    fn an_error_without_output() {
        assert_eq!(
            cannot_run_message(&Error::CoverageCommandNotConfigured, CWD),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the excuse file does not configure a coverage command, add coverage_command to its frontmatter\n\nhow to fix it:\n  excuse explain coverage_command_not_configured"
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
            ),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: cannot read the excuse file test-excuses.txt\n  caused by: permission denied\n\nhow to fix it:\n  excuse explain excuse_file_unreadable"
            )
        );
    }

    #[test]
    fn a_failed_command_gives_the_end_of_its_output() {
        assert_eq!(
            cannot_run_message(&failed(2, Some("compiling\ntest failed: a_test")), CWD),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 2\n\nhow to fix it:\n  excuse explain coverage_command_failed\n\n{TAIL}\ncompiling\ntest failed: a_test"
            )
        );
    }

    #[test]
    fn a_failed_command_without_output_has_no_output_section() {
        assert_eq!(
            cannot_run_message(&failed(2, None), CWD),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 2\n\nhow to fix it:\n  excuse explain coverage_command_failed"
            )
        );
    }

    #[test]
    fn the_output_is_given_as_the_error_carries_it() {
        let output = "\u{2026} 100 earlier lines left out\nlast line";
        assert_eq!(
            cannot_run_message(&failed(1, Some(output)), CWD),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command failed with exit code 1\n\nhow to fix it:\n  excuse explain coverage_command_failed\n\n{TAIL}\n{output}"
            )
        );
    }

    #[test]
    fn a_report_not_updated_gives_the_end_of_the_output() {
        assert_eq!(
            cannot_run_message(
                &not_updated(Some("coverage written to other/lcov.info")),
                CWD
            ),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command did not write the coverage report cover/lcov.info\n\nhow to fix it:\n  excuse explain coverage_report_not_updated\n\n{TAIL}\ncoverage written to other/lcov.info"
            )
        );
        assert_eq!(
            cannot_run_message(&not_updated(None), CWD),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command did not write the coverage report cover/lcov.info\n\nhow to fix it:\n  excuse explain coverage_report_not_updated"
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
            output: Some("running".to_string()),
        };
        assert_eq!(
            cannot_run_message(&error, CWD),
            format!(
                "{CANNOT_RUN_INTRO}\n\nerror: the coverage command was killed by signal 9\n\nhow to fix it:\n  excuse explain coverage_command_failed\n\n{TAIL}\nrunning"
            )
        );
    }

    #[test]
    fn the_system_message_leaves_the_output_out() {
        assert_eq!(
            system_message(&failed(2, Some("compiling\ntest failed: a_test")), CWD),
            "excuse: the coverage command failed with exit code 2\n\nhow to fix it:\n  excuse explain coverage_command_failed"
        );
        assert_eq!(
            system_message(&not_updated(Some("coverage written elsewhere")), CWD),
            "excuse: the coverage command did not write the coverage report cover/lcov.info\n\nhow to fix it:\n  excuse explain coverage_report_not_updated"
        );
    }
}

mod check_command {
    use super::*;
    use crate::check::check;
    use crate::check_text::render_check;
    use crate::test_support::{committed_repo, git};
    use crate::warning::Warning;

    // Hash of the lines `a` and `b`, established in the hasher tests.
    const A_B: &str = "c60f8ba575c1";
    // `lib/a.ex`: lines 2 and 3 (`a`, `b`) uncovered.
    const SOURCE: &str = "x\na\nb\ny\n";
    const REPORT: &str = "SF:lib/a.ex\nDA:1,1\nDA:2,0\nDA:3,0\nDA:4,1\nend_of_record\n";
    // Counts its runs in a file outside the repository.
    const COVERAGE: &str = "echo run >> ../runs.log; mkdir -p cover && cp lcov.src cover/lcov.info";
    const FAILING: &str = "echo run >> ../runs.log; echo compiling; echo boom >&2; exit 3";

    const PROBLEMS_INTRO: &str = "excuse check found problems in the coverage of the code. Test or remove the uncovered code and fix the entries; excuse only what no test can reach.";
    const ERROR_INTRO: &str = "excuse check --run-coverage could not run, so the coverage of the code is not checked. Fix it if it belongs to the current work, otherwise report it.";
    const REPEATED_PROBLEMS: &str =
        "The working tree did not change since the last check: these are its problems again.";
    const REPEATED_ERROR: &str =
        "The working tree did not change since the last check: this is its error again.";
    const WAY_OUT_RELEASE: &str =
        "If you cannot fix the problems, explain why and end your turn without changing files.";
    const WAY_OUT_REPEAT: &str = "If you cannot fix the problems, report why.";
    const FAILED_3: &str = "error: the coverage command failed with exit code 3\n\nhow to fix it:\n  excuse explain coverage_command_failed\n\nEnd of the output of the coverage command:\ncompiling\nboom";
    const FAILED_3_MESSAGE: &str = "excuse: the coverage command failed with exit code 3\n\nhow to fix it:\n  excuse explain coverage_command_failed";

    fn excuse_file(command: &str, entries: &str) -> String {
        format!(
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\ncoverage_command = \"{command}\"\n+++\n{entries}"
        )
    }

    fn stop_input(session: &str, active: bool) -> String {
        format!(
            r#"{{"session_id":"{session}","hook_event_name":"Stop","stop_hook_active":{active}}}"#
        )
    }

    fn subagent_input(agent: &str, active: bool) -> String {
        format!(
            r#"{{"session_id":"abc","agent_id":"{agent}","hook_event_name":"Stop","stop_hook_active":{active}}}"#
        )
    }

    fn count_line(sent_back: u32, limit: u32) -> String {
        let left = limit - sent_back;
        let times_left = match left {
            0 => "this is the last time".to_string(),
            1 => "at most 1 more time".to_string(),
            _ => format!("at most {left} more times"),
        };
        format!("You were sent back {sent_back} of {limit} times, {times_left}.")
    }

    fn left_message(limit: u32, check_text: &str) -> String {
        format!(
            "excuse check still found problems in the coverage of the code after rejecting the changes {limit} times. Fix them if they belong to the current work, otherwise report them.\n\n{check_text}"
        )
    }

    fn left_system_message(limit: u32) -> String {
        format!(
            "excuse: coverage problems remain after rejecting the changes {limit} times; run excuse check to see them"
        )
    }

    struct Project {
        tmp: TestDir,
        uid: u32,
        options: CheckHookOptions,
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

        // The setup of spec 021: 5 blocks, an unchanged tree and errors let the agent go.
        fn around(tmp: TestDir) -> Project {
            tmp.dir("temp");
            let uid = fs::metadata(tmp.path(""))
                .expect("reading the test directory")
                .uid();
            let options = CheckHookOptions {
                cwd: tmp.path("proj"),
                exfile: None,
                temp_dir: tmp.path("temp"),
                uid,
                git: "git".to_string(),
                max_blocks: MaxBlocks::Limit(5),
                on_unchanged: OnUnchanged::Release,
                on_error: OnError::Release,
                tool: None,
            };
            Project { tmp, uid, options }
        }

        fn max_blocks(mut self, max_blocks: MaxBlocks) -> Project {
            self.options.max_blocks = max_blocks;
            self
        }

        fn on_unchanged(mut self, on_unchanged: OnUnchanged) -> Project {
            self.options.on_unchanged = on_unchanged;
            self
        }

        fn on_error(mut self, on_error: OnError) -> Project {
            self.options.on_error = on_error;
            self
        }

        fn cwd(&self) -> String {
            self.tmp.path("proj")
        }

        fn root(&self) -> String {
            self.tmp.path(&format!("temp/excuse-{}", self.uid))
        }

        fn session(&self, id: &str) -> String {
            format!("{}/claude-code/{id}", self.root())
        }

        // As the text output gives it: relative to the project.
        fn shown_session(&self) -> String {
            format!("../temp/excuse-{}/claude-code/abc", self.uid)
        }

        fn agent_dir(&self, agent: &str) -> String {
            format!("{}/agents/{agent}", self.session("abc"))
        }

        fn hook_with(&self, options: &CheckHookOptions, input: &str) -> CheckHookAnswer {
            check_hook(options, &mut input.as_bytes(), &mut |_| {})
        }

        fn hook(&self, input: &str) -> CheckHookAnswer {
            self.hook_with(&self.options, input)
        }

        // A turn end after a prompt of the user.
        fn stop(&self) -> CheckHookAnswer {
            self.hook(&stop_input("abc", false))
        }

        // A turn end after a Stop hook sent the agent back to work.
        fn continued_stop(&self) -> CheckHookAnswer {
            self.hook(&stop_input("abc", true))
        }

        // A change of the tree, so that the check runs again.
        fn change_tree(&self) {
            let n = fs::read_dir(self.cwd())
                .expect("listing the project")
                .count();
            self.tmp.file(&format!("proj/work{n}.txt"), "work\n");
        }

        fn blocks_file(&self) -> String {
            format!("{}/blocks", self.session("abc"))
        }

        fn record_file(&self) -> String {
            format!("{}/tree-state", self.session("abc"))
        }

        fn result_file(&self) -> String {
            format!("{}/last-result", self.session("abc"))
        }

        fn prepare_session(&self) {
            fs::create_dir_all(self.session("abc")).expect("creating the session directory");
            fs::set_permissions(self.root(), fs::Permissions::from_mode(0o700))
                .expect("setting the mode");
        }

        fn set_blocks(&self, content: &str) {
            self.prepare_session();
            fs::write(self.blocks_file(), content).expect("writing the count of blocks");
        }

        fn blocks(&self) -> String {
            fs::read_to_string(self.blocks_file()).expect("reading the count of blocks")
        }

        fn runs(&self) -> usize {
            fs::read_to_string(self.tmp.path("runs.log"))
                .map(|text| text.lines().count())
                .unwrap_or(0)
        }

        fn mailbox(&self) -> String {
            format!("{}/mailbox", self.session("abc"))
        }

        fn post(&self, message: &str) {
            self.prepare_session();
            mailbox::post(&self.mailbox(), message).expect("posting a message");
        }

        fn messages(&self) -> Vec<String> {
            mailbox::take(&self.mailbox()).expect("taking the messages")
        }

        // A session directory prepared by hand, that the hook cannot write to.
        fn read_only_session(&self) -> Locked {
            self.prepare_session();
            Locked::read_only(&self.session("abc"))
        }

        // The text output of the check of the tree as it is, from the report the
        // coverage command left: an independent run of `check`.
        fn check_text(&self, cwd: &str) -> String {
            let options = crate::check::CheckOptions {
                cwd: cwd.to_string(),
                exfile: None,
                run_coverage: false,
            };
            let response = check(&options, &mut |_| {}).expect("checking the project");
            render_check(&response).trim_end_matches('\n').to_string()
        }

        fn problems_reason(&self, line: &str) -> String {
            format!(
                "{PROBLEMS_INTRO}\n{line}\n\n{}",
                self.check_text(&self.cwd())
            )
        }

        fn repeated_reason(&self, line: &str) -> String {
            format!(
                "{PROBLEMS_INTRO}\n{REPEATED_PROBLEMS}\n{line}\n\n{}",
                self.check_text(&self.cwd())
            )
        }
    }

    fn sent_back(reason: String) -> CheckHookAnswer {
        CheckHookAnswer {
            send_back: Some(SendBack {
                event: HookEvent::Stop,
                reason,
            }),
            system_message: None,
        }
    }

    fn told(message: impl Into<String>) -> CheckHookAnswer {
        CheckHookAnswer {
            send_back: None,
            system_message: Some(message.into()),
        }
    }

    fn reason_of(answer: &CheckHookAnswer) -> &str {
        &answer
            .send_back
            .as_ref()
            .unwrap_or_else(|| panic!("expected the agent sent back, got {answer:?}"))
            .reason
    }

    fn message_of(answer: &CheckHookAnswer) -> &str {
        answer
            .system_message
            .as_deref()
            .unwrap_or_else(|| panic!("expected a system message, got {answer:?}"))
    }

    fn no_answer() -> CheckHookAnswer {
        CheckHookAnswer::default()
    }

    mod outcomes {
        use super::*;

        #[test]
        fn problems_send_the_agent_back() {
            let project = Project::in_repo(COVERAGE, "");
            let answer = project.stop();
            assert_eq!(
                answer,
                sent_back(
                    project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
                )
            );
            assert_eq!(project.runs(), 1);
            assert_eq!(project.messages(), Vec::<String>::new());
        }

        #[test]
        fn the_reason_holds_the_limits_of_the_frontmatter() {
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
            let answer = project.stop();
            let reason = reason_of(&answer);
            assert_eq!(
                reason,
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
            );
            assert!(!reason.contains("lib/a.ex:2-3"), "{reason}");
        }

        #[test]
        fn a_check_without_problems_gives_no_answer() {
            let project = Project::in_repo(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
            assert_eq!(project.stop(), no_answer());
            assert_eq!(project.runs(), 1);
            assert_eq!(project.messages(), Vec::<String>::new());
        }

        #[test]
        fn a_failed_coverage_command_tells_the_user_and_posts_a_message() {
            let project = Project::in_repo(FAILING, "");
            assert_eq!(project.stop(), told(FAILED_3_MESSAGE));
            assert_eq!(project.messages(), [format!("{ERROR_INTRO}\n\n{FAILED_3}")]);
        }

        #[test]
        fn a_report_not_updated_posts_the_end_of_the_output() {
            let project = Project::in_repo("echo coverage written to other/lcov.info", "");
            assert_eq!(
                project.stop(),
                told(
                    "excuse: the coverage command did not write the coverage report cover/lcov.info\n\nhow to fix it:\n  excuse explain coverage_report_not_updated"
                )
            );
            assert_eq!(
                project.messages(),
                [format!(
                    "{ERROR_INTRO}\n\nerror: the coverage command did not write the coverage report cover/lcov.info\n\nhow to fix it:\n  excuse explain coverage_report_not_updated\n\nEnd of the output of the coverage command:\ncoverage written to other/lcov.info"
                )]
            );
        }

        #[test]
        fn only_the_end_of_a_long_output_is_posted() {
            let project = Project::in_repo("seq 1 50; exit 3", "");
            assert_eq!(project.stop(), told(FAILED_3_MESSAGE));
            let kept: Vec<String> = (31..=50).map(|n| n.to_string()).collect();
            assert_eq!(
                project.messages(),
                [format!(
                    "{ERROR_INTRO}\n\nerror: the coverage command failed with exit code 3\n\nhow to fix it:\n  excuse explain coverage_command_failed\n\nEnd of the output of the coverage command:\n\u{2026} 30 earlier lines left out\n{}",
                    kept.join("\n")
                )]
            );
        }

        #[test]
        fn a_project_without_an_excuse_file_tells_the_user_and_posts_a_message() {
            let tmp = TestDir::new();
            committed_repo(&tmp, "proj", &[("lib/a.ex", SOURCE)]);
            let project = Project::around(tmp);
            assert_eq!(
                project.stop(),
                told(
                    "excuse: no test-excuses.txt found in . or its parent directories\n\nhow to fix it:\n  excuse explain excuse_file_not_found"
                )
            );
            assert_eq!(
                project.messages(),
                [format!(
                    "{ERROR_INTRO}\n\nerror: no test-excuses.txt found in . or its parent directories\n\nhow to fix it:\n  excuse explain excuse_file_not_found"
                )]
            );
        }

        #[test]
        fn the_check_runs_from_a_subdirectory_of_the_project() {
            let project = Project::in_repo(COVERAGE, "");
            let mut options = project.options.clone();
            options.cwd = project.tmp.dir("proj/lib");
            let answer = project.hook_with(&options, &stop_input("abc", false));
            assert_eq!(
                reason_of(&answer),
                format!(
                    "{PROBLEMS_INTRO}\n{} {WAY_OUT_RELEASE}\n\n{}",
                    count_line(1, 5),
                    project.check_text(&options.cwd)
                )
            );
            assert!(reason_of(&answer).contains("a.ex:2-3"));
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
            let mut options = project.options.clone();
            options.exfile = Some("other-excuses.txt".to_string());
            assert_eq!(
                project.hook_with(&options, &stop_input("abc", false)),
                no_answer()
            );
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
            let input = stop_input("abc", false);
            check_hook(&project.options, &mut input.as_bytes(), &mut |warning| {
                warnings.push(warning)
            });
            assert_eq!(
                warnings,
                [Warning::UnknownFrontmatterKey {
                    key: "foo".to_string()
                }]
            );
        }
    }

    mod the_count_line {
        use super::*;

        #[test]
        fn counts_down_the_times_the_agent_is_sent_back() {
            let project = Project::in_repo(COVERAGE, "");
            let lines = [
                "You were sent back 1 of 5 times, at most 4 more times.",
                "You were sent back 2 of 5 times, at most 3 more times.",
                "You were sent back 3 of 5 times, at most 2 more times.",
                "You were sent back 4 of 5 times, at most 1 more time.",
                "You were sent back 5 of 5 times, this is the last time.",
            ];
            for (n, line) in lines.iter().enumerate() {
                let answer = if n == 0 {
                    project.stop()
                } else {
                    project.change_tree();
                    project.continued_stop()
                };
                assert_eq!(
                    answer,
                    sent_back(project.problems_reason(&format!("{line} {WAY_OUT_RELEASE}"))),
                    "time {}",
                    n + 1
                );
            }
            assert_eq!(project.runs(), 5);
        }

        #[test]
        fn follows_the_limit_of_the_options() {
            let project = Project::in_repo(COVERAGE, "").max_blocks(MaxBlocks::Limit(2));
            assert_eq!(
                reason_of(&project.stop()),
                project.problems_reason(&format!(
                    "You were sent back 1 of 2 times, at most 1 more time. {WAY_OUT_RELEASE}"
                ))
            );
        }

        #[test]
        fn a_limit_of_1_is_the_last_time_at_once() {
            let project = Project::in_repo(COVERAGE, "").max_blocks(MaxBlocks::Limit(1));
            assert_eq!(
                reason_of(&project.stop()),
                project.problems_reason(&format!(
                    "You were sent back 1 of 1 times, this is the last time. {WAY_OUT_RELEASE}"
                ))
            );
        }

        #[test]
        fn without_a_limit_only_the_way_out_is_given() {
            let project = Project::in_repo(COVERAGE, "").max_blocks(MaxBlocks::Infinity);
            assert_eq!(
                reason_of(&project.stop()),
                project.problems_reason(WAY_OUT_RELEASE)
            );
        }

        #[test]
        fn repeating_an_unchanged_tree_changes_the_way_out() {
            let project = Project::in_repo(COVERAGE, "").on_unchanged(OnUnchanged::Repeat);
            assert_eq!(
                reason_of(&project.stop()),
                project.problems_reason(&format!("{} {WAY_OUT_REPEAT}", count_line(1, 5)))
            );
        }

        #[test]
        fn without_a_limit_and_repeating() {
            let project = Project::in_repo(COVERAGE, "")
                .max_blocks(MaxBlocks::Infinity)
                .on_unchanged(OnUnchanged::Repeat);
            assert_eq!(
                reason_of(&project.stop()),
                project.problems_reason(WAY_OUT_REPEAT)
            );
        }
    }

    mod count_of_blocks {
        use super::*;

        fn reach_the_limit(project: &Project, limit: u32) {
            assert_eq!(
                reason_of(&project.stop()),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, limit)))
            );
            for n in 2..=limit {
                project.change_tree();
                assert_eq!(
                    reason_of(&project.continued_stop()),
                    project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(n, limit)))
                );
            }
        }

        #[test]
        fn at_the_limit_the_agent_is_let_go_the_user_told_and_a_message_posted() {
            let project = Project::in_repo(COVERAGE, "").max_blocks(MaxBlocks::Limit(2));
            reach_the_limit(&project, 2);
            project.change_tree();
            assert_eq!(project.continued_stop(), told(left_system_message(2)));
            assert_eq!(
                project.messages(),
                [left_message(2, &project.check_text(&project.cwd()))]
            );
            assert_eq!(project.runs(), 3);
        }

        #[test]
        fn the_posted_message_holds_the_limits_of_the_frontmatter() {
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
            assert_eq!(project.continued_stop(), told(left_system_message(5)));
            let messages = project.messages();
            assert_eq!(
                messages,
                [left_message(5, &project.check_text(&project.cwd()))]
            );
            assert!(!messages[0].contains("lib/a.ex:2-3"), "{messages:?}");
        }

        #[test]
        fn at_the_limit_the_count_stays_and_a_changed_tree_tells_again() {
            let project = Project::in_repo(COVERAGE, "").max_blocks(MaxBlocks::Limit(2));
            reach_the_limit(&project, 2);
            for _ in 0..2 {
                project.change_tree();
                assert_eq!(project.continued_stop(), told(left_system_message(2)));
                assert_eq!(project.messages().len(), 1);
                assert_eq!(project.blocks(), "2");
            }
            assert_eq!(project.continued_stop(), no_answer());
            assert_eq!(project.messages(), Vec::<String>::new());
        }

        #[test]
        fn a_limit_of_0_never_sends_the_agent_back() {
            let project = Project::in_repo(COVERAGE, "").max_blocks(MaxBlocks::Limit(0));
            assert_eq!(project.stop(), told(left_system_message(0)));
            assert_eq!(
                project.messages(),
                [left_message(0, &project.check_text(&project.cwd()))]
            );
        }

        #[test]
        fn without_a_limit_the_agent_is_sent_back_past_the_default_limit() {
            let project = Project::in_repo(COVERAGE, "").max_blocks(MaxBlocks::Infinity);
            assert_eq!(
                reason_of(&project.stop()),
                project.problems_reason(WAY_OUT_RELEASE)
            );
            for _ in 0..21 {
                project.change_tree();
                reason_of(&project.continued_stop());
            }
            assert_eq!(project.messages(), Vec::<String>::new());
        }

        #[test]
        fn a_count_above_the_limit_lets_the_agent_go_and_stays() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("7");
            assert_eq!(project.continued_stop(), told(left_system_message(5)));
            assert_eq!(project.blocks(), "7");
        }

        #[test]
        fn a_continued_turn_goes_on_from_the_recorded_count() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("3");
            assert_eq!(
                reason_of(&project.continued_stop()),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(4, 5)))
            );
            assert_eq!(project.blocks(), "4");
        }

        #[test]
        fn a_prompt_of_the_user_starts_a_new_count() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("5");
            assert_eq!(
                reason_of(&project.stop()),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
            );
        }

        #[test]
        fn the_count_is_reset_even_when_the_check_is_skipped() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            project.set_blocks("5");
            assert_eq!(project.stop(), no_answer());
            assert_eq!(project.blocks(), "0");
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn only_a_true_stop_hook_active_continues_the_turn() {
            let project = Project::in_repo(COVERAGE, "");
            let first =
                || project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)));
            for active in ["false", "null", "1", r#""true""#, "[true]"] {
                project.set_blocks("3");
                project.change_tree();
                let input = format!(
                    r#"{{"session_id":"abc","hook_event_name":"Stop","stop_hook_active":{active}}}"#
                );
                let answer = project.hook(&input);
                assert_eq!(reason_of(&answer), first(), "stop_hook_active: {active}");
            }
            project.set_blocks("3");
            project.change_tree();
            let answer = project.hook(r#"{"session_id":"abc","hook_event_name":"Stop"}"#);
            assert_eq!(reason_of(&answer), first(), "no stop_hook_active");
        }

        #[test]
        fn a_count_that_is_not_a_decimal_number_reads_as_0() {
            let project = Project::in_repo(COVERAGE, "");
            let first =
                || project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)));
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
                let answer = project.continued_stop();
                assert_eq!(reason_of(&answer), first(), "count {content:?}");
            }
        }

        #[test]
        fn a_check_without_problems_resets_the_count() {
            let project = Project::in_repo(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
            project.set_blocks("3");
            assert_eq!(project.continued_stop(), no_answer());
            assert_eq!(project.blocks(), "0");
        }

        #[test]
        fn an_error_that_lets_the_agent_go_leaves_the_count() {
            let project = Project::in_repo(FAILING, "");
            project.set_blocks("3");
            assert_eq!(project.continued_stop(), told(FAILED_3_MESSAGE));
            assert_eq!(project.blocks(), "3");
        }

        #[test]
        fn each_session_has_its_own_count() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("5");
            let answer = project.hook(&stop_input("other", true));
            assert_eq!(
                reason_of(&answer),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
            );
        }
    }

    mod changes_of_the_tree {
        use super::*;

        #[test]
        fn released_an_unchanged_tree_gives_no_answer() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            assert_eq!(project.continued_stop(), no_answer());
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_tree_that_was_ok_and_did_not_change_is_skipped() {
            let project = Project::in_repo(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
            project.stop();
            assert_eq!(project.stop(), no_answer());
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_changed_tree_runs_the_check_again() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            project.tmp.file("proj/lib/a.ex", "x\na\nb\nz\n");
            assert_eq!(
                reason_of(&project.continued_stop()),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(2, 5)))
            );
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
            assert_eq!(project.stop(), no_answer());
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn files_the_coverage_command_writes_are_part_of_the_recorded_state() {
            let project = Project::in_repo(&format!("date +%s%N > stamp.txt; {COVERAGE}"), "");
            project.stop();
            assert!(fs::exists(project.tmp.path("proj/stamp.txt")).expect("looking"));
            assert_eq!(project.stop(), no_answer());
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_released_error_is_told_once_per_state_of_the_tree() {
            let project = Project::in_repo(FAILING, "");
            assert_eq!(project.stop(), told(FAILED_3_MESSAGE));
            assert_eq!(project.messages().len(), 1);

            assert_eq!(project.stop(), no_answer());
            assert_eq!(project.messages(), Vec::<String>::new());

            project.tmp.file("proj/lib/a.ex", "x\na\nb\nz\n");
            assert_eq!(project.stop(), told(FAILED_3_MESSAGE));
            assert_eq!(project.messages(), [format!("{ERROR_INTRO}\n\n{FAILED_3}")]);
        }

        #[test]
        fn each_session_has_its_own_record() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            let other = project.hook(&stop_input("other", false));
            assert!(other.send_back.is_some(), "{other:?}");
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
            assert!(project.stop().send_back.is_some());
            assert_eq!(project.stop(), no_answer());
            assert_eq!(project.runs(), 1);
        }
    }

    mod repeated_results {
        use super::*;

        fn repeating(command: &str, entries: &str) -> Project {
            Project::in_repo(command, entries).on_unchanged(OnUnchanged::Repeat)
        }

        #[test]
        fn an_unchanged_tree_gets_the_problems_again_without_running_the_check() {
            let project = repeating(COVERAGE, "");
            project.stop();
            assert_eq!(
                project.continued_stop(),
                sent_back(
                    project.repeated_reason(&format!("{} {WAY_OUT_REPEAT}", count_line(2, 5)))
                )
            );
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_repeated_result_counts_and_stops_silently_at_the_limit() {
            let project = repeating(COVERAGE, "").max_blocks(MaxBlocks::Limit(2));
            project.stop();
            assert_eq!(
                reason_of(&project.continued_stop()),
                project.repeated_reason(&format!("{} {WAY_OUT_REPEAT}", count_line(2, 2)))
            );
            assert_eq!(project.continued_stop(), no_answer());
            assert_eq!(project.messages(), Vec::<String>::new());
            assert_eq!(project.blocks(), "2");
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_new_prompt_repeats_the_problems_from_a_new_count() {
            let project = repeating(COVERAGE, "");
            project.stop();
            project.continued_stop();
            assert_eq!(
                reason_of(&project.stop()),
                project.repeated_reason(&format!("{} {WAY_OUT_REPEAT}", count_line(1, 5)))
            );
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn without_a_limit_the_repeated_reason_has_no_count() {
            let project = repeating(COVERAGE, "").max_blocks(MaxBlocks::Infinity);
            project.stop();
            assert_eq!(
                reason_of(&project.continued_stop()),
                project.repeated_reason(WAY_OUT_REPEAT)
            );
        }

        #[test]
        fn a_tree_that_was_ok_gets_no_answer() {
            let project = repeating(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
            project.stop();
            assert_eq!(project.stop(), no_answer());
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_released_error_is_not_told_again() {
            let project = repeating(FAILING, "");
            assert_eq!(project.stop(), told(FAILED_3_MESSAGE));
            assert_eq!(project.messages().len(), 1);
            assert_eq!(project.stop(), no_answer());
            assert_eq!(project.messages(), Vec::<String>::new());
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_blocked_error_is_given_again() {
            let project = repeating(FAILING, "").on_error(OnError::Block);
            project.stop();
            assert_eq!(
                project.continued_stop(),
                sent_back(format!(
                    "{ERROR_INTRO}\n{REPEATED_ERROR}\n{}\n\n{FAILED_3}",
                    count_line(2, 5)
                ))
            );
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_changed_tree_runs_the_check_and_is_not_a_repetition() {
            let project = repeating(COVERAGE, "");
            project.stop();
            project.change_tree();
            assert_eq!(
                reason_of(&project.continued_stop()),
                project.problems_reason(&format!("{} {WAY_OUT_REPEAT}", count_line(2, 5)))
            );
            assert_eq!(project.runs(), 2);
        }

        #[test]
        fn a_result_fixed_since_by_a_change_is_not_repeated() {
            let project = repeating(COVERAGE, "");
            project.stop();
            project.tmp.file(
                "proj/test-excuses.txt",
                excuse_file(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n")),
            );
            assert_eq!(project.continued_stop(), no_answer());
            assert_eq!(project.runs(), 2);
        }

        #[test]
        fn each_agent_has_its_own_result() {
            let project = repeating(COVERAGE, "");
            project.stop();
            let answer = project.hook(&subagent_input("a1", false));
            assert_eq!(
                reason_of(&answer),
                project.problems_reason(&format!("{} {WAY_OUT_REPEAT}", count_line(1, 5)))
            );
            assert_eq!(project.runs(), 2);
        }

        #[test]
        fn a_missing_saved_result_runs_the_check_again() {
            let project = repeating(COVERAGE, "");
            project.stop();
            fs::remove_file(project.result_file()).expect("removing the result");
            assert_eq!(
                reason_of(&project.continued_stop()),
                project.problems_reason(&format!("{} {WAY_OUT_REPEAT}", count_line(2, 5)))
            );
            assert_eq!(project.runs(), 2);
        }

        #[test]
        fn a_saved_result_that_cannot_be_decoded_runs_the_check_again() {
            let project = repeating(COVERAGE, "");
            project.stop();
            for (n, saved) in [
                &b"maybe\nsomething"[..],
                b"problems",
                b"",
                b"\xff\xfe\nproblems",
            ]
            .iter()
            .enumerate()
            {
                fs::write(project.result_file(), saved).expect("writing the result");
                let answer = project.continued_stop();
                assert_eq!(
                    reason_of(&answer),
                    project.problems_reason(&format!(
                        "{} {WAY_OUT_REPEAT}",
                        count_line(n as u32 + 2, 5)
                    )),
                    "{saved:?}"
                );
                assert_eq!(project.runs(), n + 2, "{saved:?}");
            }
        }

        #[test]
        fn a_saved_result_that_cannot_be_read_lets_the_agent_go() {
            let project = repeating(COVERAGE, "");
            project.stop();
            assert!(
                fs::exists(project.result_file()).expect("looking"),
                "the result is saved"
            );
            fs::remove_file(project.result_file()).expect("removing the result");
            fs::create_dir(project.result_file()).expect("a directory in place of the result");
            let answer = project.continued_stop();
            assert!(answer.send_back.is_none(), "{answer:?}");
            let message = message_of(&answer);
            assert!(
                message.starts_with(&format!(
                    "excuse: cannot use the state of the hook at {}/last-result\n  caused by: ",
                    project.shown_session()
                )),
                "{message}"
            );
            assert_eq!(project.runs(), 1);
        }
    }

    mod errors_sent_back {
        use super::*;

        fn blocking(command: &str) -> Project {
            Project::in_repo(command, "").on_error(OnError::Block)
        }

        #[test]
        fn a_failed_coverage_command_sends_the_agent_back_with_the_error() {
            let project = blocking(FAILING);
            assert_eq!(
                project.stop(),
                sent_back(format!("{ERROR_INTRO}\n{}\n\n{FAILED_3}", count_line(1, 5)))
            );
            assert_eq!(project.messages(), Vec::<String>::new());
            assert_eq!(project.blocks(), "1");
        }

        #[test]
        fn without_a_limit_the_reason_has_no_count() {
            let project = blocking(FAILING).max_blocks(MaxBlocks::Infinity);
            assert_eq!(
                project.stop(),
                sent_back(format!("{ERROR_INTRO}\n\n{FAILED_3}"))
            );
        }

        #[test]
        fn a_missing_excuse_file_sends_the_agent_back() {
            let tmp = TestDir::new();
            committed_repo(&tmp, "proj", &[("lib/a.ex", SOURCE)]);
            let project = Project::around(tmp).on_error(OnError::Block);
            assert_eq!(
                project.stop(),
                sent_back(format!(
                    "{ERROR_INTRO}\n{}\n\nerror: no test-excuses.txt found in . or its parent directories\n\nhow to fix it:\n  excuse explain excuse_file_not_found",
                    count_line(1, 5)
                ))
            );
        }

        #[test]
        fn errors_and_problems_share_the_count() {
            let project = blocking(FAILING);
            project.stop();
            project
                .tmp
                .file("proj/test-excuses.txt", excuse_file(COVERAGE, ""));
            assert_eq!(
                reason_of(&project.continued_stop()),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(2, 5)))
            );
        }

        #[test]
        fn at_the_limit_an_error_is_handled_as_released() {
            let project = blocking(FAILING).max_blocks(MaxBlocks::Limit(1));
            project.stop();
            project.change_tree();
            assert_eq!(project.continued_stop(), told(FAILED_3_MESSAGE));
            assert_eq!(project.messages(), [format!("{ERROR_INTRO}\n\n{FAILED_3}")]);
            assert_eq!(project.blocks(), "1");
        }

        #[test]
        fn a_check_that_passes_after_an_error_resets_the_count() {
            let project = blocking(FAILING);
            project.stop();
            project.tmp.file(
                "proj/test-excuses.txt",
                excuse_file(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n")),
            );
            assert_eq!(project.continued_stop(), no_answer());
            assert_eq!(project.blocks(), "0");
        }

        #[test]
        fn a_broken_repository_sends_the_agent_back_with_the_git_error() {
            let tmp = TestDir::new();
            tmp.file("proj/lib/a.ex", SOURCE);
            tmp.file("proj/lcov.src", REPORT);
            tmp.file("proj/test-excuses.txt", excuse_file(COVERAGE, ""));
            tmp.dir("proj/.git");
            let project = Project::around(tmp).on_error(OnError::Block);
            let answer = project.stop();
            let reason = reason_of(&answer);
            let start = format!(
                "{ERROR_INTRO}\n{}\n\nerror: git cannot read the working tree\n  caused by: git ",
                count_line(1, 5)
            );
            assert!(reason.starts_with(&start), "{reason}");
            assert_eq!(answer.system_message, None);
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn a_released_git_failure_tells_the_user_and_posts_a_message_each_time() {
            let tmp = TestDir::new();
            tmp.file("proj/lib/a.ex", SOURCE);
            tmp.file("proj/test-excuses.txt", excuse_file(COVERAGE, ""));
            tmp.dir("proj/.git");
            let project = Project::around(tmp);
            for _ in 0..2 {
                let answer = project.stop();
                assert!(answer.send_back.is_none(), "{answer:?}");
                let message = message_of(&answer);
                assert!(
                    message
                        .starts_with("excuse: git cannot read the working tree\n  caused by: git "),
                    "{message}"
                );
                let messages = project.messages();
                assert_eq!(messages.len(), 1, "{messages:?}");
                assert!(
                    messages[0].starts_with(&format!(
                        "{ERROR_INTRO}\n\nerror: git cannot read the working tree\n  caused by: git "
                    )),
                    "{messages:?}"
                );
            }
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn git_that_cannot_run_sends_the_agent_back() {
            let project = blocking(COVERAGE);
            let mut options = project.options.clone();
            options.git = "/nonexistent/git".to_string();
            let answer = project.hook_with(&options, &stop_input("abc", false));
            assert!(
                reason_of(&answer).starts_with(&format!(
                    "{ERROR_INTRO}\n{}\n\nerror: git cannot read the working tree\n  caused by: ",
                    count_line(1, 5)
                )),
                "{answer:?}"
            );
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn invalid_input_lets_the_agent_go_and_is_posted_when_the_session_is_known() {
            let project = blocking(COVERAGE);
            assert_eq!(
                project.hook(r#"{"session_id":"abc"}"#),
                told(
                    "excuse: invalid input from Claude Code\n  caused by: no hook_event_name string\n\nhow to fix it:\n  excuse explain hook_input_invalid"
                )
            );
            assert_eq!(
                project.messages(),
                [format!(
                    "{ERROR_INTRO}\n\nerror: invalid input from Claude Code\n  caused by: no hook_event_name string\n\nhow to fix it:\n  excuse explain hook_input_invalid"
                )]
            );
            assert_eq!(
                project.hook(r#"{"session_id":"a b","hook_event_name":"Stop"}"#),
                told(
                    "excuse: invalid input from Claude Code\n  caused by: session_id must be 1 to 128 ASCII letters, digits, - or _\n\nhow to fix it:\n  excuse explain hook_input_invalid"
                )
            );
            assert_eq!(project.messages(), Vec::<String>::new());
            assert_eq!(project.runs(), 0);
        }
    }

    mod messages_of_the_mailbox {
        use super::*;

        #[test]
        fn the_main_agent_sent_back_gets_the_waiting_messages() {
            let project = Project::in_repo(COVERAGE, "");
            project.post("first");
            project.post("second\r\n\n");
            let answer = project.stop();
            assert_eq!(
                answer,
                sent_back(format!(
                    "{}\n\nfirst\n\nsecond",
                    project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
                ))
            );
            assert_eq!(project.messages(), Vec::<String>::new());
        }

        #[test]
        fn an_empty_message_is_a_message() {
            let project = Project::in_repo(COVERAGE, "");
            project.post("");
            assert_eq!(
                reason_of(&project.stop()),
                format!(
                    "{}\n\n",
                    project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
                )
            );
        }

        #[test]
        fn a_repeated_send_back_gets_them_too() {
            let project = Project::in_repo(COVERAGE, "").on_unchanged(OnUnchanged::Repeat);
            project.stop();
            project.post("news");
            assert_eq!(
                reason_of(&project.continued_stop()),
                format!(
                    "{}\n\nnews",
                    project.repeated_reason(&format!("{} {WAY_OUT_REPEAT}", count_line(2, 5)))
                )
            );
        }

        #[test]
        fn an_error_sent_back_gets_them_too() {
            let project = Project::in_repo(FAILING, "").on_error(OnError::Block);
            project.post("news");
            assert_eq!(
                reason_of(&project.stop()),
                format!("{ERROR_INTRO}\n{}\n\n{FAILED_3}\n\nnews", count_line(1, 5))
            );
        }

        #[test]
        fn an_agent_let_go_leaves_them() {
            let project = Project::in_repo(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
            project.post("news");
            assert_eq!(project.stop(), no_answer());
            assert_eq!(project.messages(), ["news"]);
        }

        #[test]
        fn a_subagent_sent_back_leaves_them() {
            let project = Project::in_repo(COVERAGE, "");
            project.post("news");
            let answer = project.hook(&subagent_input("a1", false));
            assert_eq!(
                reason_of(&answer),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
            );
            assert_eq!(project.messages(), ["news"]);
        }

        #[test]
        fn messages_that_cannot_be_taken_stay_and_the_user_is_told() {
            let project = Project::in_repo(COVERAGE, "");
            project.post("news");
            let locked = Locked::new(&project.mailbox());
            let answer = project.stop();
            drop(locked);
            assert_eq!(
                reason_of(&answer),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
            );
            let message = message_of(&answer);
            assert!(
                message.starts_with(&format!(
                    "excuse: cannot use the state of the hook at {}/mailbox\n  caused by: ",
                    project.shown_session()
                )),
                "{message}"
            );
            assert_eq!(project.messages(), ["news"]);
        }
    }

    mod input {
        use super::*;

        fn invalid(cause: &str) -> CheckHookAnswer {
            told(format!(
                "excuse: invalid input from Claude Code\n  caused by: {cause}\n\nhow to fix it:\n  excuse explain hook_input_invalid"
            ))
        }

        #[test]
        fn the_event_must_be_given() {
            let project = Project::in_repo(COVERAGE, "");
            for input in [
                r#"{"session_id":"abc"}"#,
                r#"{"session_id":"abc","hook_event_name":null}"#,
                r#"{"session_id":"abc","hook_event_name":["Stop"]}"#,
            ] {
                assert_eq!(
                    project.hook(input),
                    invalid("no hook_event_name string"),
                    "{input}"
                );
            }
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn other_events_send_the_agent_back_in_the_common_format() {
            let project = Project::in_repo(COVERAGE, "").max_blocks(MaxBlocks::Limit(10));
            for (n, event) in [
                "SubagentStop",
                "PostToolUse",
                "UserPromptSubmit",
                "SessionStart",
                "stop",
                "Stop ",
                "",
            ]
            .iter()
            .enumerate()
            {
                project.change_tree();
                let input = format!(
                    r#"{{"session_id":"abc","hook_event_name":"{event}","stop_hook_active":false}}"#
                );
                assert_eq!(
                    project.hook(&input),
                    CheckHookAnswer {
                        send_back: Some(SendBack {
                            event: HookEvent::Other,
                            reason: project.problems_reason(&format!(
                                "{} {WAY_OUT_RELEASE}",
                                count_line(n as u32 + 1, 10)
                            )),
                        }),
                        system_message: None,
                    },
                    "{event:?}"
                );
            }
            assert_eq!(project.runs(), 7);
        }

        #[test]
        fn stop_hook_active_only_starts_a_new_count_for_stop() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("3");
            let input = r#"{"session_id":"abc","agent_id":"a1","hook_event_name":"SubagentStop","stop_hook_active":false}"#;
            project.hook(input);
            project.change_tree();
            assert_eq!(
                reason_of(&project.hook(input)),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(2, 5)))
            );
            project.change_tree();
            assert_eq!(
                reason_of(&project.continued_stop()),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(4, 5)))
            );
        }

        #[test]
        fn an_event_that_ignores_blocks_is_set_up_with_a_limit_of_0() {
            let project = Project::in_repo(COVERAGE, "").max_blocks(MaxBlocks::Limit(0));
            assert_eq!(
                project.hook(r#"{"session_id":"abc","hook_event_name":"SessionStart"}"#),
                told(left_system_message(0))
            );
            assert_eq!(
                project.messages(),
                [left_message(0, &project.check_text(&project.cwd()))]
            );
        }

        #[test]
        fn the_session_id_is_checked_as_for_every_hook() {
            let project = Project::in_repo(COVERAGE, "");
            assert_eq!(
                project.hook(r#"{"hook_event_name":"Stop"}"#),
                invalid("no session_id string")
            );
            assert_eq!(
                project.hook("not json"),
                invalid(&format!("not JSON: {}", json_error(b"not json")))
            );
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn agent_ids_that_cannot_be_a_path_segment() {
            let project = Project::in_repo(COVERAGE, "");
            let long = "a".repeat(129);
            for agent in [
                r#""""#.to_string(),
                r#""a/b""#.to_string(),
                r#""..""#.to_string(),
                r#""a b""#.to_string(),
                r#""é""#.to_string(),
                format!(r#""{long}""#),
                "5".to_string(),
            ] {
                let input = format!(
                    r#"{{"session_id":"abc","agent_id":{agent},"hook_event_name":"Stop"}}"#
                );
                assert_eq!(
                    project.hook(&input),
                    invalid("agent_id must be 1 to 128 ASCII letters, digits, - or _"),
                    "{agent}"
                );
            }
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn agent_ids_of_1_to_128_letters_digits_dashes_and_underscores() {
            let project = Project::in_repo(COVERAGE, "");
            for agent in ["a", "a042689a2d40e49b8", "A-_9", &"z".repeat(128)] {
                let answer = project.hook(&subagent_input(agent, false));
                assert!(answer.send_back.is_some(), "{agent}: {answer:?}");
                assert!(
                    fs::exists(format!("{}/tree-state", project.agent_dir(agent)))
                        .expect("looking"),
                    "{agent}"
                );
            }
        }

        #[test]
        fn input_without_a_valid_session_creates_nothing() {
            let project = Project::in_repo(COVERAGE, "");
            for input in [
                r#"{"hook_event_name":"Stop"}"#,
                r#"{"session_id":"..","hook_event_name":"Stop"}"#,
                "not json",
            ] {
                project.hook(input);
                assert!(!fs::exists(project.root()).expect("looking"), "{input}");
            }
        }

        #[test]
        fn invalid_input_with_a_refused_session_directory_tells_both() {
            let project = Project::in_repo(COVERAGE, "");
            fs::create_dir_all(project.root()).expect("creating the user directory");
            fs::set_permissions(project.root(), fs::Permissions::from_mode(0o777))
                .expect("setting the mode");
            assert_eq!(
                project.hook(r#"{"session_id":"abc"}"#),
                told(format!(
                    "excuse: invalid input from Claude Code\n  caused by: no hook_event_name string\n\nhow to fix it:\n  excuse explain hook_input_invalid\n\nexcuse: cannot use the state of the hook at ../temp/excuse-{}\n  caused by: can be written by other users\n\nhow to fix it:\n  excuse explain hook_state_unusable",
                    project.uid
                ))
            );
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn invalid_input_that_cannot_be_posted_tells_both() {
            let project = Project::in_repo(COVERAGE, "");
            let _locked = project.read_only_session();
            let answer = project.hook(r#"{"session_id":"abc"}"#);
            assert!(answer.send_back.is_none(), "{answer:?}");
            let message = message_of(&answer);
            assert!(
                message.starts_with(&format!(
                    "excuse: invalid input from Claude Code\n  caused by: no hook_event_name string\n\nhow to fix it:\n  excuse explain hook_input_invalid\n\nexcuse: cannot use the state of the hook at {}/mailbox\n  caused by: ",
                    project.shown_session()
                )),
                "{message}"
            );
        }

        #[test]
        fn an_invalid_agent_id_is_posted_to_the_session_mailbox() {
            let project = Project::in_repo(COVERAGE, "");
            project.hook(r#"{"session_id":"abc","agent_id":"a/b","hook_event_name":"Stop"}"#);
            assert_eq!(
                project.messages(),
                [format!(
                    "{ERROR_INTRO}\n\nerror: invalid input from Claude Code\n  caused by: agent_id must be 1 to 128 ASCII letters, digits, - or _\n\nhow to fix it:\n  excuse explain hook_input_invalid"
                )]
            );
            assert!(!fs::exists(format!("{}/agents", project.session("abc"))).expect("looking"));
        }
    }

    mod state_of_each_agent {
        use super::*;

        #[test]
        fn the_main_agent_keeps_its_state_in_the_session_directory() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            assert!(fs::exists(project.record_file()).expect("looking"));
            assert_eq!(project.blocks(), "1");
            assert!(!fs::exists(format!("{}/agents", project.session("abc"))).expect("looking"));
        }

        #[test]
        fn a_subagent_keeps_its_state_in_a_directory_of_its_own() {
            let project = Project::in_repo(COVERAGE, "");
            project.hook(&subagent_input("a1", false));
            let dir = project.agent_dir("a1");
            assert!(fs::exists(format!("{dir}/tree-state")).expect("looking"));
            assert_eq!(
                fs::read_to_string(format!("{dir}/blocks")).expect("the count"),
                "1"
            );
            assert!(!fs::exists(project.record_file()).expect("looking"));
            assert!(!fs::exists(project.blocks_file()).expect("looking"));
        }

        #[test]
        fn each_agent_has_its_own_record_and_count() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("5");
            project.hook(&stop_input("abc", true));
            let answer = project.hook(&subagent_input("a1", true));
            assert_eq!(
                reason_of(&answer),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
            );
            assert_eq!(project.runs(), 2);
            let other = project.hook(&subagent_input("a2", true));
            assert!(other.send_back.is_some(), "{other:?}");
            assert_eq!(project.runs(), 3);
        }

        #[test]
        fn a_subagent_let_go_at_the_limit_posts_to_the_session_mailbox() {
            let project = Project::in_repo(COVERAGE, "").max_blocks(MaxBlocks::Limit(0));
            assert_eq!(
                project.hook(&subagent_input("a1", false)),
                told(left_system_message(0))
            );
            assert_eq!(
                project.messages(),
                [left_message(0, &project.check_text(&project.cwd()))]
            );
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
            let project = Project::around(tmp).on_error(OnError::Block);
            for _ in 0..2 {
                assert_eq!(project.stop(), no_answer());
            }
            assert_eq!(project.runs(), 0);
            assert!(!fs::exists(project.root()).expect("looking"));
        }
    }

    mod state_that_cannot_be_used {
        use super::*;

        fn assert_unusable(answer: &CheckHookAnswer, path: &str) {
            assert!(answer.send_back.is_none(), "{answer:?}");
            let message = message_of(answer);
            assert!(
                message.starts_with(&format!(
                    "excuse: cannot use the state of the hook at {path}\n  caused by: "
                )),
                "{message}"
            );
        }

        #[test]
        fn a_refused_session_directory_lets_the_agent_go() {
            let project = Project::in_repo(COVERAGE, "").on_error(OnError::Block);
            fs::create_dir_all(project.root()).expect("creating the user directory");
            fs::set_permissions(project.root(), fs::Permissions::from_mode(0o777))
                .expect("setting the mode");
            let answer = project.stop();
            assert_unusable(&answer, &format!("../temp/excuse-{}", project.uid));
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn a_count_that_cannot_be_read_lets_the_agent_go_and_posts_a_message() {
            let project = Project::in_repo(COVERAGE, "").on_error(OnError::Block);
            project.prepare_session();
            fs::create_dir(project.blocks_file()).expect("a directory in place of the count");
            let answer = project.continued_stop();
            assert_unusable(&answer, &format!("{}/blocks", project.shown_session()));
            assert_eq!(project.runs(), 0);
            let messages = project.messages();
            assert_eq!(messages.len(), 1, "{messages:?}");
            assert!(
                messages[0].starts_with(&format!(
                    "{ERROR_INTRO}\n\nerror: cannot use the state of the hook at {}/blocks\n  caused by: ",
                    project.shown_session()
                )),
                "{messages:?}"
            );
        }

        #[test]
        fn a_count_that_cannot_be_reset_lets_the_agent_go() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("3");
            let _locked = project.read_only_session();
            let answer = project.stop();
            assert_unusable(&answer, &format!("{}/blocks", project.shown_session()));
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn a_count_of_0_needs_no_reset() {
            let project = Project::in_repo(COVERAGE, "");
            project.set_blocks("0");
            project.stop();
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_recorded_state_that_cannot_be_read_lets_the_agent_go() {
            let project = Project::in_repo(COVERAGE, "");
            project.stop();
            fs::remove_file(project.record_file()).expect("removing the record");
            fs::create_dir(project.record_file()).expect("a directory in place of the record");
            project.change_tree();
            let answer = project.continued_stop();
            assert_unusable(&answer, &format!("{}/tree-state", project.shown_session()));
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_state_that_cannot_be_recorded_after_the_check_lets_the_agent_go() {
            let project = Project::in_repo(COVERAGE, "").on_error(OnError::Block);
            let _locked = project.read_only_session();
            let answer = project.stop();
            assert!(answer.send_back.is_none(), "{answer:?}");
            let message = message_of(&answer);
            assert!(
                message.starts_with(&format!(
                    "excuse: cannot use the state of the hook at {}/",
                    project.shown_session()
                )),
                "{message}"
            );
            assert_eq!(project.runs(), 1);
        }
    }

    mod git_failing_after_the_check {
        use super::*;

        #[test]
        fn a_repository_removed_by_the_coverage_command_records_nothing() {
            let project = Project::in_repo(&format!("rm -rf .git; {COVERAGE}"), "");
            let answer = project.stop();
            assert_eq!(
                answer,
                sent_back(
                    project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
                )
            );
            assert!(!fs::exists(project.record_file()).expect("looking"));
        }

        #[test]
        fn a_repository_broken_by_the_coverage_command_keeps_the_problems() {
            let project = Project::in_repo(&format!("rm -rf .git && mkdir .git; {COVERAGE}"), "");
            let answer = project.stop();
            assert_eq!(
                reason_of(&answer),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
            );
            let message = message_of(&answer);
            assert!(
                message.starts_with("excuse: git cannot read the working tree\n  caused by: git "),
                "{message}"
            );
            assert!(!fs::exists(project.record_file()).expect("looking"));
        }

        #[test]
        fn the_git_failure_is_also_posted() {
            let project = Project::in_repo(&format!("rm -rf .git && mkdir .git; {COVERAGE}"), "");
            project.stop();
            let messages = project.messages();
            assert_eq!(messages.len(), 1, "{messages:?}");
            assert!(
                messages[0].starts_with(&format!(
                    "{ERROR_INTRO}\n\nerror: git cannot read the working tree\n  caused by: git "
                )),
                "{messages:?}"
            );
        }
    }

    mod pre_tool_use {
        use super::*;

        const HANDBACK: &str = "SubagentHandback";

        fn tool_input(tool: &str, agent: Option<&str>) -> String {
            let agent = agent
                .map(|agent| format!(r#""agent_id":"{agent}","agent_type":"implementer","#))
                .unwrap_or_default();
            format!(
                r#"{{"session_id":"abc",{agent}"hook_event_name":"PreToolUse","tool_name":"{tool}","tool_input":{{"message":"FINISHED"}}}}"#
            )
        }

        fn gate(command: &str, entries: &str) -> Project {
            let mut project = Project::in_repo(command, entries);
            project.options.tool = Some(HANDBACK.to_string());
            project
        }

        fn denied(reason: String) -> CheckHookAnswer {
            CheckHookAnswer {
                send_back: Some(SendBack {
                    event: HookEvent::PreToolUse,
                    reason,
                }),
                system_message: None,
            }
        }

        fn handback(project: &Project) -> CheckHookAnswer {
            project.hook(&tool_input(HANDBACK, Some("a1")))
        }

        fn agent_blocks(project: &Project) -> String {
            fs::read_to_string(format!("{}/blocks", project.agent_dir("a1")))
                .expect("reading the count of blocks")
        }

        fn set_agent_blocks(project: &Project, content: &str) {
            project.prepare_session();
            fs::create_dir_all(project.agent_dir("a1")).expect("creating the agent directory");
            fs::write(format!("{}/blocks", project.agent_dir("a1")), content)
                .expect("writing the count of blocks");
        }

        fn invalid(cause: &str) -> CheckHookAnswer {
            told(format!(
                "excuse: invalid input from Claude Code\n  caused by: {cause}\n\nhow to fix it:\n  excuse explain hook_input_invalid"
            ))
        }

        fn invalid_message(cause: &str) -> String {
            format!(
                "{ERROR_INTRO}\n\nerror: invalid input from Claude Code\n  caused by: {cause}\n\nhow to fix it:\n  excuse explain hook_input_invalid"
            )
        }

        #[test]
        fn problems_deny_the_call() {
            let project = gate(COVERAGE, "");
            assert_eq!(
                handback(&project),
                denied(project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5))))
            );
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn a_check_without_problems_lets_the_call_through() {
            let project = gate(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
            assert_eq!(handback(&project), no_answer());
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn an_error_denies_the_call_under_block() {
            let project = gate(FAILING, "").on_error(OnError::Block);
            assert_eq!(
                handback(&project),
                denied(format!("{ERROR_INTRO}\n{}\n\n{FAILED_3}", count_line(1, 5)))
            );
        }

        #[test]
        fn an_unchanged_tree_is_denied_again_without_running_the_check() {
            let project = gate(FAILING, "")
                .on_error(OnError::Block)
                .on_unchanged(OnUnchanged::Repeat);
            handback(&project);
            assert_eq!(
                handback(&project),
                denied(format!(
                    "{ERROR_INTRO}\n{REPEATED_ERROR}\n{}\n\n{FAILED_3}",
                    count_line(2, 5)
                ))
            );
            assert_eq!(project.runs(), 1);
        }

        #[test]
        fn stop_hook_active_is_not_read() {
            let project = gate(COVERAGE, "");
            set_agent_blocks(&project, "3");
            let input = format!(
                r#"{{"session_id":"abc","agent_id":"a1","hook_event_name":"PreToolUse","tool_name":"{HANDBACK}","stop_hook_active":false}}"#
            );
            assert_eq!(
                reason_of(&project.hook(&input)),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(4, 5)))
            );
            assert_eq!(agent_blocks(&project), "4");
        }

        #[test]
        fn only_a_passing_check_resets_the_count() {
            let project = gate(COVERAGE, &format!("lib/a.ex:2-3 {A_B} a reason\n"));
            set_agent_blocks(&project, "3");
            assert_eq!(handback(&project), no_answer());
            assert_eq!(agent_blocks(&project), "0");
        }

        #[test]
        fn at_the_limit_the_call_goes_through_and_the_main_agent_is_told() {
            let project = gate(COVERAGE, "").max_blocks(MaxBlocks::Limit(1));
            handback(&project);
            project.change_tree();
            assert_eq!(handback(&project), told(left_system_message(1)));
            assert_eq!(
                project.messages(),
                [left_message(1, &project.check_text(&project.cwd()))]
            );
            assert_eq!(agent_blocks(&project), "1");
        }

        #[test]
        fn a_subagent_denied_leaves_the_mailbox() {
            let project = gate(COVERAGE, "");
            project.post("news");
            assert_eq!(
                reason_of(&handback(&project)),
                project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
            );
            assert_eq!(project.messages(), ["news"]);
        }

        #[test]
        fn the_main_agent_denied_gets_the_mailbox() {
            let project = gate(COVERAGE, "");
            project.post("news");
            assert_eq!(
                project.hook(&tool_input(HANDBACK, None)),
                denied(format!(
                    "{}\n\nnews",
                    project.problems_reason(&format!("{} {WAY_OUT_RELEASE}", count_line(1, 5)))
                ))
            );
            assert_eq!(project.messages(), Vec::<String>::new());
        }

        #[test]
        fn another_tool_gets_no_answer_runs_nothing_and_keeps_the_state() {
            let project = gate(COVERAGE, "");
            set_agent_blocks(&project, "3");
            for tool in ["Bash", "subagenthandback", "SubagentHandback ", ""] {
                assert_eq!(
                    project.hook(&tool_input(tool, Some("a1"))),
                    no_answer(),
                    "{tool:?}"
                );
            }
            assert_eq!(project.runs(), 0);
            assert_eq!(agent_blocks(&project), "3");
            assert!(
                !fs::exists(format!("{}/tree-state", project.agent_dir("a1"))).expect("looking")
            );
            assert_eq!(project.messages(), Vec::<String>::new());
        }

        #[test]
        fn without_the_option_every_tool_is_checked() {
            let project = Project::in_repo(COVERAGE, "");
            assert!(
                project
                    .hook(&tool_input("Bash", Some("a1")))
                    .send_back
                    .is_some()
            );
            let input = r#"{"session_id":"abc","agent_id":"a2","hook_event_name":"PreToolUse"}"#;
            assert!(project.hook(input).send_back.is_some());
            assert_eq!(project.runs(), 2);
        }

        #[test]
        fn the_option_needs_a_tool_name_string() {
            let project = gate(COVERAGE, "").on_error(OnError::Block);
            for tool in ["", r#","tool_name":5"#, r#","tool_name":null"#] {
                let input = format!(
                    r#"{{"session_id":"abc","agent_id":"a1","hook_event_name":"PreToolUse"{tool}}}"#
                );
                assert_eq!(
                    project.hook(&input),
                    invalid("no tool_name string"),
                    "{input}"
                );
                assert_eq!(
                    project.messages(),
                    [invalid_message("no tool_name string")],
                    "{input}"
                );
            }
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn the_option_on_a_stop_input_never_sends_the_agent_back() {
            let project = gate(COVERAGE, "").on_error(OnError::Block);
            for _ in 0..2 {
                assert_eq!(
                    project.hook(&stop_input("abc", true)),
                    invalid("no tool_name string")
                );
                assert_eq!(project.messages(), [invalid_message("no tool_name string")]);
            }
            assert_eq!(project.runs(), 0);
        }

        #[test]
        fn outside_a_repository_the_call_goes_through() {
            let tmp = TestDir::new();
            tmp.file("proj/lib/a.ex", SOURCE);
            tmp.file("proj/lcov.src", REPORT);
            tmp.file("proj/test-excuses.txt", excuse_file(COVERAGE, ""));
            let mut project = Project::around(tmp).on_error(OnError::Block);
            project.options.tool = Some(HANDBACK.to_string());
            assert_eq!(handback(&project), no_answer());
            assert_eq!(project.runs(), 0);
        }
    }

    mod verify_command {
        use super::*;

        const INTRO: &str = "excuse hook claude-code check cannot work in this project, so the coverage of the code will not be checked. Fix it if it belongs to the current work, otherwise report it.";
        const NOT_A_REPOSITORY: &str = "error: not in a git repository: excuse hooks check nothing outside one\n\nhow to fix it:\n  excuse explain not_a_git_repository";
        const NO_COMMAND: &str = "error: the excuse file does not configure a coverage command, add coverage_command to its frontmatter\n\nhow to fix it:\n  excuse explain coverage_command_not_configured";
        const WITHOUT_COMMAND: &str =
            "+++\nversion = 2\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";

        fn options(project: &Project) -> VerifyOptions {
            VerifyOptions {
                cwd: project.options.cwd.clone(),
                exfile: project.options.exfile.clone(),
                temp_dir: project.options.temp_dir.clone(),
                uid: project.uid,
                git: project.options.git.clone(),
            }
        }

        fn verify_with(options: &VerifyOptions, input: &str) -> VerifyAnswer {
            verify(options, &mut input.as_bytes(), &mut |_| {})
        }

        fn session_start(project: &Project) -> VerifyAnswer {
            verify_with(
                &options(project),
                r#"{"session_id":"abc","hook_event_name":"SessionStart","source":"startup"}"#,
            )
        }

        fn subagent_start(project: &Project) -> VerifyAnswer {
            verify_with(
                &options(project),
                r#"{"session_id":"abc","agent_id":"a1","agent_type":"implementer","hook_event_name":"SubagentStart"}"#,
            )
        }

        // The answer to an input that names its event, for problems given in their text form.
        fn problems(event: &str, problems: &[&str]) -> VerifyAnswer {
            VerifyAnswer {
                context: Some(AgentContext {
                    event: event.to_string(),
                    text: format!("{INTRO}\n\n{}", problems.join("\n\n")),
                }),
                system_message: Some(user_text(problems)),
            }
        }

        fn user_text(problems: &[&str]) -> String {
            problems
                .iter()
                .map(|problem| {
                    format!(
                        "excuse: {}",
                        problem.strip_prefix("error: ").expect("an error")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n")
        }

        fn context_text(answer: &VerifyAnswer) -> &str {
            &answer
                .context
                .as_ref()
                .unwrap_or_else(|| panic!("expected a context, got {answer:?}"))
                .text
        }

        fn outside_a_repository(excuses: &str) -> Project {
            let tmp = TestDir::new();
            tmp.file("proj/lib/a.ex", SOURCE);
            tmp.file("proj/lcov.src", REPORT);
            tmp.file("proj/test-excuses.txt", excuses);
            Project::around(tmp)
        }

        // The error `check` gives for the excuse file of the project: an independent reading.
        fn excuse_file_error(project: &Project) -> String {
            let options = crate::check::CheckOptions {
                cwd: project.cwd(),
                exfile: None,
                run_coverage: false,
            };
            let error =
                check(&options, &mut |_| {}).expect_err("an excuse file that cannot be read");
            render_error(&error, &project.cwd())
                .trim_end_matches('\n')
                .to_string()
        }

        fn assert_untouched_check_state(project: &Project, dir: &str) {
            for file in ["tree-state", "blocks", "last-result"] {
                assert!(
                    !fs::exists(format!("{dir}/{file}")).expect("looking"),
                    "{file}"
                );
            }
            assert_eq!(project.runs(), 0, "the coverage command does not run");
        }

        mod a_project_ready_for_the_hook {
            use super::*;

            #[test]
            fn gets_no_answer_and_prepares_the_session_directory() {
                let project = Project::in_repo(COVERAGE, "");
                assert_eq!(session_start(&project), VerifyAnswer::default());
                assert!(fs::exists(project.session("abc")).expect("looking"));
                assert_untouched_check_state(&project, &project.session("abc"));
                assert_eq!(project.messages(), Vec::<String>::new());
            }

            #[test]
            fn a_subagent_gets_no_answer_and_its_state_directory() {
                let project = Project::in_repo(COVERAGE, "");
                assert_eq!(subagent_start(&project), VerifyAnswer::default());
                assert!(fs::exists(project.agent_dir("a1")).expect("looking"));
                assert_untouched_check_state(&project, &project.agent_dir("a1"));
                assert_eq!(project.messages(), Vec::<String>::new());
            }

            #[test]
            fn from_a_subdirectory() {
                let project = Project::in_repo(COVERAGE, "");
                let mut options = options(&project);
                options.cwd = project.tmp.dir("proj/lib");
                let answer = verify_with(
                    &options,
                    r#"{"session_id":"abc","hook_event_name":"SessionStart"}"#,
                );
                assert_eq!(answer, VerifyAnswer::default());
            }

            #[test]
            fn with_the_excuse_file_option() {
                let project = Project::in_repo(COVERAGE, "");
                project.tmp.file("proj/test-excuses.txt", WITHOUT_COMMAND);
                project
                    .tmp
                    .file("proj/other-excuses.txt", excuse_file(COVERAGE, ""));
                let mut options = options(&project);
                options.exfile = Some("other-excuses.txt".to_string());
                let answer = verify_with(
                    &options,
                    r#"{"session_id":"abc","hook_event_name":"SessionStart"}"#,
                );
                assert_eq!(answer, VerifyAnswer::default());
            }

            #[test]
            fn warnings_go_to_the_callback() {
                let project = Project::in_repo(COVERAGE, "");
                project.tmp.file(
                    "proj/test-excuses.txt",
                    excuse_file(COVERAGE, "").replacen("+++\n", "+++\nfoo = 1\n", 1),
                );
                let mut warnings = Vec::new();
                let input = r#"{"session_id":"abc","hook_event_name":"SessionStart"}"#;
                let answer = verify(&options(&project), &mut input.as_bytes(), &mut |warning| {
                    warnings.push(warning)
                });
                assert_eq!(answer, VerifyAnswer::default());
                assert_eq!(
                    warnings,
                    [Warning::UnknownFrontmatterKey {
                        key: "foo".to_string()
                    }]
                );
            }
        }

        mod problems_of_the_project {
            use super::*;

            #[test]
            fn outside_a_git_repository() {
                let project = outside_a_repository(&excuse_file(COVERAGE, ""));
                assert_eq!(
                    session_start(&project),
                    problems("SessionStart", &[NOT_A_REPOSITORY])
                );
            }

            #[test]
            fn a_broken_repository() {
                let project = outside_a_repository(&excuse_file(COVERAGE, ""));
                project.tmp.dir("proj/.git");
                let answer = session_start(&project);
                let text = context_text(&answer);
                let start = format!(
                    "{INTRO}\n\nerror: git cannot read the working tree\n  caused by: git "
                );
                assert!(text.starts_with(&start), "{text}");
                let message = answer.system_message.as_deref().expect("a system message");
                assert!(
                    message
                        .starts_with("excuse: git cannot read the working tree\n  caused by: git "),
                    "{message}"
                );
            }

            #[test]
            fn git_that_cannot_run() {
                let project = Project::in_repo(COVERAGE, "");
                let mut options = options(&project);
                options.git = "/nonexistent/git".to_string();
                let answer = verify_with(
                    &options,
                    r#"{"session_id":"abc","hook_event_name":"SessionStart"}"#,
                );
                let text = context_text(&answer);
                assert!(
                    text.starts_with(&format!(
                        "{INTRO}\n\nerror: git cannot read the working tree\n  caused by: "
                    )),
                    "{text}"
                );
                assert_eq!(text.matches("\n\nerror: ").count(), 1, "{text}");
            }

            #[test]
            fn no_excuse_file_skips_the_coverage_command() {
                let tmp = TestDir::new();
                committed_repo(&tmp, "proj", &[("lib/a.ex", SOURCE)]);
                let project = Project::around(tmp);
                let error = excuse_file_error(&project);
                assert!(error.contains("no test-excuses.txt found"), "{error}");
                assert_eq!(session_start(&project), problems("SessionStart", &[&error]));
            }

            #[test]
            fn an_invalid_excuse_file() {
                let project = Project::in_repo(COVERAGE, "");
                project
                    .tmp
                    .file("proj/test-excuses.txt", "no frontmatter\n");
                let error = excuse_file_error(&project);
                assert_eq!(session_start(&project), problems("SessionStart", &[&error]));
            }

            #[test]
            fn no_coverage_command() {
                let project = Project::in_repo(COVERAGE, "");
                project.tmp.file("proj/test-excuses.txt", WITHOUT_COMMAND);
                assert_eq!(
                    session_start(&project),
                    problems("SessionStart", &[NO_COMMAND])
                );
            }

            #[test]
            fn every_problem_is_reported_in_order() {
                let project = outside_a_repository(WITHOUT_COMMAND);
                assert_eq!(
                    session_start(&project),
                    problems("SessionStart", &[NOT_A_REPOSITORY, NO_COMMAND])
                );
            }

            #[test]
            fn the_event_of_the_input_names_the_context() {
                let project = Project::in_repo(COVERAGE, "");
                project.tmp.file("proj/test-excuses.txt", WITHOUT_COMMAND);
                for event in [
                    "SessionStart",
                    "SubagentStart",
                    "PostToolUse",
                    "Anything",
                    "",
                ] {
                    let input = format!(r#"{{"session_id":"abc","hook_event_name":"{event}"}}"#);
                    assert_eq!(
                        verify_with(&options(&project), &input),
                        problems(event, &[NO_COMMAND]),
                        "{event:?}"
                    );
                }
            }
        }

        mod the_mailbox {
            use super::*;

            #[test]
            fn a_subagent_posts_its_problems_for_the_main_agent() {
                let project = Project::in_repo(COVERAGE, "");
                project.tmp.file("proj/test-excuses.txt", WITHOUT_COMMAND);
                assert_eq!(
                    subagent_start(&project),
                    problems("SubagentStart", &[NO_COMMAND])
                );
                assert_eq!(project.messages(), [format!("{INTRO}\n\n{NO_COMMAND}")]);
            }

            #[test]
            fn the_main_agent_posts_nothing() {
                let project = Project::in_repo(COVERAGE, "");
                project.tmp.file("proj/test-excuses.txt", WITHOUT_COMMAND);
                session_start(&project);
                assert_eq!(project.messages(), Vec::<String>::new());
            }
        }

        mod state_of_the_hook {
            use super::*;

            #[test]
            fn a_refused_session_directory_is_a_problem_among_others() {
                let project = Project::in_repo(COVERAGE, "");
                project.tmp.file("proj/test-excuses.txt", WITHOUT_COMMAND);
                fs::create_dir_all(project.root()).expect("creating the user directory");
                fs::set_permissions(project.root(), fs::Permissions::from_mode(0o777))
                    .expect("setting the mode");
                let refused = format!(
                    "error: cannot use the state of the hook at ../temp/excuse-{}\n  caused by: can be written by other users\n\nhow to fix it:\n  excuse explain hook_state_unusable",
                    project.uid
                );
                assert_eq!(
                    session_start(&project),
                    problems("SessionStart", &[&refused, NO_COMMAND])
                );
            }

            #[test]
            fn a_session_directory_that_cannot_be_written() {
                let project = Project::in_repo(COVERAGE, "");
                let _locked = project.read_only_session();
                let answer = session_start(&project);
                let text = context_text(&answer);
                assert!(
                    text.starts_with(&format!(
                        "{INTRO}\n\nerror: cannot use the state of the hook at {}",
                        project.shown_session()
                    )),
                    "{text}"
                );
                assert_eq!(text.matches("\n\nerror: ").count(), 1, "{text}");
            }

            #[test]
            fn a_subagent_without_a_state_directory_tells_the_user_it_could_not_post() {
                let project = Project::in_repo(COVERAGE, "");
                let _locked = project.read_only_session();
                let answer = subagent_start(&project);
                let text = context_text(&answer);
                assert!(
                    text.starts_with(&format!(
                        "{INTRO}\n\nerror: cannot use the state of the hook at {}/",
                        project.shown_session()
                    )),
                    "{text}"
                );
                let message = answer.system_message.as_deref().expect("a system message");
                assert!(
                    message.contains(&format!(
                        "\n\nexcuse: cannot use the state of the hook at {}/mailbox\n  caused by: ",
                        project.shown_session()
                    )),
                    "{message}"
                );
            }
        }

        mod invalid_input {
            use super::*;

            fn invalid(cause: &str) -> String {
                format!(
                    "error: invalid input from Claude Code\n  caused by: {cause}\n\nhow to fix it:\n  excuse explain hook_input_invalid"
                )
            }

            fn only_told(problems: &[&str]) -> VerifyAnswer {
                VerifyAnswer {
                    context: None,
                    system_message: Some(user_text(problems)),
                }
            }

            #[test]
            fn without_an_event_the_user_alone_is_told() {
                let project = Project::in_repo(COVERAGE, "");
                let answer = verify_with(&options(&project), r#"{"session_id":"abc"}"#);
                assert_eq!(answer, only_told(&[&invalid("no hook_event_name string")]));
                assert_eq!(project.messages(), Vec::<String>::new());
            }

            #[test]
            fn the_other_problems_are_still_reported() {
                let project = outside_a_repository(WITHOUT_COMMAND);
                let answer = verify_with(
                    &options(&project),
                    r#"{"session_id":"abc","hook_event_name":null}"#,
                );
                assert_eq!(
                    answer,
                    only_told(&[
                        &invalid("no hook_event_name string"),
                        NOT_A_REPOSITORY,
                        NO_COMMAND
                    ])
                );
            }

            #[test]
            fn an_invalid_session_id_skips_the_state() {
                let project = Project::in_repo(COVERAGE, "");
                let answer = verify_with(
                    &options(&project),
                    r#"{"session_id":"../x","hook_event_name":"SessionStart"}"#,
                );
                assert_eq!(
                    answer,
                    only_told(&[&invalid(
                        "session_id must be 1 to 128 ASCII letters, digits, - or _"
                    )])
                );
                assert!(!fs::exists(project.root()).expect("looking"));
            }

            #[test]
            fn each_invalid_field_is_a_problem() {
                let project = Project::in_repo(COVERAGE, "");
                let answer =
                    verify_with(&options(&project), r#"{"session_id":"a b","agent_id":5}"#);
                assert_eq!(
                    answer,
                    only_told(&[
                        &invalid("session_id must be 1 to 128 ASCII letters, digits, - or _"),
                        &invalid("agent_id must be 1 to 128 ASCII letters, digits, - or _"),
                        &invalid("no hook_event_name string"),
                    ])
                );
            }

            #[test]
            fn an_invalid_agent_id() {
                let project = Project::in_repo(COVERAGE, "");
                let answer = verify_with(
                    &options(&project),
                    r#"{"session_id":"abc","agent_id":"a/b","hook_event_name":"SubagentStart"}"#,
                );
                assert_eq!(
                    answer,
                    only_told(&[&invalid(
                        "agent_id must be 1 to 128 ASCII letters, digits, - or _"
                    )])
                );
                assert_eq!(project.messages(), Vec::<String>::new());
            }

            #[test]
            fn input_that_is_not_json() {
                let project = Project::in_repo(COVERAGE, "");
                let answer = verify_with(&options(&project), "not json");
                assert_eq!(
                    answer,
                    only_told(&[&invalid(&format!("not JSON: {}", json_error(b"not json")))])
                );
            }
        }
    }
}
