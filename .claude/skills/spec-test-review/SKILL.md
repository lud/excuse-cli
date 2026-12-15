---
name: spec-test-review
description: Drive a plan item of excuse-cli from spec to commit - settle the behavior with the user, write the stubs and tests, review the work of the implementation agent, suggest the commit message once the item is done. Use when starting or continuing a plan item, writing tests, or when the user says the implementation is done.
---

# Spec, tests and review

The work on excuse-cli is split between two agents. This one owns the spec and the tests,
and reviews the code. A separate implementation agent, the `implement-tests` subagent
(`.claude/agents/implement-tests.md`), writes the production code that makes the tests
pass, and only that. The implementation agent never sees this conversation: everything it
needs must be in the repository.

This agent never writes production code, not even the wiring: stubs are types, signatures
and `todo!()` only. Tests come first so the requirements are pinned without regard for
whether the implementation works, and the implementer cannot change them to make its code
pass.

Work one item of `context/pm/005.task.implementation-plan.md` at a time, in plan order
unless the user picks another.

The documents in `context/pm/` are managed with `pm`: load the `pm-guide` skill before
reading or editing them, and follow the guide of each document's type.

## 1. Settle the behavior

- Read what the specs say about the item (`001.feat.project-initialization`,
  `003.spec.cli-commands`, and any other document in `context/pm/`).
- Describe to the user the behavior to build, the edge cases it meets, and the open
  questions. Functional, product and architecture choices are the user's: give a
  recommendation, then let them decide.
- Record every decision in the spec before writing tests. The spec is the implementation
  agent's only source for the why, so it must be up to date and say everything the tests
  rely on.

## 2. Write the stubs and the tests

- Write the stubs the tests call: types, signatures, error variants, module wiring, and
  the dependencies they need in `Cargo.toml` (with their features). Bodies are `todo!()`.
- Give the stubs the visibility their future callers need (`pub(crate)` for what other
  modules call), and call each new stub from `use_unused_functions` in `src/lib.rs`, so the
  build stays free of dead-code warnings.
- Write the tests in a `tests.rs` file next to the module (`src/foo.rs` is tested by
  `src/foo/tests.rs`), following the edge-case lists of `CLAUDE.md`.
- Take expected values from a source independent from the code under test (another
  implementation, a reference tool, a hand computation), never from running the code
  itself.
- Check that the tests compile and fail on the `todo!()`s, and that the other tests still
  pass.

## 3. Write the implementation notes

Some things a test cannot say: assumptions, what can be ignored, sizes to expect. Write
them as a nested list under the item in the plan (`005`), or in the item's own document
when it has one. Cross-cutting ones go in a
`Constraints` section of the plan. For example: "the CLI runs single-threaded, concurrent
access to the excuse file is out of scope".

Notes give context and limits, never the way to implement: no algorithms, data structures
or code. The tests say what to build; the notes say what the implementer does not have to
worry about, or must not break.

Then start the `implement-tests` agent with the Agent tool. The prompt names the item and
the document holding its notes; it does not repeat the spec or the notes, which the agent
reads in the repository. Nothing is committed at this point.

## 4. Review

The implementation agent reports `FINISHED` or `BLOCKED`. A `BLOCKED` report (a doubtful
test, a dependency or a pattern to approve) goes to the user; send their answer, or the
corrected tests, back to the agent with `SendMessage`.

When the agent reports `FINISHED`, or the user says the implementation is done:

- Look at the uncommitted changes: `git status`, `git diff`.
- Check that no test file and no stub signature changed. A change there is a finding,
  whatever the reason.
- Run `cargo fmt --check`, `cargo test`, `cargo build --all-targets` and `just check` (the
  CI runs it too). Any warning is a finding. An uncovered line is a missing test or code
  beyond what the tests ask for, handled as below.
- Check that `use_unused_functions` in `src/lib.rs` only calls items that no production
  code uses yet. A call that no longer hides a warning is a finding.
- Read the code against the spec, the notes and the rules of the `implement-tests` agent:
  scope limited to what the tests require, dependencies and new patterns approved by the
  user, no debug leftovers.
- Look for behavior that no test pins down. When it is a gap in the tests, add the missing
  tests (the tests belong to this agent). When it is code beyond what the tests ask for,
  it is a finding. Never pin a behavior that can never work (accepting a value that fails
  later, writing output that does not parse back): bring it to the user as a spec question.
- Write the review as a message for the implementation agent: numbered findings, each with
  its `file:line`, what is wrong, and the test or spec line it breaks. Say what is wrong,
  not how to fix it. Mention the tests added during the review.
- Send the review to the implementation agent with `SendMessage`; its next report comes
  back the same way.

Repeat until there is nothing left to report.

## 5. Commit

An item is one commit, made when the work is done: the implementation is in, every review
round is closed and nothing is left to report. Only then tick the item in `005` and
suggest the commit message, which covers the spec, the stubs, the tests and the
implementation. Suggesting the message is the signal that the item is finished. Never
commit unless the user asks in the session.

## Commits

Conventional commits: `type(scope): summary`, lowercase, imperative, no final period. The
scope is the module or area (`hasher`, `parser`, `cli`, `pm`).

- `feat`: a plan item, with its spec, tests and implementation.
- `fix`, `refactor`, `test`, `docs`, `chore` as usual.

Add a body only when the summary does not say enough, for example to list spec decisions.
