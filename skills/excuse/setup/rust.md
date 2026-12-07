# Rust

Use [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov), which writes LCOV. It
needs the `llvm-tools` component of rustup: the `llvm-cov` of the system usually cannot
read the profiles of rustc.

```sh
rustup component add llvm-tools
cargo install cargo-llvm-cov
excuse init --coverage-format lcov --coverage-report target/coverage/lcov.info \
  --coverage-command "mkdir -p target/coverage && cargo llvm-cov --lcov --output-path target/coverage/lcov.info"
excuse check --run-coverage
```

## Test code

The compiler counts test functions as code, so they must stay out of the report.
`cargo-llvm-cov` leaves out `tests/`, `examples/`, `benches/` and the dependencies. Unit
tests inside `src/` are left out by putting them in files of their own and ignoring those
files:

```rust
// src/parser.rs
#[cfg(test)]
mod tests; // src/parser/tests.rs
```

and in the frontmatter of the excuse file:

```toml
coverage_command = "mkdir -p target/coverage && cargo llvm-cov --lcov --output-path target/coverage/lcov.info --ignore-filename-regex '/tests\\.rs$'"
```

## Compiler versions

Which lines the report lists depends on the version of rustc: rustc 1.100 counts the
closing brace of an `if let` without `else` as a line, uncovered when the implicit `else`
never runs, and rustc 1.95 does not. A check can then pass locally and fail in CI, and an
excuse written under one version can excuse nothing under another.

Running the same version locally and in CI avoids this. A `rust-toolchain.toml` does it,
and Dependabot (`package-ecosystem: rust-toolchain`) or Renovate can propose each update
as one pull request where the coverage changes show up together:

```toml
[toolchain]
channel = "1.100.1"
components = ["llvm-tools"]
```

After changing the version of rustc, run `cargo llvm-cov clean --workspace` if the report
suddenly lists many uncovered lines: profiles of the previous build can remain in the
target directory.
