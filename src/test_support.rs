use std::fs;
use std::os::unix::fs::PermissionsExt;

// A directory of its own under the system temporary directory, removed when
// dropped. Paths are given relative to it and returned as absolute text.
pub(crate) struct TestDir {
    _dir: tempfile::TempDir,
    root: String,
}

impl TestDir {
    pub(crate) fn new() -> TestDir {
        let dir = tempfile::tempdir().expect("creating the temporary directory");
        let root = fs::canonicalize(dir.path())
            .expect("canonicalizing the temporary directory")
            .to_str()
            .expect("a UTF-8 temporary path")
            .to_string();
        TestDir { _dir: dir, root }
    }

    pub(crate) fn path(&self, relative: &str) -> String {
        if relative.is_empty() {
            self.root.clone()
        } else {
            format!("{}/{relative}", self.root)
        }
    }

    pub(crate) fn dir(&self, relative: &str) -> String {
        let path = self.path(relative);
        fs::create_dir_all(&path).expect("creating a directory");
        path
    }

    pub(crate) fn file(&self, relative: &str, content: impl AsRef<[u8]>) -> String {
        let path = self.path(relative);
        let parent = &path[..path.rfind('/').expect("an absolute path")];
        fs::create_dir_all(parent).expect("creating the directory of a file");
        fs::write(&path, content).expect("writing a file");
        path
    }
}

// Removes the permissions of a file or a directory (all of them with `new`, the
// write ones with `read_only`), and gives them back when dropped. Declare it
// after the `TestDir` so the directory can still be removed.
pub(crate) struct Locked(String);

impl Locked {
    pub(crate) fn new(path: &str) -> Locked {
        fs::set_permissions(path, fs::Permissions::from_mode(0o000)).expect("locking a path");
        Locked(path.to_string())
    }

    pub(crate) fn read_only(path: &str) -> Locked {
        fs::set_permissions(path, fs::Permissions::from_mode(0o555)).expect("locking a path");
        Locked(path.to_string())
    }
}

impl Drop for Locked {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o755));
    }
}

// Runs git in `dir` for the setup of a test, isolated from the git of the
// environment, and returns its stdout.
pub(crate) fn git(dir: &str, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .args([
            "-c",
            "init.defaultBranch=main",
            "-c",
            "user.name=excuse",
            "-c",
            "user.email=excuse@example.com",
            "-c",
            "commit.gpgsign=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .current_dir(dir)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()
        .expect("running git");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("UTF-8 from git")
}

// A git repository at `relative` holding the given files, all committed.
pub(crate) fn committed_repo(tmp: &TestDir, relative: &str, files: &[(&str, &str)]) -> String {
    let dir = tmp.dir(relative);
    git(&dir, &["init", "--quiet"]);
    for (path, content) in files {
        tmp.file(&format!("{relative}/{path}"), content);
    }
    git(&dir, &["add", "--all"]);
    git(
        &dir,
        &["commit", "--quiet", "--allow-empty", "-m", "initial"],
    );
    dir
}
