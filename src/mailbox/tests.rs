use super::*;
use crate::test_support::{Locked, TestDir};
use std::fs;
use std::os::unix::fs::symlink;
use std::thread;

fn mailbox(tmp: &TestDir) -> String {
    tmp.dir("session");
    tmp.path("session/mailbox")
}

fn posted(dir: &str, message: &str) {
    post(dir, message).expect("posting a message");
}

fn taken(dir: &str) -> Vec<String> {
    take(dir).expect("taking the messages")
}

fn names(dir: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("listing the mailbox")
        .map(|entry| {
            entry
                .expect("a directory entry")
                .file_name()
                .into_string()
                .expect("a UTF-8 name")
        })
        .collect();
    names.sort();
    names
}

fn exists(path: &str) -> bool {
    fs::exists(path).expect("looking at the path")
}

fn assert_unusable(error: Error, path: &str) {
    match error {
        Error::HookStateUnusable { path: reported, .. } => assert_eq!(reported, path),
        other => panic!("expected an unusable hook state at {path}, got {other:?}"),
    }
}

mod posting_and_taking {
    use super::*;

    #[test]
    fn a_posted_message_is_taken_once() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        posted(&dir, "excuse check could not run");
        assert_eq!(taken(&dir), ["excuse check could not run"]);
        assert_eq!(taken(&dir), Vec::<String>::new());
    }

    #[test]
    fn messages_come_back_in_the_order_they_were_posted() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        let messages: Vec<String> = (0..50).map(|n| format!("message {n}")).collect();
        for message in &messages {
            posted(&dir, message);
        }
        assert_eq!(taken(&dir), messages);
    }

    #[test]
    fn messages_posted_after_a_take_wait_for_the_next() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        posted(&dir, "a");
        assert_eq!(taken(&dir), ["a"]);
        posted(&dir, "b");
        posted(&dir, "c");
        assert_eq!(taken(&dir), ["b", "c"]);
    }

    #[test]
    fn messages_are_kept_as_posted() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        let messages = [
            "",
            "  spaces around  ",
            "two\nlines\n",
            "no final newline",
            "\n\n",
            "tabs\tand\r\ncarriage returns\r",
            "unicode ✓ café 日本",
            "a \"quoted\" \\ backslash and a NUL \0 in the middle",
        ];
        for message in messages {
            posted(&dir, message);
        }
        assert_eq!(taken(&dir), messages);
    }

    #[test]
    fn a_large_message() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        let message = "line of test output\n".repeat(50_000);
        posted(&dir, &message);
        assert_eq!(taken(&dir), [message]);
    }

    #[test]
    fn messages_posted_from_several_threads_are_all_taken() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        posted(&dir, "first");
        thread::scope(|scope| {
            for writer in 0..8 {
                let dir = &dir;
                scope.spawn(move || {
                    for n in 0..20 {
                        posted(dir, &format!("{writer}:{n}"));
                    }
                });
            }
        });
        let messages = taken(&dir);
        assert_eq!(messages.len(), 1 + 8 * 20);
        assert_eq!(messages[0], "first");
        for writer in 0..8 {
            let prefix = format!("{writer}:");
            let of_writer: Vec<&String> = messages
                .iter()
                .filter(|message| message.starts_with(&prefix))
                .collect();
            let expected: Vec<String> = (0..20).map(|n| format!("{writer}:{n}")).collect();
            assert_eq!(of_writer, expected.iter().collect::<Vec<_>>());
        }
    }
}

mod files {
    use super::*;

