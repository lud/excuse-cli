// End-to-end tests of the `excuse` binary: what `main` adds around the command
// line code tested in `src/cli/tests.rs` (the process arguments, the current
// directory, the real stdout and stderr, the exit code).

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

const FRONTMATTER: &str =
    "+++\nversion = 1\nformat = \"lcov\"\nreport = \"cover/lcov.info\"\n+++\n";
const SOURCE: &str = "x\na\nb\ny\n";
const REPORT: &str = "SF:lib/a.ex\nDA:1,1\nDA:2,0\nDA:3,0\nDA:4,1\nend_of_record\n";

// Hash of the lines `a` and `b`, established in the hasher tests.
const A_B: &str = "c60f8ba575c1";

fn project(excuses: &str) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().expect("creating the temporary directory");
    fs::create_dir_all(tmp.path().join("lib")).expect("creating lib");
    fs::create_dir_all(tmp.path().join("cover")).expect("creating cover");
    fs::write(tmp.path().join("lib/a.ex"), SOURCE).expect("writing the source");
    fs::write(tmp.path().join("cover/lcov.info"), REPORT).expect("writing the report");
    fs::write(
        tmp.path().join("test-excuses.txt"),
        format!("{FRONTMATTER}{excuses}"),
    )
    .expect("writing the excuse file");
    tmp
}

fn excuse(cwd: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_excuse"))
        .args(args)
        .current_dir(cwd)
        .output()
        .expect("running excuse")
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("UTF-8 on stdout")
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("UTF-8 on stderr")
}

