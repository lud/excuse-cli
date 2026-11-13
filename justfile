coverage_report := "target/coverage/lcov.info"

default:
    @just --list

test:
    cargo test

coverage:
    cargo llvm-cov --lcov --output-path {{ coverage_report }} --ignore-filename-regex '/(tests|test_support)\.rs$'

check: coverage
    cargo run --quiet -- check