    #[test]
    fn posting_creates_the_mailbox_directory() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        assert!(!exists(&dir));
        posted(&dir, "a");
        assert!(fs::metadata(&dir).expect("the mailbox").is_dir());
    }

    #[test]
    fn posting_never_creates_the_parent_directories() {
        let tmp = TestDir::new();
        let dir = tmp.path("session/mailbox");
        assert_unusable(post(&dir, "a").expect_err("no session directory"), &dir);
        assert!(!exists(&tmp.path("session")));
    }

    #[test]
    fn taking_from_a_missing_mailbox_creates_nothing() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        assert_eq!(taken(&dir), Vec::<String>::new());
        assert!(!exists(&dir));
    }

    #[test]
    fn a_posted_message_is_one_file_not_starting_with_a_dot() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        posted(&dir, "a");
        let names = names(&dir);
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(!names[0].starts_with('.'), "{names:?}");
        assert_eq!(
            fs::read_to_string(format!("{dir}/{}", names[0])).expect("reading the message"),
            "a"
        );
    }

    #[test]
    fn taken_messages_are_removed() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        posted(&dir, "a");
        posted(&dir, "b");
        taken(&dir);
        assert_eq!(names(&dir), Vec::<String>::new());
    }

    #[test]
    fn files_starting_with_a_dot_are_skipped_and_left() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        posted(&dir, "a");
        let temporary = tmp.file("session/mailbox/.half-written", "half a mess");
        assert_eq!(taken(&dir), ["a"]);
        assert_eq!(
            fs::read_to_string(&temporary).expect("reading the file"),
            "half a mess"
        );
        assert_eq!(taken(&dir), Vec::<String>::new());
    }

    #[test]
    fn directories_and_symlinks_are_skipped_and_left() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        posted(&dir, "a");
        tmp.dir("session/mailbox/a-directory");
        let target = tmp.file("elsewhere.txt", "not a message");
        symlink(&target, tmp.path("session/mailbox/a-link")).expect("creating a symlink");
        symlink(
            tmp.path("missing"),
            tmp.path("session/mailbox/a-broken-link"),
        )
        .expect("creating a symlink");
        assert_eq!(taken(&dir), ["a"]);
        assert_eq!(names(&dir), ["a-broken-link", "a-directory", "a-link"]);
        assert_eq!(
            fs::read_to_string(&target).expect("reading the target"),
            "not a message"
        );
    }

    #[test]
    fn a_file_of_another_program_is_a_message() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        tmp.file("session/mailbox/note", "from elsewhere");
        assert_eq!(taken(&dir), ["from elsewhere"]);
        assert_eq!(names(&dir), Vec::<String>::new());
    }

    #[test]
    fn bytes_that_are_not_utf8_are_replaced() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        tmp.file("session/mailbox/note", b"a\xffb\xfe");
        assert_eq!(taken(&dir), ["a\u{fffd}b\u{fffd}"]);
    }
}

mod failures {
    use super::*;

    fn only_name(dir: &str) -> String {
        let names = names(dir);
        assert_eq!(names.len(), 1, "{names:?}");
        format!("{dir}/{}", names[0])
    }

    #[test]
    fn a_message_that_cannot_be_read_loses_nothing() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        posted(&dir, "a");
        let locked_path = only_name(&dir);
        posted(&dir, "b");
        {
            let _locked = Locked::new(&locked_path);
            assert_unusable(take(&dir).expect_err("an unreadable message"), &locked_path);
            assert_eq!(names(&dir).len(), 2);
        }
        assert_eq!(taken(&dir), ["a", "b"]);
    }

    #[test]
    fn messages_that_cannot_be_removed_are_taken_again() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        posted(&dir, "a");
        let path = only_name(&dir);
        {
            let _locked = Locked::read_only(&dir);
            assert_unusable(take(&dir).expect_err("a message that stays"), &path);
        }
        assert_eq!(taken(&dir), ["a"]);
    }

    #[test]
    fn a_mailbox_that_cannot_be_listed() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        posted(&dir, "a");
        let _locked = Locked::new(&dir);
        assert_unusable(take(&dir).expect_err("an unreadable mailbox"), &dir);
    }

    #[test]
    fn a_mailbox_that_is_a_file() {
        let tmp = TestDir::new();
        let dir = tmp.file("session/mailbox", "a file");
        assert_unusable(take(&dir).expect_err("a file as the mailbox"), &dir);
        match post(&dir, "a").expect_err("a file as the mailbox") {
            Error::HookStateUnusable { path, .. } => {
                assert!(path.starts_with(&dir), "{path}")
            }
            other => panic!("expected an unusable hook state, got {other:?}"),
        }
        assert_eq!(
            fs::read_to_string(&dir).expect("reading the file"),
            "a file"
        );
    }

    #[test]
    fn a_mailbox_that_cannot_be_written() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        posted(&dir, "a");
        {
            let _locked = Locked::read_only(&dir);
            match post(&dir, "b").expect_err("a read-only mailbox") {
                Error::HookStateUnusable { path, .. } => {
                    assert!(path.starts_with(&dir), "{path}")
                }
                other => panic!("expected an unusable hook state, got {other:?}"),
            }
        }
        assert_eq!(taken(&dir), ["a"]);
    }

    #[test]
    fn a_session_directory_that_cannot_be_written() {
        let tmp = TestDir::new();
        let dir = mailbox(&tmp);
        let _locked = Locked::read_only(&tmp.path("session"));
        assert_unusable(
            post(&dir, "a").expect_err("no mailbox can be created"),
            &dir,
        );
        assert!(!exists(&dir));
    }
}
