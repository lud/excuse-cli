use super::*;

mod resolve {
    use super::*;

    fn assert_resolved(base: &str, path: &str, expected: &str) {
        assert_eq!(
            resolve(base, path),
            expected,
            "resolving {path:?} against {base:?}"
        );
    }

    #[test]
    fn relative_path_is_appended_to_the_base() {
        assert_resolved("/proj", "a.ex", "/proj/a.ex");
        assert_resolved("/proj", "lib/a.ex", "/proj/lib/a.ex");
        assert_resolved(
            "/home/user/proj",
            "lib/deep/a.ex",
            "/home/user/proj/lib/deep/a.ex",
        );
    }

    #[test]
    fn absolute_path_ignores_the_base() {
        assert_resolved("/proj", "/other/a.ex", "/other/a.ex");
        assert_resolved("/proj", "/proj/lib/a.ex", "/proj/lib/a.ex");
        assert_resolved("/proj", "/a.ex", "/a.ex");
    }

    #[test]
    fn base_at_the_filesystem_root() {
        assert_resolved("/", "a.ex", "/a.ex");
        assert_resolved("/", "lib/a.ex", "/lib/a.ex");
        assert_resolved("/", "/lib/a.ex", "/lib/a.ex");
    }

    #[test]
    fn dot_segments_are_dropped() {
        assert_resolved("/proj", "./a.ex", "/proj/a.ex");
        assert_resolved("/proj", "./lib/./a.ex", "/proj/lib/a.ex");
        assert_resolved("/proj", "././././a.ex", "/proj/a.ex");
        assert_resolved("/proj", "/./other/./a.ex", "/other/a.ex");
        assert_resolved("/proj", "lib/.", "/proj/lib");
    }

    #[test]
    fn dot_dot_removes_the_segment_before_it() {
        assert_resolved("/proj", "lib/../a.ex", "/proj/a.ex");
        assert_resolved("/proj", "lib/deep/../../a.ex", "/proj/a.ex");
        assert_resolved("/proj", "lib/deep/../a.ex", "/proj/lib/a.ex");
        assert_resolved("/proj", "lib/../lib/../lib/a.ex", "/proj/lib/a.ex");
        assert_resolved("/proj", "/other/deep/../a.ex", "/other/a.ex");
        assert_resolved("/proj", "lib/..", "/proj");
    }

    #[test]
    fn dot_dot_goes_above_the_base() {
        assert_resolved("/home/user/proj", "../a.ex", "/home/user/a.ex");
        assert_resolved("/home/user/proj", "../../a.ex", "/home/a.ex");
        assert_resolved("/home/user/proj", "../other/a.ex", "/home/user/other/a.ex");
        assert_resolved("/home/user/proj", "lib/../../a.ex", "/home/user/a.ex");
        assert_resolved("/home/user/proj", "..", "/home/user");
    }

    #[test]
    fn dot_dot_at_the_filesystem_root_stays_at_the_root() {
        assert_resolved("/proj", "../a.ex", "/a.ex");
        assert_resolved("/proj", "../../a.ex", "/a.ex");
        assert_resolved("/proj", "../../../../../a.ex", "/a.ex");
        assert_resolved("/proj", "/../a.ex", "/a.ex");
        assert_resolved("/proj", "/../../a.ex", "/a.ex");
        assert_resolved("/proj", "/lib/../../a.ex", "/a.ex");
        assert_resolved("/", "../a.ex", "/a.ex");
        assert_resolved("/", "..", "/");
        assert_resolved("/proj", "../..", "/");
        assert_resolved("/proj", "/..", "/");
    }

    #[test]
    fn repeated_slashes_count_as_one() {
        assert_resolved("/proj", "lib//a.ex", "/proj/lib/a.ex");
        assert_resolved("/proj", "lib////deep//a.ex", "/proj/lib/deep/a.ex");
        assert_resolved("/proj", "//other//a.ex", "/other/a.ex");
        assert_resolved("/proj", "///a.ex", "/a.ex");
        assert_resolved("/proj", "lib//../a.ex", "/proj/a.ex");
    }

