coverage_report := "target/coverage/lcov.info"

default:
    @just --list

test:
    cargo test

build:
    cargo build --release

install: build
    ln -sf {{ justfile_directory() }}/target/release/excuse /home/lud/bin/excuse

coverage:
    mkdir -p {{ parent_directory(coverage_report) }}
    cargo llvm-cov --lcov --output-path {{ coverage_report }} --ignore-filename-regex '/(tests|test_support)\.rs$'

check: coverage
    cargo run --quiet -- check

release bump: check
    release-this {{ bump }}

push-release:
    release-this --push
