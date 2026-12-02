use std::error::Error as _;
use std::fs;
use std::os::unix::fs::symlink;

use super::*;
use crate::test_support::{Locked, TestDir, committed_repo, git};

const FILES: &[(&str, &str)] = &[
    ("lib/a.ex", "a\n"),
    ("lib/b.ex", "b\n"),
    (".gitignore", "cover/\n"),
];

fn repo(tmp: &TestDir) -> String {
    committed_repo(tmp, "repo", FILES)
}

fn state(cwd: &str) -> String {
    read_tree_state(cwd, "git")
        .expect("the state of the tree")
        .expect("a repository")
}

fn git_cause(result: Result<Option<String>, Error>) -> String {
    match result {
        Err(error @ Error::GitUnavailable { .. }) => {
            assert_eq!(error.code(), "git_unavailable");
            error.source().expect("a cause").to_string()
        }
        other => panic!("expected git_unavailable, got {other:?}"),
    }
}

mod repository {
    use super::*;

    #[test]
    fn outside_a_repository_there_is_no_state() {
        let tmp = TestDir::new();
        let dir = tmp.dir("plain");
        tmp.file("plain/lib/a.ex", "a\n");
        assert_eq!(read_tree_state(&dir, "git").expect("no failure"), None);
    }

    #[test]
    fn outside_a_repository_git_is_not_run() {
        let tmp = TestDir::new();
        let dir = tmp.dir("plain");
        assert_eq!(
            read_tree_state(&dir, "/nonexistent/git").expect("no failure"),
            None
        );
    }

    #[test]
    fn an_unchanged_tree_gives_the_same_state() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        assert_eq!(state(&dir), state(&dir));
    }

    #[test]
    fn a_subdirectory_gives_the_state_of_the_whole_repository() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        tmp.file("repo/lib/a.ex", "changed\n");
        tmp.dir("repo/lib/deep/er");
        assert_eq!(state(&format!("{dir}/lib")), state(&dir));
        assert_eq!(state(&format!("{dir}/lib/deep/er")), state(&dir));

        let before = state(&format!("{dir}/lib/deep/er"));
        tmp.file("repo/lib/b.ex", "changed\n");
        assert_ne!(state(&format!("{dir}/lib/deep/er")), before);
    }

    #[test]
    fn a_worktree_whose_git_is_a_file() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let worktree = tmp.path("worktree");
        git(&dir, &["worktree", "add", "--quiet", &worktree]);
        assert!(
            fs::metadata(format!("{worktree}/.git"))
                .expect("a .git")
                .is_file()
        );
        let before = state(&worktree);
        assert_eq!(state(&worktree), before);
        tmp.file("worktree/lib/a.ex", "changed\n");
        assert_ne!(state(&worktree), before);
    }

    #[test]
    fn a_repository_without_commits() {
        let tmp = TestDir::new();
        let dir = tmp.dir("repo");
        git(&dir, &["init", "--quiet"]);
        let empty = state(&dir);
        assert_eq!(state(&dir), empty);

        tmp.file("repo/lib/a.ex", "a\n");
        let one_file = state(&dir);
        assert_ne!(one_file, empty);
        assert_eq!(state(&dir), one_file);

        tmp.file("repo/lib/a.ex", "changed\n");
        assert_ne!(state(&dir), one_file);
    }
}

mod changes {
    use super::*;

