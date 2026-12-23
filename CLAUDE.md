# excuse-cli

`excuse` is a coverage waiver tool. It does not compute coverage: it reads the reports produced
by existing coverage tools (LCOV, Cobertura XML, ...) and checks them against an excuse file
listing the lines that are deliberately left untested, each with a reason. Tested plus excused
must always account for 100% of the code.

The check fails on, among other problems:

- An uncovered line that has no excuse: untested code cannot slip in silently.
- An excused line that is now covered: new coverage must be acknowledged by removing the
  excuse.
- A stale excuse, whose code changed since it was recorded.

Each excuse is an entry holding a range (a file with a line or a line range), a hash of the
excused content, and a reason. The hash lets the tool relocate entries when code moves, and
invalidates them when the excused code changes.

The tool is meant to be driven by coding agents as much as by humans, and is language-agnostic.
Every operation must be automatable: non-interactive commands, deterministic exit codes,
machine-readable output, and messages that tell the caller what to fix. Anything the tool cannot
decide on its own is reported, never guessed.

## Project

- Rust. The crate is `excuse-cli`; the binary is `excuse` (declared in `Cargo.toml`).
- Build and test with `cargo build` and `cargo test`.

## Architecture

- **Core**: one function per command, taking an options struct (or scalar arguments) and
  returning a serializable response struct. No argument parsing, no printing, no exiting.
- **CLI**: built with Clap. Turns arguments into the core's input, calls the core, and renders
  the response as JSON (`--format json`) or as text formatted in the command's module.
- Vocabulary: a **range** is `path:start-end` (`path:12` is `path:12-12`); an **entry** is a
  range, a hash and a reason in the excuse file; **problems** are things the user must fix in
  their code, coverage or entries, returned in the response (`PROBLEMS_FOUND`), split into
  coverage problems and entry problems; **errors** mean the tool cannot work and interrupt the
  command (`CANNOT_RUN`).
- Exit codes are named constants (`OK`, `PROBLEMS_FOUND`, `CANNOT_RUN`); never use bare
  numbers. Responses carry `OK` or `PROBLEMS_FOUND`; the CLI maps errors to `CANNOT_RUN`.
- Errors: one serializable `thiserror` enum in the core, used directly by the CLI (no
  `anyhow`). Each variant carries its context (paths, ranges) and has a stable `code()`.
  Errors go to stderr only: text, or one JSON document with `--format json`.
- Detect and return every problem a command can find, not just the first: text output truncates
  each kind of problem (limits configurable in the frontmatter), JSON output has them all.
- Warnings go through a callback given to the core: printed to stderr in text mode, no-op in
  JSON mode.
- Coverage formats live in a single registry (name, known tools, usual file names, parser);
  declaring a format makes it available everywhere.

## Testing

The core must be thoroughly tested. Hunting for edge cases is a primary part of every change,
not an afterthought: a tool that guards coverage for others cannot have blind spots of its own.

- Every core function gets tests for the nominal case **and** for the edge cases around it.
  Before considering a change done, list the edge cases it could meet and make sure each one
  has a test or is rejected with a clear error.
- For bug fixes, write the failing test first, see it fail, then fix.

Edge cases this domain is full of, to check for every relevant change:

- Source files: empty file, no trailing newline, CRLF and mixed line endings, a UTF-8 BOM,
  non-UTF-8 content, whitespace-only lines, tabs vs spaces in indentation, very long files.
- Ranges: line 0, a range whose end is before its start, a single-line range (`10-10`),
  ranges past the end of the file, paths with spaces, quotes, unicode, `./` prefixes, `..`
  segments, absolute paths, Windows separators.
- Excuse file: missing or malformed frontmatter, unknown version, unknown keys, empty reason,
  extra spaces, blank lines, comment paragraphs before entries and at the end of the file, paths
  containing `#`, duplicate or overlapping entries, unsorted entries.
- Hashing and relocation: identical blocks appearing several times, a block moved to the start
  or the end of the file, a file that shrank below the block size, a block that only changed in
  indentation (different hash by design), trailing whitespace and CRLF (same hash by design).
- Coverage reports: absolute and relative paths, files listed twice, files missing on disk,
  lines past the end of the file, zero-hit and non-instrumented lines, empty reports.

## Commits

Conventional commits: `type(scope): Summary`, for example `feat(hasher): Hash a range of lines`.