    #[test]
    fn trailing_slash_is_kept() {
        assert_resolved("/proj", "lib/", "/proj/lib/");
        assert_resolved("/proj", "lib/a.ex/", "/proj/lib/a.ex/");
        assert_resolved("/proj", "/other/", "/other/");
        assert_resolved("/proj", "lib//", "/proj/lib/");
        assert_resolved("/proj", "lib/./", "/proj/lib/");
        assert_resolved("/proj", "lib/deep/../", "/proj/lib/");
        assert_resolved("/proj", "lib/../", "/proj/");
        assert_resolved("/proj", "./", "/proj/");
    }

    #[test]
    fn the_filesystem_root_is_a_single_slash() {
        assert_resolved("/proj", "/", "/");
        assert_resolved("/proj", "//", "/");
        assert_resolved("/proj", "/.", "/");
        assert_resolved("/proj", "/./", "/");
        assert_resolved("/proj", "/../", "/");
        assert_resolved("/proj", "../", "/");
        assert_resolved("/", ".", "/");
        assert_resolved("/", "./", "/");
        assert_resolved("/", "", "/");
    }

    #[test]
    fn empty_and_dot_paths_are_the_base() {
        assert_resolved("/proj", "", "/proj");
        assert_resolved("/proj", ".", "/proj");
        assert_resolved("/home/user/proj", "./.", "/home/user/proj");
    }

    #[test]
    fn names_made_of_dots_are_ordinary_segments() {
        assert_resolved("/proj", "...", "/proj/...");
        assert_resolved("/proj", ".../a.ex", "/proj/.../a.ex");
        assert_resolved("/proj", ".hidden/a.ex", "/proj/.hidden/a.ex");
        assert_resolved("/proj", "..a/a.ex", "/proj/..a/a.ex");
        assert_resolved("/proj", "a../a.ex", "/proj/a../a.ex");
        assert_resolved("/proj", "a..b", "/proj/a..b");
        assert_resolved("/proj", "lib/a.", "/proj/lib/a.");
        assert_resolved("/proj", ". /a.ex", "/proj/. /a.ex");
        assert_resolved("/proj", ".. /a.ex", "/proj/.. /a.ex");
    }

    #[test]
    fn spaces_quotes_and_special_characters_are_kept() {
        assert_resolved("/proj", "docs/my file.ex", "/proj/docs/my file.ex");
        assert_resolved("/my proj", "a.ex", "/my proj/a.ex");
        assert_resolved("/proj", " /a.ex", "/proj/ /a.ex");
        assert_resolved("/proj", "docs/\"q\".ex", "/proj/docs/\"q\".ex");
        assert_resolved("/proj", "docs/#1:2.ex", "/proj/docs/#1:2.ex");
        assert_resolved("/proj", "a\tb.ex", "/proj/a\tb.ex");
    }

    #[test]
    fn unicode_is_kept() {
        assert_resolved("/proj", "lib/été/日本.ex", "/proj/lib/été/日本.ex");
        assert_resolved("/données", "../été/a.ex", "/été/a.ex");
        assert_resolved("/proj", "lib/e\u{301}.ex", "/proj/lib/e\u{301}.ex");
    }

    #[test]
    fn backslash_is_an_ordinary_character() {
        assert_resolved("/proj", "lib\\a.ex", "/proj/lib\\a.ex");
        assert_resolved("/proj", "lib\\..\\a.ex", "/proj/lib\\..\\a.ex");
        assert_resolved("/proj", "C:\\proj\\a.ex", "/proj/C:\\proj\\a.ex");
        assert_resolved("/proj", "\\a.ex", "/proj/\\a.ex");
    }

    #[test]
    fn every_spelling_of_a_file_gives_the_same_path() {
        let spellings = [
            "lib/a.ex",
            "./lib/a.ex",
            "lib/./a.ex",
            "lib//a.ex",
            "lib/../lib/a.ex",
            "test/../lib/a.ex",
            "../proj/lib/a.ex",
            "../../user/proj/lib/a.ex",
            "/home/user/proj/lib/a.ex",
            "/home/user/proj/./lib/a.ex",
            "/home//user/proj/lib/deep/../a.ex",
            "/../home/user/proj/lib/a.ex",
        ];
        for spelling in spellings {
            assert_resolved("/home/user/proj", spelling, "/home/user/proj/lib/a.ex");
        }
    }

