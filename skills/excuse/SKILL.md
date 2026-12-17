---
name: excuse
description: Must-read when working with `excuse`, a coverage waiver tool that checks a coverage report against an excuse file listing the lines deliberately left untested, each with a reason. Covers installing and using it. Use when a project has a `test-excuses.txt` file, when `excuse check` fails, when setting up `excuse` or its Claude Code hooks in a project, or when writing code and tests in a project that uses it.
---

# excuse

`excuse` does not compute coverage. It reads the report written by the project's
coverage tool and checks it against `test-excuses.txt`, which lists the lines
deliberately left untested, each with a reason. Tested lines plus excused lines
must account for all the code.

To install `excuse` or set it up in a project, read [install.md](install.md).

When working with `excuse` in Claude Code [claude-code.md](claude-code.md) is a
must-read. It sets up the coverage command for agents running in parallel, and
configures excuse hooks directly or helps with other tools that uses hooks.

Every line of code is there because a test needs it. An excuse is the rare exception, for
code that must exist and that no test can reach.

## The rule

`excuse check` passes before the work is handed over: a commit, a pull request, a task
reported as done. Run it as `excuse check --run-coverage`: it runs the `coverage_command`
of the excuse file, then checks the report that command wrote. Plain `excuse check` reads
the report as it is and runs no test.

## Commands

- `excuse init --coverage-format lcov --coverage-report <path> --coverage-command <command>`:
  creates `test-excuses.txt` in the current directory, pointing to the coverage report and
  recording the shell command that writes it (the command of each language is in
  [install.md](install.md)). The command runs with `sh -c` from the directory of the excuse
  file.
- `excuse check [--run-coverage]`: compares the report with the excuse file and lists every
  problem. Writes nothing. `--run-coverage` first runs the `coverage_command`, and fails if
  the command fails or leaves the report unchanged.
- `excuse show [path]...`: shows the entries of the excuse file with their code, 5 per
  page (`--page N`, `--per-page N` or `--all`), with 3 lines of context (`-C N`). Paths
  keep only the entries of these files or directories. `--no-snippets` shows the entries
  without their code.
- `excuse add <range>... <reason>`: excuses ranges of uncovered code, with one reason for
  all.
- `excuse rm <range>...`: removes the entries at exactly these ranges.
- `excuse relocate`: moves stale entries to where their exact code now is in the same
  file.
- `excuse rehash <range>... | --in <path> | --all`: accepts changed code for existing
  entries by recording the hash of their current code.

A range is `path:start-end` or `path:line`, the path relative to the current directory.
Every command takes `--format json` for machine-readable output. Exit codes: `0` no
problem, `1` problems found, `2` the command could not run (the message says why). The
excuse file is found by walking up from the current directory, or named with `--exfile
<path>`.

## Principles

- Run `excuse check --run-coverage` whenever the tests go green.
- For each uncovered block, ask why the code is there. If it answers a real need, write a
  test for it, even when no test asked for that case yet. If it is noise, or handles a
  situation that cannot happen, remove it.
- Excuse last, once the code has settled. An excuse is pinned to a hash of its code, so an
  excuse written before a refactor will likely go stale.
- Keep production code in the coverage report. Hiding it with the ignore comments or
  settings of the coverage tool skips the excuse file and its reasons.

## Writing a reason

The reason says why no test can reach this code, specifically: "Removes the temporary file
after a failed rename, which tests cannot cause without root". "Error handling",
"unreachable" or "hard to test" say nothing. When the reason stops being true, the excuse
goes.

## Example: a TDD loop

One way to fit `excuse` in, among others:

1. Write a failing test, implement until the tests are green.
2. Run `excuse check --run-coverage`. Test or remove the uncovered code; no excuse yet.
3. Refactor until the tests are green again.
4. Run `excuse check --run-coverage`. Fix the entry problems the refactor caused, and
   excuse what remains uncovered, as a last resort.

## Fixing problems

`excuse check` reports each problem by its `kind`:

| Kind                         | Fix                                                                                                                                                                                                                             |
| ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `uncovered`                  | Test or remove the code (see Principles); `excuse add` as a last resort.                                                                                                                                                        |
| `stale`                      | Run `excuse relocate`: it moves the entries whose code only moved. If still stale, the code changed: reread the reason against the new code. Still true: `excuse rehash <range>`. Code gone or now tested: `excuse rm <range>`. |
| `past_end_of_file`           | The code moved up or was deleted: handle like `stale`.                                                                                                                                                                          |
| `missing_file`, `not_a_file` | File renamed or moved: `excuse rm` the old range, `excuse add` the new one with the same reason. File deleted: `excuse rm`.                                                                                                     |
| `outside_root`               | The path leaves the directory of the excuse file: `excuse rm` it, and `excuse add` the right path if the code is inside.                                                                                                        |
| `overlap`                    | `excuse rm` both entries, `excuse add` one range with a reason covering both.                                                                                                                                                   |
| `excused_covered`            | Tests now reach these lines. All covered: `excuse rm`. Some: `excuse rm`, then `excuse add` the lines still uncovered with the same reason.                                                                                     |
| `nothing_to_excuse`          | Check that the file is in the coverage report; if it is missing, fix the coverage setup. Otherwise `excuse rm`.                                                                                                                 |

`excuse relocate` lists what it could not move: `no_match` is code that changed (handle
like `stale`), `several_matches` is code present several times in the file (choose the
right one, then `excuse rm` and `excuse add`), and `repeated_match` or `overlap` need the
same manual move.

`excuse add` refuses the whole request when a range is covered, blank, holds no uncovered
line, or overlaps an entry: take the range from the `uncovered` problem of `excuse check`.
An error about the report (`report_not_found`, `report_source_not_found`, ...) usually
means the report is missing or out of date: run `excuse check --run-coverage`. The error
`coverage_command_not_configured` means the frontmatter of the excuse file lacks
`coverage_command`: add `coverage_command = "<command>"`, with the command of the language
from [install.md](install.md).
