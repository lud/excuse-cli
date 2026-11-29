# Changelog

All notable changes to this project will be documented in this file.

## [0.2.0] - 2026-11-29

### 🚀 Features

- *(hasher)* Split source lines and hash line ranges
- *(entry)* Parse and format excuse file entry lines
- *(frontmatter)* Parse the frontmatter and make invalid entries impossible
- *(document)* Parse and write the whole excuse file
- *(coverage)* Model the state of each line of a coverage report
- *(lcov)* Parse LCOV reports into files and line records
- *(paths)* Resolve paths on their text and find the excuse file
- *(entry-checks)* Find stale, missing, misplaced and overlapping entries
- *(comparison)* Report uncovered blocks and entries that excuse nothing
- *(report)* Load the configured coverage report into the model
- *(check)* Run the checks of an excuse file and return its problems
- *(json)* Encode the check response and the errors as JSON
- *(text)* Render the check response and the errors as text
- *(cli)* Add the excuse binary with the check command
- *(atomic-write)* Replace a file through a temporary file, skipped when unchanged
- *(add)* Add ranges to the excuse file, or refuse the request with every problem
- *(cli)* Add the add and rm commands
- *(rehash)* Recompute the hashes of entries by range, by file or for the whole file
- *(relocate)* Move stale entries to the only window of their file holding their code
- *(coverage)* Read reports through a format registry
- *(init)* Create an excuse file from the command line options

### 🚜 Refactor

- *(cli)* Rename the --file option to --exfile
- Drop unreachable branches and excuse the untestable lines

### 📚 Documentation

- Add instructions for coding agents

### 🧪 Testing

- *(paths)* Use tempfile through a shared test directory helper
- *(paths)* Share the permission guard with other tests
- *(atomic-write)* Cover paths that cannot be resolved

### ⚙️ Miscellaneous Tasks

- Check the project's own coverage with excuse
- License under Apache-2.0 and configure git-cliff
- Publish releases with prebuilt binaries from version tags