    #[test]
    fn resolving_a_resolved_path_changes_nothing() {
        let paths = [
            "lib/a.ex",
            "../a.ex",
            "lib/",
            "",
            "/",
            "/other//a.ex",
            "lib/../..",
        ];
        for path in paths {
            let resolved = resolve("/home/user/proj", path);
            assert_resolved("/home/user/proj", &resolved, &resolved);
            assert_resolved("/elsewhere", &resolved, &resolved);
        }
    }

    #[test]
    fn very_deep_path() {
        let deep = vec!["dir"; 10_000].join("/");
        assert_resolved("/proj", &deep, &format!("/proj/{deep}"));

        let back = vec![".."; 10_000].join("/");
        assert_resolved("/proj", &format!("{deep}/{back}/a.ex"), "/proj/a.ex");
        assert_resolved("/proj", &format!("{back}/a.ex"), "/a.ex");
    }
}

mod relative {
    use super::*;

    fn assert_relative(from_dir: &str, path: &str, expected: &str) {
        assert_eq!(
            relative(from_dir, path),
            expected,
            "path {path:?} relative to {from_dir:?}"
        );
    }

    #[test]
    fn path_below_the_directory() {
        assert_relative("/proj", "/proj/a.ex", "a.ex");
        assert_relative("/proj", "/proj/lib/a.ex", "lib/a.ex");
        assert_relative("/proj/lib", "/proj/lib/a.ex", "a.ex");
        assert_relative(
            "/home/user/proj",
            "/home/user/proj/lib/deep/a.ex",
            "lib/deep/a.ex",
        );
    }

    #[test]
    fn path_in_a_sibling_directory() {
        assert_relative("/proj/lib", "/proj/test/a.exs", "../test/a.exs");
        assert_relative("/proj/lib/deep", "/proj/test/a.exs", "../../test/a.exs");
        assert_relative("/proj/lib/deep", "/proj/lib/other/a.ex", "../other/a.ex");
    }

    #[test]
    fn path_above_the_directory() {
        assert_relative("/proj/lib", "/proj/a.ex", "../a.ex");
        assert_relative("/proj/lib/deep", "/proj/a.ex", "../../a.ex");
        assert_relative("/home/user/proj", "/a.ex", "../../../a.ex");
    }

    #[test]
    fn path_in_another_tree() {
        assert_relative("/proj", "/other/a.ex", "../other/a.ex");
        assert_relative(
            "/home/user/proj",
            "/tmp/cover/lcov.info",
            "../../../tmp/cover/lcov.info",
        );
    }

    #[test]
    fn directory_at_the_filesystem_root() {
        assert_relative("/", "/a.ex", "a.ex");
        assert_relative("/", "/lib/a.ex", "lib/a.ex");
    }

    #[test]
    fn common_prefix_is_compared_by_whole_segments() {
        assert_relative("/proj", "/project/a.ex", "../project/a.ex");
        assert_relative("/project", "/proj/a.ex", "../proj/a.ex");
        assert_relative("/proj/lib", "/proj/library/a.ex", "../library/a.ex");
        assert_relative("/proj/lib", "/proj/li", "../li");
    }

    #[test]
    fn the_directory_itself_is_a_dot() {
        assert_relative("/proj", "/proj", ".");
        assert_relative("/home/user/proj", "/home/user/proj", ".");
        assert_relative("/", "/", ".");
    }

    #[test]
    fn parent_directories() {
        assert_relative("/proj/lib", "/proj", "..");
        assert_relative("/proj/lib/deep", "/proj", "../..");
        assert_relative("/proj", "/", "..");
        assert_relative("/home/user/proj", "/", "../../..");
    }

