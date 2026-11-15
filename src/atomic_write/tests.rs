use super::*;
use crate::test_support::{Locked, TestDir};
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::time::{Duration, SystemTime};

fn write(path: &str, content: &[u8]) -> bool {
    match write_if_changed(path, content) {
        Ok(written) => written,
        Err(err) => panic!("writing {path} failed: {err:?}"),
    }
}

fn error(path: &str, content: &[u8]) -> WriteError {
    match write_if_changed(path, content) {
        Err(err) => err,
        Ok(written) => panic!("expected writing {path} to fail, got {written}"),
    }
}

fn read(path: &str) -> Vec<u8> {
    fs::read(path).expect("reading the written file")
}

fn names(dir: &str) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .expect("listing a directory")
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

fn mode(path: &str) -> u32 {
    fs::metadata(path).expect("metadata").permissions().mode() & 0o777
}

// Sets the modification time of a file far in the past, so that any write to
// it shows.
fn age(path: &str) -> SystemTime {
    let old = SystemTime::now() - Duration::from_secs(86_400);
    let file = fs::File::options()
        .write(true)
        .open(path)
        .expect("opening a file to age it");
    file.set_modified(old)
        .expect("setting the modification time");
    fs::metadata(path)
        .expect("metadata")
        .modified()
        .expect("a modification time")
}

fn modified(path: &str) -> SystemTime {
    fs::metadata(path)
        .expect("metadata")
        .modified()
        .expect("a modification time")
}

mod writing {
    use super::*;

    #[test]
    fn new_file_is_created() {
        let tmp = TestDir::new();
        let path = tmp.path("test-excuses.txt");
        assert!(write(&path, b"+++\nversion = 1\n+++\n"));
        assert_eq!(read(&path), b"+++\nversion = 1\n+++\n");
    }

    #[test]
    fn existing_file_is_replaced() {
        let tmp = TestDir::new();
        let path = tmp.file("test-excuses.txt", "old content\n");
        assert!(write(&path, b"new content\n"));
        assert_eq!(read(&path), b"new content\n");
    }

    #[test]
    fn longer_and_shorter_content() {
        let tmp = TestDir::new();
        let path = tmp.file("f.txt", "middle\n");
        assert!(write(&path, b"a much longer content than before\n"));
        assert_eq!(read(&path), b"a much longer content than before\n");
        assert!(write(&path, b"x"));
        assert_eq!(read(&path), b"x");
    }

    #[test]
    fn empty_content() {
        let tmp = TestDir::new();
        let path = tmp.file("f.txt", "something\n");
        assert!(write(&path, b""));
        assert_eq!(read(&path), b"");

        let new = tmp.path("new.txt");
        assert!(write(&new, b""));
        assert_eq!(read(&new), b"");
    }

    #[test]
    fn content_is_written_as_bytes() {
        let tmp = TestDir::new();
        let path = tmp.path("f.txt");
        let content = b"\xEF\xBB\xBFa\r\nb\x00\xff\xfe\n";
        assert!(write(&path, content));
        assert_eq!(read(&path), content);
    }

    #[test]
    fn large_content() {
        let tmp = TestDir::new();
        let path = tmp.file("f.txt", "small\n");
        let content = "lib/some/file.ex:10-14 a1b2c3d4e5f6 a reason\n".repeat(200_000);
        assert!(write(&path, content.as_bytes()));
        assert_eq!(read(&path), content.as_bytes());
    }

    #[test]
    fn path_with_spaces_and_unicode() {
        let tmp = TestDir::new();
        tmp.dir("my proj été");
        let path = tmp.path("my proj été/mes excuses 日本.txt");
        assert!(write(&path, b"content\n"));
        assert_eq!(read(&path), b"content\n");
    }

    #[test]
    fn other_files_of_the_directory_are_left_alone() {
        let tmp = TestDir::new();
        let other = tmp.file("proj/other.txt", "other\n");
        let path = tmp.file("proj/test-excuses.txt", "old\n");
        assert!(write(&path, b"new\n"));
        assert_eq!(read(&other), b"other\n");
        assert_eq!(names(&tmp.path("proj")), ["other.txt", "test-excuses.txt"]);
    }

