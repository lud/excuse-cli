use std::path::PathBuf;

use git2::{DiffOptions, ErrorCode, ObjectType, Oid, Patch, Repository};

use crate::error::Error;
use crate::excuse_hasher::LineSet;
use crate::paths;

pub(crate) struct Baseline {
    name: String,
    repository: Repository,
    dir: String,
    dir_in_workdir: PathBuf,
    tree: Oid,
}

impl Baseline {
    // `None` when there is nothing to compare with: without a commit to look up, a
    // directory outside a repository and a repository without a commit are not errors.
    pub(crate) fn open(dir: &str, commit: Option<&str>) -> Result<Option<Baseline>, Error> {
        let name = commit.unwrap_or("HEAD").to_string();
        let repository = match Repository::discover(dir) {
            Ok(repository) => repository,
            Err(error) if error.code() == ErrorCode::NotFound => {
                return match commit {
                    Some(_) => Err(unusable(&name, "not in a git repository")),
                    None => Ok(None),
                };
            }
            Err(error) => return Err(unusable(&name, error.message())),
        };
        let found = match commit {
            Some(commit) => repository.revparse_single(commit),
            None => match repository.head() {
                Err(error) if error.code() == ErrorCode::UnbornBranch => return Ok(None),
                head => head.and_then(|head| head.peel(ObjectType::Commit)),
            },
        };
        let tree = found
            .and_then(|object| object.peel_to_commit())
            .map(|commit| commit.tree_id())
            .map_err(|error| unusable(&name, error.message()))?;
        // Git gives the working tree with its symlinks resolved.
        let dir_in_workdir = std::fs::canonicalize(dir)
            .expect("the directory of the excuse file exists")
            .strip_prefix(repository.workdir().expect("a working tree"))
            .expect("the directory is in the working tree discovered from it")
            .to_path_buf();
        Ok(Some(Baseline {
            name,
            repository,
            dir: dir.to_string(),
            dir_in_workdir,
            tree,
        }))
    }

    // The content the commit holds for the file at this path, in the directory given to
    // `open`.
    pub(crate) fn read(&self, path: &str) -> Result<Option<Vec<u8>>, Error> {
        let failed = |error: git2::Error| unusable(&self.name, error.message());
        let tree = self.repository.find_tree(self.tree).map_err(failed)?;
        let relative = self.dir_in_workdir.join(paths::relative(&self.dir, path));
        let entry = match tree.get_path(&relative) {
            Err(error) if error.code() == ErrorCode::NotFound => return Ok(None),
            entry => entry,
        };
        let object = entry
            .and_then(|entry| entry.to_object(&self.repository))
            .map_err(failed)?;
        Ok(object.as_blob().map(|blob| blob.content().to_vec()))
    }
}

fn unusable(baseline: &str, cause: &str) -> Error {
    Error::GitBaselineUnusable {
        baseline: baseline.to_string(),
        source: cause.into(),
    }
}

// Where the lines of `range` in `old` are in `new`, when they all remain next to each
// other.
pub(crate) fn follow_range(old: &LineSet, new: &LineSet, range: (u32, u32)) -> Option<(u32, u32)> {
    let mut options = DiffOptions::new();
    options.context_lines(0).force_text(true);
    let (old, new) = (old.normalized(), new.normalized());
    let patch = Patch::from_buffers(&old, None, &new, None, Some(&mut options))
        .expect("comparing two texts");
    // For each change: the first old line at or after it, then the numbers of lines it
    // removes and adds.
    let changes: Vec<(u32, u32, u32)> = (0..patch.num_hunks())
        .map(|index| {
            let (hunk, _) = patch.hunk(index).expect("a hunk of the patch");
            // A pure insertion is numbered by the line it follows.
            let first = hunk.old_start() + u32::from(hunk.old_lines() == 0);
            (first, hunk.old_lines(), hunk.new_lines())
        })
        .collect();
    let follow = |line: u32| {
        let mut followed = line;
        for &(first, removed, added) in changes.iter().take_while(|change| change.0 <= line) {
            if line < first + removed {
                return None;
            }
            followed = followed + added - removed;
        }
        Some(followed)
    };
    let lines: Vec<u32> = (range.0..=range.1).map(follow).collect::<Option<_>>()?;
    let (start, end) = (*lines.first()?, *lines.last()?);
    (end - start == range.1 - range.0).then_some((start, end))
}