    #[test]
    fn trailing_slash_is_kept() {
        assert_relative("/proj", "/proj/lib/", "lib/");
        assert_relative("/proj/lib", "/proj/test/", "../test/");
        assert_relative("/proj/lib", "/proj/", "../");
        assert_relative("/proj", "/proj/", "./");
        assert_relative("/", "/lib/", "lib/");
    }

    #[test]
    fn spaces_unicode_and_special_characters_are_kept() {
        assert_relative("/my proj", "/my proj/docs/my file.ex", "docs/my file.ex");
        assert_relative("/proj/été", "/proj/日本/a.ex", "../日本/a.ex");
        assert_relative("/proj", "/proj/docs/#1:2 \"q\".ex", "docs/#1:2 \"q\".ex");
        assert_relative("/proj", "/proj/lib\\a.ex", "lib\\a.ex");
    }

    #[test]
    fn resolving_the_relative_path_gives_the_path_back() {
        let dirs = ["/", "/proj", "/proj/lib", "/home/user/proj", "/proj/été"];
        let paths = [
            "/",
            "/a.ex",
            "/proj",
            "/proj/",
            "/proj/a.ex",
            "/proj/lib/a.ex",
            "/proj/lib/",
            "/project/a.ex",
            "/home/user/other/a.ex",
            "/tmp/cover/lcov.info",
            "/proj/été/日本.ex",
        ];
        for dir in dirs {
            for path in paths {
                let written = relative(dir, path);
                assert!(
                    !written.starts_with('/'),
                    "{path:?} relative to {dir:?} is {written:?}"
                );
                assert_eq!(
                    resolve(dir, &written),
                    path,
                    "{path:?} written as {written:?} relative to {dir:?}"
                );
            }
        }
    }

    #[test]
    fn very_deep_paths() {
        let deep = vec!["dir"; 10_000].join("/");
        let up = vec![".."; 10_000].join("/");
        assert_relative(
            "/proj",
            &format!("/proj/{deep}/a.ex"),
            &format!("{deep}/a.ex"),
        );
        assert_relative(
            &format!("/proj/{deep}"),
            "/proj/a.ex",
            &format!("{up}/a.ex"),
        );
    }
}

mod is_inside {
    use super::*;

    fn assert_inside(dir: &str, path: &str) {
        assert!(is_inside(dir, path), "{path:?} should be inside {dir:?}");
    }

    fn assert_outside(dir: &str, path: &str) {
        assert!(!is_inside(dir, path), "{path:?} should be outside {dir:?}");
    }

    #[test]
    fn path_below_the_directory_is_inside() {
        assert_inside("/proj", "/proj/a.ex");
        assert_inside("/proj", "/proj/lib/a.ex");
        assert_inside("/proj", "/proj/lib/deep/a.ex");
        assert_inside("/home/user/proj", "/home/user/proj/lib/a.ex");
        assert_inside("/proj", "/proj/lib/");
    }

    #[test]
    fn everything_but_the_root_is_inside_the_root() {
        assert_inside("/", "/a.ex");
        assert_inside("/", "/lib/a.ex");
        assert_outside("/", "/");
    }

    #[test]
    fn the_directory_itself_is_outside() {
        assert_outside("/proj", "/proj");
        assert_outside("/proj", "/proj/");
        assert_outside("/home/user/proj", "/home/user/proj");
    }

    #[test]
    fn parent_directories_are_outside() {
        assert_outside("/home/user/proj", "/home/user");
        assert_outside("/home/user/proj", "/home/user/");
        assert_outside("/home/user/proj", "/home");
        assert_outside("/home/user/proj", "/");
    }

    #[test]
    fn other_trees_are_outside() {
        assert_outside("/proj", "/other/a.ex");
        assert_outside("/home/user/proj", "/home/user/other/a.ex");
        assert_outside("/home/user/proj", "/home/user/a.ex");
        assert_outside("/home/user/proj", "/a.ex");
        assert_outside("/proj/lib", "/proj/test/lib/a.ex");
    }