    #[test]
    fn no_temporary_file_is_left_behind() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        let path = tmp.path("proj/test-excuses.txt");
        assert!(write(&path, b"one\n"));
        assert_eq!(names(&tmp.path("proj")), ["test-excuses.txt"]);
        assert!(write(&path, b"two\n"));
        assert_eq!(names(&tmp.path("proj")), ["test-excuses.txt"]);
        assert!(!write(&path, b"two\n"));
        assert_eq!(names(&tmp.path("proj")), ["test-excuses.txt"]);
    }

    #[test]
    fn file_is_replaced_not_rewritten_in_place() {
        let tmp = TestDir::new();
        let path = tmp.file("test-excuses.txt", "old\n");
        let before = fs::metadata(&path).expect("metadata").ino();
        assert!(write(&path, b"new\n"));
        let after = fs::metadata(&path).expect("metadata").ino();
        assert_ne!(before, after);
    }

    #[test]
    fn reader_holding_the_old_file_keeps_the_old_content() {
        use std::io::Read;

        let tmp = TestDir::new();
        let path = tmp.file("test-excuses.txt", "old content\n");
        let mut reader = fs::File::open(&path).expect("opening the old file");
        assert!(write(&path, b"new\n"));
        let mut seen = String::new();
        reader
            .read_to_string(&mut seen)
            .expect("reading the old file");
        assert_eq!(seen, "old content\n");
        assert_eq!(read(&path), b"new\n");
    }
}

mod unchanged_content {
    use super::*;

    #[test]
    fn same_content_is_not_written() {
        let tmp = TestDir::new();
        let path = tmp.file("test-excuses.txt", "same\n");
        let aged = age(&path);
        let inode = fs::metadata(&path).expect("metadata").ino();

        assert!(!write(&path, b"same\n"));

        assert_eq!(read(&path), b"same\n");
        assert_eq!(modified(&path), aged);
        assert_eq!(fs::metadata(&path).expect("metadata").ino(), inode);
    }

    #[test]
    fn empty_file_and_empty_content_are_the_same() {
        let tmp = TestDir::new();
        let path = tmp.file("f.txt", "");
        let aged = age(&path);
        assert!(!write(&path, b""));
        assert_eq!(modified(&path), aged);
    }

    #[test]
    fn any_difference_is_written() {
        let tmp = TestDir::new();
        for (old, new) in [
            (&b"a\n"[..], &b"a"[..]),
            (b"a", b"a\n"),
            (b"a\n", b"a\r\n"),
            (b"a\n", b"A\n"),
            (b"a\n", b"a\n\n"),
            (b"a \n", b"a\n"),
            (b"\xEF\xBB\xBFa\n", b"a\n"),
            (b"", b"\n"),
        ] {
            let path = tmp.file("f.txt", old);
            let aged = age(&path);
            assert!(write(&path, new), "from {old:?} to {new:?}");
            assert_eq!(read(&path), new);
            assert_ne!(modified(&path), aged, "from {old:?} to {new:?}");
        }
    }

    #[test]
    fn unchanged_read_only_file_is_not_an_error() {
        let tmp = TestDir::new();
        let path = tmp.file("test-excuses.txt", "same\n");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).expect("read-only");
        assert!(!write(&path, b"same\n"));
        assert_eq!(mode(&path), 0o444);
    }

    #[test]
    fn unchanged_file_in_a_read_only_directory_is_not_an_error() {
        let tmp = TestDir::new();
        let path = tmp.file("proj/test-excuses.txt", "same\n");
        let dir = tmp.path("proj");
        let _read_only = Locked::read_only(&dir);
        let result = write_if_changed(&path, b"same\n");
        assert!(matches!(result, Ok(false)), "{result:?}");
    }
}

mod permissions {
    use super::*;

