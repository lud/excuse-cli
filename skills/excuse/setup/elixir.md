# Elixir

Use [excoveralls](https://hex.pm/packages/excoveralls), which writes LCOV. `mix test --cover`
alone does not.

In `mix.exs`:

```elixir
def project do
  [
    # ...
    test_coverage: [tool: ExCoveralls]
  ]
end

def cli do
  [preferred_envs: ["coveralls.lcov": :test]]
end

defp deps do
  [
    # ...
    {:excoveralls, "~> 0.18", only: :test}
  ]
end
```

Then:

```sh
mix deps.get
excuse init --coverage-format lcov --coverage-report cover/lcov.info \
  --coverage-command "mix coveralls.lcov"
excuse check --run-coverage
```

`mix coveralls.lcov` runs the tests and writes `cover/lcov.info`.

## Notes

- The report lists every compiled module, including the test helpers of `test/support/`
  when `elixirc_paths` compiles them in the test environment. Leave them out of the report
  in `coveralls.json` at the root of the project: `{"skip_files": ["^test/support/"]}`
  (regular expressions on the path).
- Production code stays in the report: excuse it instead of hiding it with the
  `coveralls-ignore-start`, `coveralls-ignore-stop` or `coveralls-ignore-next-line`
  comments.
- Commit `mix.lock`, so every machine and the CI run the same version of excoveralls.

## Erlang/OTP versions

The OTP version changes which lines the report lists, never whether a line is covered: OTP
29 instruments function heads (`def`, `defp`) and `quote` lines that OTP 27 leaves out. An
excuse on such a line is `nothing_to_excuse` on the older version, and without it the line
is `uncovered` on the newer one.

- Run `excuse check` on a single version in CI. With a matrix of versions, run it in one
  entry, preferably the newest: it instruments the most lines.
- Locally, another OTP version can give a different result around function heads and
  `quote` lines. Running the version of the CI avoids it.
