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
