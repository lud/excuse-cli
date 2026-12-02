use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};

use super::*;
use crate::test_support::TestDir;

fn own_uid(tmp: &TestDir) -> u32 {
    fs::metadata(tmp.path(""))
        .expect("reading the test directory")
        .uid()
}

fn mode(path: &str) -> u32 {
    fs::symlink_metadata(path).expect("reading the mode").mode() & 0o7777
}

fn set_mode(path: &str, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).expect("setting the mode");
}

fn unusable(result: Result<String, Error>) -> (String, String) {
    match result {
        Err(Error::HookStateUnusable { path, source }) => (path, source.to_string()),
        other => panic!("expected hook_state_unusable, got {other:?}"),
    }
}

mod creation {
    use super::*;

    #[test]
    fn creates_the_whole_tree_and_returns_the_session_directory() {
        let tmp = TestDir::new();
        let temp = tmp.dir("temp");
        let uid = own_uid(&tmp);
        let dir = session_dir(&temp, uid, "abc").expect("the session directory");
        assert_eq!(dir, format!("{temp}/excuse-{uid}/claude-code/abc"));
        assert!(fs::metadata(&dir).expect("the directory").is_dir());
    }

    #[test]
    fn the_user_directory_is_created_with_mode_0700() {
        let tmp = TestDir::new();
        let temp = tmp.dir("temp");
        let uid = own_uid(&tmp);
        session_dir(&temp, uid, "abc").expect("the session directory");
        assert_eq!(mode(&format!("{temp}/excuse-{uid}")), 0o700);
    }

    #[test]
    fn a_trailing_slash_on_the_temporary_directory_adds_no_empty_segment() {
        let tmp = TestDir::new();
        let temp = tmp.dir("temp");
        let uid = own_uid(&tmp);
        let dir = session_dir(&format!("{temp}/"), uid, "abc").expect("the session directory");
        assert_eq!(dir, format!("{temp}/excuse-{uid}/claude-code/abc"));
    }

    #[test]
    fn an_existing_session_directory_is_reused_with_its_content() {
        let tmp = TestDir::new();
        let temp = tmp.dir("temp");
        let uid = own_uid(&tmp);
        let first = session_dir(&temp, uid, "abc").expect("the session directory");
        let kept = tmp.file(
            &format!("temp/excuse-{uid}/claude-code/abc/mailbox/m"),
            "hello",
        );
        let second = session_dir(&temp, uid, "abc").expect("the session directory again");
        assert_eq!(first, second);
        assert_eq!(fs::read_to_string(kept).expect("the kept file"), "hello");
    }

    #[test]
    fn sessions_have_separate_directories() {
        let tmp = TestDir::new();
        let temp = tmp.dir("temp");
        let uid = own_uid(&tmp);
        let one = session_dir(&temp, uid, "one").expect("the first session");
        let two = session_dir(&temp, uid, "two").expect("the second session");
        assert_ne!(one, two);
        assert!(fs::metadata(&one).expect("the first").is_dir());
        assert!(fs::metadata(&two).expect("the second").is_dir());
    }

    #[test]
    fn the_longest_and_shortest_session_ids_are_path_segments() {
        let tmp = TestDir::new();
        let temp = tmp.dir("temp");
        let uid = own_uid(&tmp);
        let long = "a".repeat(128);
        for id in ["x", long.as_str(), "A-z_0-9"] {
            let dir = session_dir(&temp, uid, id).expect("the session directory");
            assert_eq!(dir, format!("{temp}/excuse-{uid}/claude-code/{id}"));
            assert!(fs::metadata(&dir).expect("the directory").is_dir());
        }
    }
}

mod accepted_user_directory {
    use super::*;

    fn accepts(existing_mode: u32) {
        let tmp = TestDir::new();
        let temp = tmp.dir("temp");
        let uid = own_uid(&tmp);
        let root = tmp.dir(&format!("temp/excuse-{uid}"));
        set_mode(&root, existing_mode);
        let dir = session_dir(&temp, uid, "abc").expect("the session directory");
        assert_eq!(dir, format!("{root}/claude-code/abc"));
        assert_eq!(mode(&root), existing_mode, "the mode is left as it was");
    }

    #[test]
    fn mode_0700() {
        accepts(0o700);
    }

    #[test]
    fn readable_by_others_but_not_writable() {
        accepts(0o755);
        accepts(0o750);
        accepts(0o705);
    }
}

mod refused_user_directory {
    use super::*;