    #[test]
    fn a_modified_file_and_each_further_change_of_it() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let clean = state(&dir);
        tmp.file("repo/lib/a.ex", "first change\n");
        let first = state(&dir);
        assert_ne!(first, clean);
        tmp.file("repo/lib/a.ex", "second change\n");
        let second = state(&dir);
        assert_ne!(second, first);
        assert_ne!(second, clean);
    }

    #[test]
    fn a_change_undone_gives_the_state_back() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let clean = state(&dir);
        tmp.file("repo/lib/a.ex", "changed\n");
        tmp.file("repo/lib/a.ex", "a\n");
        assert_eq!(state(&dir), clean);
    }

    #[test]
    fn a_file_rewritten_with_the_same_content_changes_nothing() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        tmp.file("repo/lib/a.ex", "changed\n");
        let before = state(&dir);
        std::thread::sleep(std::time::Duration::from_millis(20));
        tmp.file("repo/lib/a.ex", "changed\n");
        assert_eq!(state(&dir), before);
    }

    #[test]
    fn a_deleted_file() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let clean = state(&dir);
        fs::remove_file(tmp.path("repo/lib/a.ex")).expect("removing a file");
        assert_ne!(state(&dir), clean);
    }

    #[test]
    fn an_untracked_file_and_each_change_of_it() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let clean = state(&dir);
        tmp.file("repo/lib/new.ex", "new\n");
        let added = state(&dir);
        assert_ne!(added, clean);
        tmp.file("repo/lib/new.ex", "newer\n");
        assert_ne!(state(&dir), added);
    }

    #[test]
    fn files_of_an_untracked_directory_are_watched_one_by_one() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        tmp.file("repo/new/deep/one.ex", "one\n");
        tmp.file("repo/new/two.ex", "two\n");
        let before = state(&dir);
        tmp.file("repo/new/deep/one.ex", "changed\n");
        let after_one = state(&dir);
        assert_ne!(after_one, before);
        tmp.file("repo/new/three.ex", "three\n");
        assert_ne!(state(&dir), after_one);
    }

    #[test]
    fn ignored_files_are_not_watched() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let clean = state(&dir);
        tmp.file("repo/cover/lcov.info", "SF:lib/a.ex\nend_of_record\n");
        assert_eq!(state(&dir), clean);
        tmp.file("repo/cover/lcov.info", "changed\n");
        assert_eq!(state(&dir), clean);
    }

    #[test]
    fn a_commit_changes_the_state() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let clean = state(&dir);
        tmp.file("repo/lib/a.ex", "changed\n");
        let modified = state(&dir);
        git(&dir, &["commit", "--quiet", "--all", "-m", "change"]);
        let committed = state(&dir);
        assert_ne!(committed, clean);
        assert_ne!(committed, modified);
    }

    #[test]
    fn an_empty_commit_changes_the_state() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let before = state(&dir);
        git(&dir, &["commit", "--quiet", "--allow-empty", "-m", "empty"]);
        assert_ne!(state(&dir), before);
    }

    #[test]
    fn paths_with_spaces_quotes_unicode_and_newlines() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        for name in [
            "a b.ex",
            "quote\".ex",
            "caf\u{e9}.ex",
            "new\nline.ex",
            "tab\t.ex",
        ] {
            let path = format!("repo/odd/{name}");
            tmp.file(&path, "one\n");
            let before = state(&dir);
            tmp.file(&path, "two\n");
            assert_ne!(state(&dir), before, "untracked {name:?}");

            git(&dir, &["add", "--all"]);
            git(&dir, &["commit", "--quiet", "-m", "odd"]);
            let committed = state(&dir);
            tmp.file(&path, "three\n");
            let modified = state(&dir);
            assert_ne!(modified, committed, "tracked {name:?}");
            tmp.file(&path, "four\n");
            assert_ne!(state(&dir), modified, "tracked again {name:?}");
            git(&dir, &["commit", "--quiet", "--all", "-m", "odd again"]);
        }
    }

    #[test]
    fn a_renamed_file_changed_after_the_rename() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        git(&dir, &["mv", "lib/a.ex", "lib/renamed.ex"]);
        let renamed = state(&dir);
        tmp.file("repo/lib/renamed.ex", "changed\n");
        assert_ne!(state(&dir), renamed);
    }

    #[test]
    fn an_untracked_symlink_is_followed() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let target = tmp.file("outside/target.ex", "one\n");
        symlink(&target, tmp.path("repo/lib/link.ex")).expect("a symlink");
        let before = state(&dir);
        tmp.file("outside/target.ex", "two\n");
        assert_ne!(state(&dir), before);
    }
}

mod paths_without_content {
    use super::*;