    #[test]
    fn mode_of_the_replaced_file_is_kept() {
        let tmp = TestDir::new();
        for expected in [0o644, 0o600, 0o664, 0o640, 0o755] {
            let path = tmp.file("f.txt", "old\n");
            fs::set_permissions(&path, fs::Permissions::from_mode(expected)).expect("chmod");
            assert!(write(&path, b"new\n"));
            assert_eq!(mode(&path), expected, "mode {expected:o}");
            fs::remove_file(&path).expect("removing the file");
        }
    }

    #[test]
    fn new_file_has_the_mode_of_any_new_file() {
        let tmp = TestDir::new();
        let reference = tmp.file("reference.txt", "x\n");
        let path = tmp.path("test-excuses.txt");
        assert!(write(&path, b"new\n"));
        assert_eq!(mode(&path), mode(&reference));
    }
}

mod symlinks {
    use super::*;

    #[test]
    fn symlink_is_kept_and_its_target_is_written() {
        let tmp = TestDir::new();
        let target = tmp.file("shared/excuses.txt", "old\n");
        tmp.dir("proj");
        let link = tmp.path("proj/test-excuses.txt");
        symlink(&target, &link).expect("creating a symlink");

        assert!(write(&link, b"new\n"));

        assert!(
            fs::symlink_metadata(&link)
                .expect("metadata")
                .file_type()
                .is_symlink()
        );
        assert_eq!(read(&target), b"new\n");
        assert_eq!(read(&link), b"new\n");
        assert_eq!(names(&tmp.path("proj")), ["test-excuses.txt"]);
        assert_eq!(names(&tmp.path("shared")), ["excuses.txt"]);
    }

    #[test]
    fn relative_symlink_is_followed_from_its_own_directory() {
        let tmp = TestDir::new();
        let target = tmp.file("shared/excuses.txt", "old\n");
        tmp.dir("proj");
        let link = tmp.path("proj/test-excuses.txt");
        symlink("../shared/excuses.txt", &link).expect("creating a symlink");

        assert!(write(&link, b"new\n"));

        assert_eq!(read(&target), b"new\n");
        assert_eq!(
            fs::read_link(&link).expect("reading the link").to_str(),
            Some("../shared/excuses.txt")
        );
    }

    #[test]
    fn unchanged_content_through_a_symlink_is_not_written() {
        let tmp = TestDir::new();
        let target = tmp.file("shared/excuses.txt", "same\n");
        let link = tmp.path("test-excuses.txt");
        symlink(&target, &link).expect("creating a symlink");
        let aged = age(&target);
        assert!(!write(&link, b"same\n"));
        assert_eq!(modified(&target), aged);
    }
}

mod errors {
    use super::*;

    #[test]
    fn missing_directory() {
        let tmp = TestDir::new();
        let path = tmp.path("nowhere/test-excuses.txt");
        let err = error(&path, b"content\n");
        assert_eq!(err.path, path);
        assert_eq!(err.source.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(names(&tmp.path("")), Vec::<String>::new());
    }

    #[test]
    fn path_that_is_a_directory() {
        let tmp = TestDir::new();
        let path = tmp.dir("proj/test-excuses.txt");
        let err = error(&path, b"content\n");
        assert_eq!(err.path, path);
        assert!(fs::metadata(&path).expect("metadata").is_dir());
        assert_eq!(names(&tmp.path("proj")), ["test-excuses.txt"]);
    }

    #[test]
    fn read_only_file_is_not_replaced() {
        let tmp = TestDir::new();
        let path = tmp.file("proj/test-excuses.txt", "old\n");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).expect("read-only");
        let result = write_if_changed(&path, b"new\n");
        if fs::File::options().write(true).open(&path).is_ok() {
            // Running with privileges that ignore permissions: nothing to check.
            return;
        }
        match result {
            Err(err) => {
                assert_eq!(err.path, path);
                assert_eq!(err.source.kind(), std::io::ErrorKind::PermissionDenied);
            }
            Ok(written) => panic!("expected a permission error, got {written}"),
        }
        assert_eq!(read(&path), b"old\n");
        assert_eq!(mode(&path), 0o444);
        assert_eq!(names(&tmp.path("proj")), ["test-excuses.txt"]);
    }

