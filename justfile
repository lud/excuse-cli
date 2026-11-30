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

release bump:
    #!/usr/bin/env bash
    set -euo pipefail
    if [ "$(git branch --show-current)" != main ]; then
      echo "Releases are cut from main." >&2
      exit 1
    fi
    if [ -n "$(git status --porcelain)" ]; then
      echo "The working tree has uncommitted changes." >&2
      exit 1
    fi
    just check
    cargo release version {{ bump }} --execute --no-confirm
    version=$(cargo metadata --no-deps --format-version 1 | jq -r '.packages[0].version')
    tag="v$version"
    notes=tmp/release-notes.md
    if [ -f "$notes" ]; then
      message=$(cat "$notes")
    else
      message="new version $version"
    fi
    git cliff --tag "$tag" --with-tag-message "$message" -o CHANGELOG.md
    git add Cargo.toml Cargo.lock CHANGELOG.md
    git commit -m "chore(release): prepare for $tag"
    git tag -a "$tag" -m "$message"
    if [ -f "$notes" ]; then
      mv "$notes" "tmp/release-notes.$(date +%Y%m%dT%H%M%S).md"
    fi
    echo "Tagged $tag. Publish it with: just push-release"

push-release:
    git push --follow-tags
