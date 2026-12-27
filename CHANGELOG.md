# Changelog

All notable changes to this project will be documented in this file.

## [0.7.1] - 2026-12-27

### ⚙️ Miscellaneous Tasks

- *(release)* Publish the Linux binaries without waiting for macOS

## [0.7.0] - 2026-12-27

### 🚀 Features

- *(relocate)* Follow moved code with git and add the move command

### ⚙️ Miscellaneous Tasks

- Remove the spec-test-review skill and the implement-tests agent

## [0.6.0] - 2026-12-24

### 🚀 Features

- *(document)* Group excuse entries by path

## [0.4.0] - 2026-12-17

### 🚀 Features

- *(explain)* Add the explain command

### 📚 Documentation

- *(skills)* Reworded skills description

## [0.3.1] - 2026-12-17

### 🚀 Features

- *(check)* Keep only the end of the coverage command output
- *(show)* Show the entries of the excuse file with their code

### 🚜 Refactor

- *(range_match)* Share the range matching of rm and rehash

### 📚 Documentation

- *(skills)* Installation guides update

### ⚙️ Miscellaneous Tasks

- Keep the spec-test-review skill and the implement-tests agent in the repository

## [0.3.0] - 2026-12-10

### 🚀 Features

- *(skill)* Add an agent skill to install and use excuse
- *(cli)* Describe every command, argument and option in the help
- *(init)* Write the coverage command in the excuse file
- *(check)* Run the coverage command before checking with --run-coverage
- *(hook)* Add the mailbox for the next turn of the agent
- *(hook)* Deliver the mailbox to the agent with the user-prompt-submit hook
- *(hook)* Check the coverage at the end of each turn with the stop hook
- *(hook)* Send the agent back 5 times at most in a turn
- *(hook)* Configure the claude code check with its options
- *(hook)* Gate tool calls with the claude code check
- *(hook)* Rename the user-prompt-submit hook command to receive
- *(hook)* Answer any hook event with the claude code check
- *(hook)* Verify that the claude code hooks can work

### 🚜 Refactor

- *(parser)* Name invalid ranges with the vocabulary of the spec
- Drop two unreachable branches that newer compilers count as lines

### 📚 Documentation

- *(skill)* Run the coverage through excuse check --run-coverage

### 🧪 Testing

- Add missing tests on hooks
- *(cli)* Accept a hook that exits before reading its input

### ⚙️ Miscellaneous Tasks

- Let dependabot update cargo dependencies and github actions
- Run the tests and the coverage check on pull requests
- Pin the rust toolchain and let dependabot update it
- Configure the coverage command of the excuse file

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