    #[test]
    fn read_only_directory() {
        let tmp = TestDir::new();
        let path = tmp.file("proj/test-excuses.txt", "old\n");
        let dir = tmp.path("proj");
        let read_only = Locked::read_only(&dir);
        let privileged = fs::write(tmp.path("proj/probe"), "x").is_ok();
        let result = write_if_changed(&path, b"new\n");
        drop(read_only);
        if privileged {
            return;
        }
        match result {
            Err(err) => {
                assert_eq!(err.path, path);
                assert_eq!(err.source.kind(), std::io::ErrorKind::PermissionDenied);
            }
            Ok(written) => panic!("expected a permission error, got {written}"),
        }
        assert_eq!(read(&path), b"old\n");
        assert_eq!(names(&dir), ["test-excuses.txt"]);
    }

    #[test]
    fn new_file_in_a_read_only_directory() {
        let tmp = TestDir::new();
        let dir = tmp.dir("proj");
        let path = tmp.path("proj/test-excuses.txt");
        let read_only = Locked::read_only(&dir);
        let privileged = fs::write(tmp.path("proj/probe"), "x").is_ok();
        let result = write_if_changed(&path, b"new\n");
        drop(read_only);
        if privileged {
            return;
        }
        assert!(result.is_err(), "{result:?}");
        assert_eq!(names(&dir), Vec::<String>::new());
    }

    #[test]
    fn file_that_cannot_be_read() {
        let tmp = TestDir::new();
        let path = tmp.file("proj/test-excuses.txt", "old\n");
        let _locked = Locked::new(&path);
        let result = write_if_changed(&path, b"new\n");
        if fs::read(&path).is_ok() {
            // Running with privileges that ignore permissions: nothing to check.
            return;
        }
        match result {
            Err(err) => {
                assert_eq!(err.path, path);
                assert_eq!(err.source.kind(), std::io::ErrorKind::PermissionDenied);
            }
            Ok(written) => panic!("expected a permission error, got {written}"),
        }
        assert_eq!(names(&tmp.path("proj")), ["test-excuses.txt"]);
    }

    #[test]
    fn broken_symlink() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        let link = tmp.path("proj/test-excuses.txt");
        symlink(tmp.path("gone/excuses.txt"), &link).expect("creating a symlink");
        let err = error(&link, b"content\n");
        assert_eq!(err.path, link);
        assert_eq!(names(&tmp.path("proj")), ["test-excuses.txt"]);
        assert!(
            fs::symlink_metadata(&link)
                .expect("metadata")
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn path_through_a_regular_file() {
        let tmp = TestDir::new();
        let file = tmp.file("proj/notes.txt", "old\n");
        let path = tmp.path("proj/notes.txt/test-excuses.txt");
        let err = error(&path, b"content\n");
        assert_eq!(err.path, path);
        assert_eq!(err.source.kind(), std::io::ErrorKind::NotADirectory);
        assert_eq!(read(&file), b"old\n");
        assert_eq!(names(&tmp.path("proj")), ["notes.txt"]);
    }

    #[test]
    fn symlink_loop() {
        let tmp = TestDir::new();
        tmp.dir("proj");
        let first = tmp.path("proj/test-excuses.txt");
        let second = tmp.path("proj/other.txt");
        symlink(&second, &first).expect("creating a symlink");
        symlink(&first, &second).expect("creating a symlink");
        let err = error(&first, b"content\n");
        assert_eq!(err.path, first);
        assert_eq!(names(&tmp.path("proj")), ["other.txt", "test-excuses.txt"]);
        assert!(
            fs::symlink_metadata(&first)
                .expect("metadata")
                .file_type()
                .is_symlink()
        );
    }

    #[test]
    fn error_message_names_the_file() {
        let tmp = TestDir::new();
        let path = tmp.path("nowhere/test-excuses.txt");
        assert_eq!(
            error(&path, b"x").to_string(),
            format!("cannot write {path}")
        );
    }
}
