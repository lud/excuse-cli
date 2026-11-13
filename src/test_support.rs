use std::fs;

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
