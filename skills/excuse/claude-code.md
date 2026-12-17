# excuse in Claude Code

## Agents sharing a directory

Agents working in the same directory each run the coverage command, themselves or through
hooks. Many coverage tools delete or rewrite the report as they run, so one agent's run can
leave another agent's check without a report (`report_not_found`, `coverage_report_not_updated`)
or with a partial one. `flock` runs the coverage commands one at a time; in the frontmatter of
the excuse file, prefix the command that writes the report:

```toml
coverage_command = "mkdir -p target/coverage && flock . cargo llvm-cov --lcov --output-path target/coverage/lcov.info"
```

`flock .` waits for the lock of the directory of the excuse file, where the command runs. A
command made of several steps that all touch the report goes whole under the lock:
`flock . sh -c '<command>'`. `flock` comes with util-linux on Linux; on macOS, install it
with `brew install flock`. Each git worktree has its own directory, so its agents only wait
for each other.

## Hooks

`excuse hook claude-code` runs `excuse check --run-coverage` when a Claude Code agent hands
over its work, and sends the agent back with the problems it finds. The project needs a git
repository and a `coverage_command` in its excuse file (see [install.md](install.md)).

The commands read the input Claude Code gives on stdin and answer in its format:

- `check`: runs the check and sends the agent back with the problems. It runs only when the
  working tree changed since the last check of the agent, as git sees it.
- `receive`: gives the main agent the messages left for it in the mailbox of the session:
  problems a subagent left, errors the user was told about.
- `verify`: checks that `check` can work (git, the excuse file, its `coverage_command`, the
  state of the hook) without running it, and tells the agent and the user what to fix.

### End of each turn

In `.claude/settings.json` of the project:

```json
{
  "hooks": {
    "SessionStart": [
      {"hooks": [{"type": "command", "command": "excuse hook claude-code verify"}]}
    ],
    "Stop": [
      {"hooks": [{"type": "command", "command": "excuse hook claude-code check --max-blocks 5 --on-unchanged release --on-error release", "timeout": 900}]}
    ],
    "UserPromptSubmit": [
      {"hooks": [{"type": "command", "command": "excuse hook claude-code receive"}]}
    ]
  }
}
```

When the agent ends its turn with problems left, it is sent back to test, remove or excuse
code, 5 times at most. An agent that stops again without changing anything is let go, and so
is an agent facing an error it may not be meant to fix (a coverage setup that belongs on
another branch): the user is told at once, the agent at its next turn.

Set `timeout` (seconds) above the time the coverage command takes.

### Gate for a subagent

The check runs before a subagent hands back its report, and refuses the report until the check
passes, 20 times at most by default. In the definition of the subagent (`.claude/agents/implementer.md`):

```yaml
hooks:
  PreToolUse:
    - matcher: SubagentHandback
      hooks:
        - type: command
          command: excuse hook claude-code check --tool SubagentHandback
          timeout: 900
```

In `.claude/settings.json`, `verify` when the subagent starts (its matcher is the agent type),
and `receive` for the main agent:

```json
{
  "hooks": {
    "SubagentStart": [
      {"matcher": "implementer", "hooks": [{"type": "command", "command": "excuse hook claude-code verify"}]}
    ],
    "UserPromptSubmit": [
      {"hooks": [{"type": "command", "command": "excuse hook claude-code receive"}]}
    ]
  }
}
```

Claude Code runs the hooks of an agent definition in a trusted folder only. `verify` and
`receive` stay in the settings: Claude Code fires `SubagentStart` before it reads the hooks of
the subagent, and the messages a subagent leaves are for the main agent.

What a subagent's hook tells the user also goes to the mailbox, and reaches the main agent with
the report. A workflow where the subagent can report a blocker wraps the hook: it calls
`excuse hook claude-code check --tool SubagentHandback` with the same input for the reports
that need the check, and passes its answer on.

### Options of `check`

| Option                          | Effect                                                                                                                                                 |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `--max-blocks <n>\|infinity`    | Times the agent is sent back before it is let go, 20 by default. `0` never sends it back, for events where Claude Code does not act on a block.       |
| `--on-unchanged repeat\|release` | A working tree unchanged since the last check: `repeat` (default) gives the last result again, `release` lets the agent go.                           |
| `--on-error block\|release`     | The check cannot run (failing tests, no excuse file, git failing): `block` (default) sends the agent back with the error, `release` lets it go.      |
| `--tool <name>`                 | Checks only before a call of this tool; set the same `matcher` on the hook.                                                                            |

`check` answers any event: `PreToolUse` with a refusal of the call, the others with a block.
`--exfile <path>` names the excuse file for `check` and `verify`.