    #[test]
    fn an_unreadable_file_is_part_of_the_state_by_its_path() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let clean = state(&dir);
        let secret = tmp.file("repo/lib/secret.ex", "secret\n");
        let _locked = Locked::new(&secret);
        let with_secret = state(&dir);
        assert_ne!(with_secret, clean);
        assert_eq!(state(&dir), with_secret);
    }

    #[test]
    fn a_nested_repository_is_part_of_the_state_by_its_path() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let clean = state(&dir);
        committed_repo(&tmp, "repo/nested", &[("x.ex", "x\n")]);
        let with_nested = state(&dir);
        assert_ne!(with_nested, clean);
        assert_eq!(state(&dir), with_nested);
    }

    // Reading a pipe would wait for a writer that never comes.
    #[test]
    fn a_symlink_to_a_pipe_is_part_of_the_state_by_its_path() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let clean = state(&dir);
        let pipe = tmp.path("outside.fifo");
        let status = std::process::Command::new("mkfifo")
            .arg(&pipe)
            .status()
            .expect("running mkfifo");
        assert!(status.success());
        symlink(&pipe, tmp.path("repo/lib/pipe.ex")).expect("a symlink");
        let with_pipe = state(&dir);
        assert_ne!(with_pipe, clean);
        assert_eq!(state(&dir), with_pipe);
    }

    #[test]
    fn a_dangling_symlink_is_part_of_the_state_by_its_path() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let clean = state(&dir);
        symlink(tmp.path("missing"), tmp.path("repo/lib/dangling.ex")).expect("a symlink");
        let with_link = state(&dir);
        assert_ne!(with_link, clean);
        assert_eq!(state(&dir), with_link);
    }
}

mod repository_left_untouched {
    use super::*;

    // A file whose timestamps changed but not its content is clean for git, which
    // refreshes its index when it may take its optional locks.
    #[test]
    fn the_index_is_not_rewritten() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        std::thread::sleep(std::time::Duration::from_millis(20));
        tmp.file("repo/lib/a.ex", "a\n");
        let index = format!("{dir}/.git/index");
        let before = fs::read(&index).expect("reading the index");
        state(&dir);
        assert_eq!(fs::read(&index).expect("reading the index"), before);
        assert!(!fs::exists(format!("{dir}/.git/index.lock")).expect("looking"));
    }

    #[test]
    fn nothing_is_written_in_the_working_tree() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        state(&dir);
        assert_eq!(git(&dir, &["status", "--porcelain", "--ignored"]), "");
    }
}

mod git_failures {
    use super::*;

    #[test]
    fn git_that_cannot_start() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let expected = std::process::Command::new("/nonexistent/git")
            .spawn()
            .expect_err("no such program")
            .to_string();
        assert_eq!(
            git_cause(read_tree_state(&dir, "/nonexistent/git")),
            expected
        );
    }

    fn assert_git_failed(cause: &str) {
        assert!(cause.starts_with("git "), "{cause}");
        assert!(cause.contains(" exited with code 128: "), "{cause}");
        assert!(!cause.ends_with('\n'), "{cause:?}");
        let stderr = cause.split_once(": ").expect("a stderr").1;
        assert!(!stderr.trim().is_empty(), "{cause}");
    }

    #[test]
    fn a_git_file_pointing_nowhere() {
        let tmp = TestDir::new();
        let dir = tmp.dir("repo");
        tmp.file("repo/.git", format!("gitdir: {}\n", tmp.path("missing")));
        assert_git_failed(&git_cause(read_tree_state(&dir, "git")));
    }

    #[test]
    fn an_empty_git_directory() {
        let tmp = TestDir::new();
        let dir = tmp.dir("repo");
        tmp.dir("repo/.git");
        assert_git_failed(&git_cause(read_tree_state(&dir, "git")));
    }

    #[test]
    fn a_broken_repository_found_from_a_subdirectory() {
        let tmp = TestDir::new();
        tmp.dir("repo/.git");
        let sub = tmp.dir("repo/lib/deep");
        assert_git_failed(&git_cause(read_tree_state(&sub, "git")));
    }

    #[test]
    fn an_unreadable_git_directory() {
        let tmp = TestDir::new();
        let dir = repo(&tmp);
        let _locked = Locked::new(&format!("{dir}/.git"));
        let result = read_tree_state(&dir, "git");
        assert!(
            matches!(result, Err(Error::GitUnavailable { .. })),
            "{result:?}"
        );
    }
}