    #[test]
    fn prefix_is_compared_by_whole_segments() {
        assert_outside("/proj", "/project/a.ex");
        assert_outside("/proj", "/proj2");
        assert_outside("/proj", "/proj.ex");
        assert_outside("/proj", "/pro/a.ex");
        assert_outside("/proj", "/pro");
        assert_outside("/proj/lib", "/proj/library/a.ex");
    }

    #[test]
    fn paths_are_case_sensitive() {
        assert_outside("/proj", "/Proj/a.ex");
        assert_outside("/Proj", "/proj/a.ex");
    }

    #[test]
    fn spaces_and_unicode() {
        assert_inside("/my proj", "/my proj/a.ex");
        assert_outside("/my proj", "/my/proj/a.ex");
        assert_inside("/proj/été", "/proj/été/日本.ex");
        assert_outside("/proj/\u{e9}", "/proj/e\u{301}/a.ex");
    }

    #[test]
    fn resolved_argument_paths() {
        let root = "/home/user/proj";
        let cwd = "/home/user/proj/lib";
        assert_inside(root, &resolve(cwd, "a.ex"));
        assert_inside(root, &resolve(cwd, "../test/a.exs"));
        assert_inside(root, &resolve(cwd, "../../proj/a.ex"));
        assert_outside(root, &resolve(cwd, "../../a.ex"));
        assert_outside(root, &resolve(cwd, "../../other/proj/a.ex"));
        assert_outside(root, &resolve(cwd, ".."));
        assert_outside(root, &resolve(cwd, "/etc/passwd"));
    }
}

mod parent_dir {
    use super::*;

    #[test]
    fn directory_of_a_file() {
        assert_eq!(parent_dir("/proj/test-excuses.txt"), "/proj");
        assert_eq!(
            parent_dir("/home/user/proj/lib/a.ex"),
            "/home/user/proj/lib"
        );
    }

    #[test]
    fn file_at_the_filesystem_root() {
        assert_eq!(parent_dir("/test-excuses.txt"), "/");
    }

    #[test]
    fn the_root_is_its_own_parent() {
        assert_eq!(parent_dir("/"), "/");
    }

    #[test]
    fn trailing_slash_is_not_a_segment() {
        assert_eq!(parent_dir("/proj/lib/"), "/proj");
        assert_eq!(parent_dir("/proj/"), "/");
    }

    #[test]
    fn spaces_and_unicode() {
        assert_eq!(parent_dir("/my proj/my file.txt"), "/my proj");
        assert_eq!(parent_dir("/proj/été/日本.txt"), "/proj/été");
    }

    #[test]
    fn parent_of_a_resolved_file_option() {
        let file = resolve("/home/user/proj/lib", "../excuses/custom.txt");
        assert_eq!(parent_dir(&file), "/home/user/proj/excuses");
        let file = resolve("/home/user/proj", "test-excuses.txt");
        assert_eq!(parent_dir(&file), "/home/user/proj");
    }
}

