# Installing excuse

Ask the user before installing anything on their machine.

## Get the binary

Each release on <https://github.com/lud/excuse-cli/releases/latest> holds one binary per
platform, named after its target:

| Platform                        | Asset                               |
| ------------------------------- | ----------------------------------- |
| Linux x86_64 (any distribution) | `excuse-x86_64-unknown-linux-musl`  |
| Linux arm64 (any distribution)  | `excuse-aarch64-unknown-linux-musl` |
| macOS Apple Silicon             | `excuse-aarch64-apple-darwin`       |
| macOS Intel                     | `excuse-x86_64-apple-darwin`        |

Download it into a directory of the `PATH` and make it executable:

```sh
curl -fL -o ~/.local/bin/excuse \
  https://github.com/lud/excuse-cli/releases/latest/download/excuse-x86_64-unknown-linux-musl
chmod +x ~/.local/bin/excuse
excuse --version
```

`releases/latest/download/<asset>` always serves the latest release;
`releases/download/vX.Y.Z/<asset>` serves a given one. Each binary has a `<asset>.sha256`
checksum next to it.

On other platforms, build it with Rust: `cargo install --git https://github.com/lud/excuse-cli`.

## Set up a project

1. Configure the coverage tool to write an LCOV report listing every source file,
   including the files no test loads. See the setup of the language below.
2. In the directory holding the code to check, usually the root of the project:
   `excuse init --coverage-format lcov --coverage-report <path of the report>
   --coverage-command "<command that writes the report>"`.
3. Run `excuse check --run-coverage`. In an existing project the first run lists every
   uncovered block: handle them as [SKILL.md](SKILL.md) says.
4. Commit `test-excuses.txt`, and run `excuse check --run-coverage` in CI.

## Languages

- [Elixir](setup/elixir.md)
- [Rust](setup/rust.md)

Any other language works with a coverage tool that writes LCOV. Make sure the report lists
the files no test loads: some tools only list the files the tests used, and a file missing
from the report needs neither a test nor an excuse.