#[test]
fn check_without_problems_exits_with_0() {
    let tmp = project(&format!("lib/a.ex:2-3 {A_B} a reason\n"));
    let output = excuse(tmp.path(), &["check"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "status: ok\n\
         excuse_file: test-excuses.txt\n\
         report: cover/lcov.info\n\
         lines:\n\
         \x20 covered: 2\n\
         \x20 excused: 2\n\
         \x20 unexcused: 0\n\
         entry_problems: 0\n\
         coverage_problems: 0\n"
    );
    assert_eq!(stderr(&output), "");
}

#[test]
fn check_with_problems_exits_with_1() {
    let tmp = project("");
    let output = excuse(tmp.path(), &["check"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        stdout(&output).contains("    range: lib/a.ex:2-3\n"),
        "{}",
        stdout(&output)
    );
    assert_eq!(stderr(&output), "");
}

#[test]
fn the_current_directory_of_the_process_is_used() {
    let tmp = project("");
    let output = excuse(&tmp.path().join("lib"), &["check"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(
        text.contains("excuse_file: ../test-excuses.txt\n"),
        "{text}"
    );
    assert!(text.contains("    range: a.ex:2-3\n"), "{text}");
}

#[test]
fn json_output() {
    let tmp = project("");
    let output = excuse(tmp.path(), &["check", "--format", "json"]);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    let value: serde_json::Value = serde_json::from_str(&stdout(&output)).expect("valid JSON");
    assert_eq!(value["status"], "problems_found");
    assert_eq!(value["coverage_problems"][0]["range"], "lib/a.ex:2-3");
    assert_eq!(stderr(&output), "");
}

#[test]
fn error_exits_with_2() {
    let tmp = tempfile::tempdir().expect("creating the temporary directory");
    let output = excuse(tmp.path(), &["check"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout(&output), "");
    assert_eq!(
        stderr(&output),
        "error: no test-excuses.txt found in . or its parent directories\n"
    );
}

#[test]
fn argument_error_exits_with_2() {
    let tmp = project("");
    let output = excuse(tmp.path(), &["check", "--nope"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout(&output), "");
    assert!(stderr(&output).contains("--nope"), "{}", stderr(&output));
}

#[test]
fn version_exits_with_0() {
    let tmp = tempfile::tempdir().expect("creating the temporary directory");
    let output = excuse(tmp.path(), &["--version"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        format!("excuse {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[cfg(unix)]
mod current_directory_that_is_not_utf8 {
    use super::*;
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;

    // A directory whose name is not valid UTF-8, or nothing when the filesystem
    // refuses such names.
    fn odd_directory(tmp: &tempfile::TempDir) -> Option<PathBuf> {
        let path = tmp.path().join(OsStr::from_bytes(b"caf\xe9"));
        fs::create_dir(&path).ok()?;
        Some(path)
    }

    #[test]
    fn check_is_an_error() {
        let tmp = tempfile::tempdir().expect("creating the temporary directory");
        let Some(cwd) = odd_directory(&tmp) else {
            return;
        };
        let output = excuse(&cwd, &["check"]);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(stdout(&output), "");
        let text = stderr(&output);
        assert!(text.starts_with("error: "), "{text}");
        assert!(text.contains("current directory"), "{text}");
    }

    #[test]
    fn check_is_a_json_error_when_json_is_asked() {
        let tmp = tempfile::tempdir().expect("creating the temporary directory");
        let Some(cwd) = odd_directory(&tmp) else {
            return;
        };
        let output = excuse(&cwd, &["check", "--format", "json"]);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(stdout(&output), "");
        let value: serde_json::Value =
            serde_json::from_str(&stderr(&output)).expect("valid JSON on stderr");
        assert_eq!(value["error"]["code"], "current_dir_unavailable");
        assert_eq!(value["error"]["details"], serde_json::json!({}));
        assert!(
            !value["error"]["message"]
                .as_str()
                .expect("a message")
                .is_empty()
        );
    }

    #[test]
    fn help_and_version_still_work() {
        let tmp = tempfile::tempdir().expect("creating the temporary directory");
        let Some(cwd) = odd_directory(&tmp) else {
            return;
        };
        let output = excuse(&cwd, &["--version"]);
        assert_eq!(output.status.code(), Some(0));
        let output = excuse(&cwd, &["--help"]);
        assert_eq!(output.status.code(), Some(0));
        assert!(stdout(&output).contains("Usage:"), "{}", stdout(&output));
    }

    #[test]
    fn argument_errors_are_reported_first() {
        let tmp = tempfile::tempdir().expect("creating the temporary directory");
        let Some(cwd) = odd_directory(&tmp) else {
            return;
        };
        let output = excuse(&cwd, &["check", "--nope"]);
        assert_eq!(output.status.code(), Some(2));
        assert!(stderr(&output).contains("--nope"), "{}", stderr(&output));
    }
}

#[test]
fn add_writes_the_entry_and_exits_with_0() {
    let tmp = project("");
    let output = excuse(tmp.path(), &["add", "lib/a.ex:2-3", "a reason"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "status: ok\n\
         excuse_file: test-excuses.txt\n\
         added: 1\n\
         \x20 - range: lib/a.ex:2-3\n\
         \x20   reason: a reason\n"
    );
    assert_eq!(stderr(&output), "");
    assert_eq!(
        fs::read_to_string(tmp.path().join("test-excuses.txt")).expect("reading the excuses"),
        format!("{FRONTMATTER}\nlib/a.ex:2-3 {A_B} a reason\n")
    );

    let output = excuse(tmp.path(), &["check"]);
    assert_eq!(output.status.code(), Some(0), "{}", stdout(&output));
}

#[test]
fn refused_add_exits_with_2() {
    let tmp = project("");
    let output = excuse(&tmp.path().join("lib"), &["add", "a.ex:1", "a reason"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout(&output), "");
    assert_eq!(
        stderr(&output),
        "error: cannot add to the excuse file ../test-excuses.txt: the request has 1 problem\n\
         \x20 a.ex:1: covered lines: 1\n"
    );
    assert_eq!(
        fs::read_to_string(tmp.path().join("test-excuses.txt")).expect("reading the excuses"),
        FRONTMATTER
    );
}

#[test]
fn rm_removes_the_entry_and_exits_with_0() {
    let tmp = project(&format!("lib/a.ex:2-3 {A_B} a reason\n"));
    let output = excuse(tmp.path(), &["rm", "lib/a.ex:2-3"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(
        stdout(&output),
        "status: ok\n\
         excuse_file: test-excuses.txt\n\
         removed: 1\n\
         \x20 - entry: lib/a.ex:2-3\n\
         \x20   line: 6\n\
         \x20   reason: a reason\n\
         skipped: 0\n"
    );
    assert_eq!(stderr(&output), "");
    assert_eq!(
        fs::read_to_string(tmp.path().join("test-excuses.txt")).expect("reading the excuses"),
        FRONTMATTER
    );
}

#[test]
fn refused_rm_exits_with_2() {
    let tmp = project("");
    let output = excuse(&tmp.path().join("lib"), &["rm", "a.ex:1"]);
    assert_eq!(output.status.code(), Some(2));
    assert_eq!(stdout(&output), "");
    assert_eq!(
        stderr(&output),
        "error: cannot remove from the excuse file ../test-excuses.txt: the request has 1 problem\n\
         \x20 a.ex:1: no entry at this range\n"
    );
}