mod find_excuse_file {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    // A directory of its own under the system temporary directory, removed when
    // dropped. The tests rely on no `test-excuses.txt` existing in the temporary
    // directory or above it.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> TempDir {
            let name = format!(
                "excuse-paths-{}-{}",
                std::process::id(),
                COUNTER.fetch_add(1, Ordering::SeqCst)
            );
            let path = std::env::temp_dir().join(name);
            fs::create_dir_all(&path).expect("creating the temporary directory");
            let path = fs::canonicalize(&path).expect("canonicalizing the temporary directory");
            TempDir(path)
        }

        fn path(&self, relative: &str) -> String {
            let path = if relative.is_empty() {
                self.0.clone()
            } else {
                self.0.join(relative)
            };
            path.to_str().expect("a UTF-8 temporary path").to_string()
        }

        fn dir(&self, relative: &str) -> String {
            let path = self.path(relative);
            fs::create_dir_all(&path).expect("creating a directory");
            path
        }

        fn file(&self, relative: &str) -> String {
            let path = self.path(relative);
            fs::create_dir_all(parent_of(&path)).expect("creating the directory of a file");
            fs::write(&path, "+++\nversion = 1\n+++\n").expect("writing a file");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn parent_of(path: &str) -> &str {
        &path[..path.rfind('/').expect("an absolute path")]
    }

    fn assert_found(start: &str, expected: &str) {
        match find_excuse_file(start) {
            Ok(found) => assert_eq!(found, expected, "searching from {start:?}"),
            Err(err) => panic!("searching from {start:?} failed: {err:?}"),
        }
    }

    fn assert_not_found(start: &str) {
        match find_excuse_file(start) {
            Err(DiscoveryError::NotFound { start: reported }) => assert_eq!(reported, start),
            other => panic!("expected no file from {start:?}, got {other:?}"),
        }
    }

    fn assert_not_a_file(start: &str, expected_path: &str) {
        match find_excuse_file(start) {
            Err(DiscoveryError::NotAFile { path }) => assert_eq!(path, expected_path),
            other => panic!("expected {expected_path:?} not to be a file, got {other:?}"),
        }
    }

    #[test]
    fn file_in_the_start_directory() {
        let tmp = TempDir::new();
        let file = tmp.file("proj/test-excuses.txt");
        assert_found(&tmp.path("proj"), &file);
    }

    #[test]
    fn file_in_the_parent_directory() {
        let tmp = TempDir::new();
        let file = tmp.file("proj/test-excuses.txt");
        assert_found(&tmp.dir("proj/lib"), &file);
    }

    #[test]
    fn file_several_directories_up() {
        let tmp = TempDir::new();
        let file = tmp.file("proj/test-excuses.txt");
        assert_found(&tmp.dir("proj/lib/a/b/c/d"), &file);
    }

    #[test]
    fn nearest_file_wins() {
        let tmp = TempDir::new();
        let outer = tmp.file("mono/test-excuses.txt");
        let inner = tmp.file("mono/apps/web/test-excuses.txt");
        assert_found(&tmp.dir("mono/apps/web/lib"), &inner);
        assert_found(&tmp.path("mono/apps/web"), &inner);
        assert_found(&tmp.path("mono/apps"), &outer);
        assert_found(&tmp.dir("mono/apps/api/lib"), &outer);
    }

    #[test]
    fn file_in_a_child_directory_is_not_found() {
        let tmp = TempDir::new();
        tmp.file("proj/lib/test-excuses.txt");
        assert_not_found(&tmp.path("proj"));
    }

    #[test]
    fn file_in_a_sibling_directory_is_not_found() {
        let tmp = TempDir::new();
        tmp.file("proj/lib/test-excuses.txt");
        assert_not_found(&tmp.dir("proj/test"));
    }

    #[test]
    fn no_file_anywhere() {
        let tmp = TempDir::new();
        assert_not_found(&tmp.dir("proj/lib"));
        assert_not_found(&tmp.path(""));
    }

    #[test]
    fn files_with_other_names_are_not_found() {
        let tmp = TempDir::new();
        tmp.file("proj/test-excuses.txt.bak");
        tmp.file("proj/.test-excuses.txt");
        tmp.file("proj/test-excuses");
        tmp.file("proj/excuses.txt");
        tmp.file("proj/my-test-excuses.txt");
        assert_not_found(&tmp.path("proj"));
    }

    #[test]
    fn empty_file_is_found() {
        let tmp = TempDir::new();
        let file = tmp.path("proj/test-excuses.txt");
        tmp.dir("proj");
        fs::write(&file, "").expect("writing an empty file");
        assert_found(&tmp.path("proj"), &file);
    }

    #[test]
    fn directories_with_spaces_and_unicode() {
        let tmp = TempDir::new();
        let file = tmp.file("my proj été/test-excuses.txt");
        assert_found(&tmp.dir("my proj été/lib 日本/a b"), &file);
    }

    #[test]
    fn start_at_the_filesystem_root() {
        match find_excuse_file("/") {
            Err(DiscoveryError::NotFound { start }) => assert_eq!(start, "/"),
            Ok(found) => assert_eq!(found, "/test-excuses.txt"),
            Err(other) => panic!("unexpected error from the root: {other:?}"),
        }
    }

    #[test]
    fn directory_named_like_the_file_is_an_error() {
        let tmp = TempDir::new();
        let dir = tmp.dir("proj/test-excuses.txt");
        assert_not_a_file(&tmp.path("proj"), &dir);
    }

    #[test]
    fn directory_named_like_the_file_hides_the_files_above() {
        let tmp = TempDir::new();
        tmp.file("proj/test-excuses.txt");
        let dir = tmp.dir("proj/lib/test-excuses.txt");
        assert_not_a_file(&tmp.path("proj/lib"), &dir);
        assert_not_a_file(&tmp.dir("proj/lib/deep"), &dir);
    }

    #[test]
    fn symlink_to_a_file_is_found() {
        let tmp = TempDir::new();
        let target = tmp.file("shared/excuses.txt");
        let link = tmp.path("proj/test-excuses.txt");
        tmp.dir("proj");
        symlink(&target, &link).expect("creating a symlink");
        assert_found(&tmp.dir("proj/lib"), &link);
    }

    #[test]
    fn symlink_to_a_directory_is_an_error() {
        let tmp = TempDir::new();
        let target = tmp.dir("shared");
        let link = tmp.path("proj/test-excuses.txt");
        tmp.dir("proj");
        symlink(&target, &link).expect("creating a symlink");
        assert_not_a_file(&tmp.path("proj"), &link);
    }

    #[test]
    fn broken_symlink_is_an_error() {
        let tmp = TempDir::new();
        tmp.file("proj/test-excuses.txt");
        let link = tmp.path("proj/lib/test-excuses.txt");
        tmp.dir("proj/lib");
        symlink(tmp.path("missing.txt"), &link).expect("creating a symlink");
        assert_not_a_file(&tmp.path("proj/lib"), &link);
    }

    #[test]
    fn parents_are_taken_from_the_text_of_the_start_directory() {
        let tmp = TempDir::new();
        tmp.file("real/test-excuses.txt");
        let target = tmp.dir("real/lib");
        let link = tmp.path("link");
        symlink(&target, &link).expect("creating a symlink");

        assert_found(&target, &tmp.path("real/test-excuses.txt"));
        assert_not_found(&link);

        let beside_link = tmp.file("test-excuses.txt");
        assert_found(&link, &beside_link);
    }

    struct Locked(String);

    impl Locked {
        fn new(dir: &str) -> Locked {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o000))
                .expect("locking a directory");
            Locked(dir.to_string())
        }
    }

    impl Drop for Locked {
        fn drop(&mut self) {
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
        }
    }

    #[test]
    fn directory_that_cannot_be_searched_is_an_error() {
        let tmp = TempDir::new();
        tmp.file("proj/test-excuses.txt");
        let locked_dir = tmp.dir("proj/locked");
        let start = tmp.dir("proj/locked/lib");
        let _locked = Locked::new(&locked_dir);

        if fs::metadata(&start).is_ok() {
            // Running with privileges that ignore permissions: nothing to check.
            return;
        }
        match find_excuse_file(&start) {
            Err(DiscoveryError::Unreadable { path, source }) => {
                assert_eq!(path, format!("{start}/test-excuses.txt"));
                assert_eq!(source.kind(), std::io::ErrorKind::PermissionDenied);
            }
            other => panic!("expected a permission error, got {other:?}"),
        }
    }

    #[test]
    fn file_that_cannot_be_read_is_still_found() {
        let tmp = TempDir::new();
        let file = tmp.file("proj/test-excuses.txt");
        fs::set_permissions(&file, fs::Permissions::from_mode(0o000)).expect("locking a file");
        assert_found(&tmp.dir("proj/lib"), &file);
    }

    #[test]
    fn found_path_is_built_from_the_start_directory() {
        let tmp = TempDir::new();
        tmp.file("proj/test-excuses.txt");
        let start = tmp.dir("proj/lib/deep");
        let found = find_excuse_file(&start).expect("finding the file");
        assert_eq!(
            found,
            format!("{}/test-excuses.txt", parent_dir(parent_dir(&start)))
        );
        assert_eq!(parent_dir(&found), tmp.path("proj"));
    }
}