    fn refused_with(tmp: &TestDir, uid: u32, cause: &str) {
        let temp = tmp.path("temp");
        let (path, actual) = unusable(session_dir(&temp, uid, "abc"));
        assert_eq!(path, format!("{temp}/excuse-{uid}"));
        assert_eq!(actual, cause);
    }

    #[test]
    fn writable_by_the_group() {
        for existing_mode in [0o770, 0o720] {
            let tmp = TestDir::new();
            let uid = own_uid(&tmp);
            let root = tmp.dir(&format!("temp/excuse-{uid}"));
            set_mode(&root, existing_mode);
            refused_with(&tmp, uid, "can be written by other users");
            assert!(
                !std::fs::exists(format!("{root}/claude-code")).expect("looking"),
                "mode {existing_mode:o}: nothing is created in a refused directory"
            );
        }
    }

    #[test]
    fn writable_by_others() {
        for existing_mode in [0o702, 0o777, 0o1777] {
            let tmp = TestDir::new();
            let uid = own_uid(&tmp);
            let root = tmp.dir(&format!("temp/excuse-{uid}"));
            set_mode(&root, existing_mode);
            refused_with(&tmp, uid, "can be written by other users");
        }
    }

    #[test]
    fn a_symlink_to_a_valid_directory() {
        let tmp = TestDir::new();
        let uid = own_uid(&tmp);
        let target = tmp.dir("elsewhere");
        set_mode(&target, 0o700);
        tmp.dir("temp");
        symlink(&target, tmp.path(&format!("temp/excuse-{uid}"))).expect("a symlink");
        refused_with(&tmp, uid, "is a symlink");
        assert!(
            !std::fs::exists(format!("{target}/claude-code")).expect("looking"),
            "nothing is created through the symlink"
        );
    }

    #[test]
    fn a_dangling_symlink() {
        let tmp = TestDir::new();
        let uid = own_uid(&tmp);
        tmp.dir("temp");
        symlink(tmp.path("missing"), tmp.path(&format!("temp/excuse-{uid}"))).expect("a symlink");
        refused_with(&tmp, uid, "is a symlink");
        assert!(!std::fs::exists(tmp.path("missing")).expect("looking"));
    }

    #[test]
    fn a_regular_file() {
        let tmp = TestDir::new();
        let uid = own_uid(&tmp);
        let file = tmp.file(&format!("temp/excuse-{uid}"), "");
        set_mode(&file, 0o600);
        refused_with(&tmp, uid, "is not a directory");
    }

    // The test cannot create a directory owned by another user: it asks for the
    // directory of another uid, which the test user owns.
    #[test]
    fn owned_by_another_user() {
        let tmp = TestDir::new();
        let other = own_uid(&tmp) + 1;
        let root = tmp.dir(&format!("temp/excuse-{other}"));
        set_mode(&root, 0o700);
        refused_with(&tmp, other, "belongs to another user");
    }
}

mod failures {
    use super::*;

    #[test]
    fn a_missing_temporary_directory_is_not_created() {
        let tmp = TestDir::new();
        let uid = own_uid(&tmp);
        let temp = tmp.path("missing");
        let (path, _) = unusable(session_dir(&temp, uid, "abc"));
        assert_eq!(path, format!("{temp}/excuse-{uid}"));
        assert!(!std::fs::exists(&temp).expect("looking"));
    }

    #[test]
    fn a_file_in_place_of_the_claude_code_directory() {
        let tmp = TestDir::new();
        let temp = tmp.dir("temp");
        let uid = own_uid(&tmp);
        let root = tmp.dir(&format!("temp/excuse-{uid}"));
        set_mode(&root, 0o700);
        tmp.file(&format!("temp/excuse-{uid}/claude-code"), "");
        let (path, _) = unusable(session_dir(&temp, uid, "abc"));
        assert_eq!(path, format!("{root}/claude-code/abc"));
    }

    #[test]
    fn a_file_in_place_of_the_session_directory() {
        let tmp = TestDir::new();
        let temp = tmp.dir("temp");
        let uid = own_uid(&tmp);
        let root = tmp.dir(&format!("temp/excuse-{uid}"));
        set_mode(&root, 0o700);
        tmp.file(&format!("temp/excuse-{uid}/claude-code/abc"), "");
        let (path, _) = unusable(session_dir(&temp, uid, "abc"));
        assert_eq!(path, format!("{root}/claude-code/abc"));
    }
}
