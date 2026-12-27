use std::cell::RefCell;
use std::ffi::OsString;
use std::io::{Read, Write};
use std::num::NonZeroU32;

use clap::error::ErrorKind;
use clap::{ArgGroup, Parser, Subcommand, ValueEnum};

use crate::add::{AddOptions, add};
use crate::add_text::render_add;
use crate::check::{CheckOptions, Notice, check};
use crate::check_text::render_check;
use crate::claude_code_hook::{
    CheckHookAnswer, CheckHookOptions, HookEvent, MaxBlocks, OnError, OnUnchanged, ReceiveOptions,
    ReceiveResponse, VerifyAnswer, VerifyOptions, check_hook, receive, system_message, verify,
};
use crate::coverage_format::CoverageFormat;
use crate::error::Error;
use crate::error_text::render_error;
use crate::exit_codes::{CANNOT_RUN, OK};
use crate::explain::{ExplainRequest, explain};
use crate::explain_text::render_explain;
use crate::init::{InitOptions, init};
use crate::init_text::render_init;
use crate::move_entry::{MoveOptions, move_entry};
use crate::move_text::render_move;
use crate::rehash::{RehashOptions, RehashTarget, rehash};
use crate::rehash_text::render_rehash;
use crate::relocate::{RelocateOptions, relocate};
use crate::relocate_text::render_relocate;
use crate::rm::{RmOptions, rm};
use crate::rm_text::render_rm;
use crate::show::{Pages, ShowOptions, Snippets, show};
use crate::show_text::render_show;

#[derive(Parser)]
#[command(
    name = "excuse",
    version,
    about = "Check a coverage report against the lines excused from testing, each with a reason"
)]
struct Cli {
    #[arg(
        long,
        global = true,
        value_enum,
        help_heading = "Global options",
        help = "Output format, text by default"
    )]
    format: Option<Format>,
    #[arg(
        short = 'f',
        long,
        global = true,
        value_name = "PATH",
        help_heading = "Global options",
        help = "Excuse file to use instead of the nearest test-excuses.txt; with init, the file to create"
    )]
    exfile: Option<String>,
    #[command(subcommand)]
    command: Command,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    Text,
    Json,
}

#[derive(Subcommand)]
enum Command {
    #[command(about = "Create an excuse file pointing to the coverage report")]
    Init {
        #[arg(long, value_name = "NAME", help = coverage_format_help())]
        coverage_format: Option<String>,
        #[arg(
            long,
            value_name = "PATH",
            help = "Path of the coverage report, which may not exist yet"
        )]
        coverage_report: Option<String>,
        #[arg(
            long,
            value_name = "COMMAND",
            help = "Shell command that writes the coverage report, run by check --run-coverage"
        )]
        coverage_command: Option<String>,
        #[arg(long, help = "Also write the display limits with their default values")]
        all_defaults: bool,
    },
    #[command(about = "Check the coverage report against the excuse file and list every problem")]
    Check {
        #[arg(
            long,
            help = "Run the coverage command of the excuse file before checking"
        )]
        run_coverage: bool,
    },
    #[command(about = "Show the entries of the excuse file with their code")]
    Show {
        #[arg(
            value_name = "PATH",
            help = "Show only the entries of these files or directories"
        )]
        paths: Vec<String>,
        #[arg(
            short = 'C',
            long,
            value_name = "N",
            default_value = "3",
            allow_hyphen_values = true,
            help = "Lines of code to show before and after each entry"
        )]
        context: u32,
        #[arg(long, help = "Show the code without line numbers")]
        no_line_numbers: bool,
        #[arg(long, help = "Show the entries without their code")]
        no_snippets: bool,
        #[arg(
            long,
            value_name = "N",
            default_value = "1",
            allow_hyphen_values = true,
            value_parser = clap::value_parser!(u32).range(1..),
            conflicts_with = "all",
            help = "Page of entries to show"
        )]
        page: u32,
        #[arg(
            long,
            value_name = "N",
            default_value = "5",
            allow_hyphen_values = true,
            value_parser = clap::value_parser!(u32).range(1..),
            conflicts_with = "all",
            help = "Number of entries per page"
        )]
        per_page: u32,
        #[arg(long, help = "Show every entry, without pages")]
        all: bool,
    },
    #[command(about = "Excuse ranges of uncovered code, with one reason for all")]
    Add {
        #[arg(
            required = true,
            value_name = "RANGE... REASON",
            help = "Ranges to excuse (path:line or path:start-end), then the reason"
        )]
        arguments: Vec<String>,
        #[arg(long, help = "Accept the ranges without reading the coverage report")]
        force: bool,
    },
    #[command(about = "Remove the entries at exactly these ranges")]
    Rm {
        #[arg(
            required = true,
            value_name = "RANGE",
            help = "Ranges of the entries to remove"
        )]
        ranges: Vec<String>,
        #[arg(
            long,
            help = "Skip the ranges that match no entry instead of refusing the request"
        )]
        if_exists: bool,
    },
    #[command(about = "Move stale entries to where their exact code now is in the same file")]
    Relocate {
        #[arg(
            long,
            value_name = "COMMIT",
            help = "Commit to compare with when the code of an entry is found at several places, the latest one by default"
        )]
        git_baseline: Option<String>,
    },
    #[command(about = "Move an entry to the range where its code now is, keeping its reason")]
    Move {
        #[arg(value_name = "FROM", help = "Range of the entry to move")]
        from: String,
        #[arg(value_name = "TO", help = "Range where its code now is")]
        to: String,
    },
    #[command(
        about = "Record the hash of the current code of entries whose code changed",
        group(ArgGroup::new("target").required(true).multiple(false))
    )]
    Rehash {
        #[arg(
            group = "target",
            value_name = "RANGE",
            help = "Ranges of the entries to rehash"
        )]
        ranges: Vec<String>,
        #[arg(
            long = "in",
            group = "target",
            value_name = "PATH",
            help = "Rehash every entry of this source file"
        )]
        in_path: Option<String>,
        #[arg(long, group = "target", help = "Rehash every entry of the excuse file")]
        all: bool,
    },
    #[command(about = "Explain an error or a problem, and how to fix it")]
    Explain {
        #[arg(
            value_name = "NAME",
            help = "Error code, or command whose kinds of problems to list"
        )]
        name: Option<String>,
        #[arg(value_name = "KIND", help = "Kind of problem of that command")]
        kind: Option<String>,
    },
    #[command(about = "Run as the hook of a coding agent")]
    Hook {
        #[command(subcommand)]
        agent: HookAgent,
    },
}

#[derive(Subcommand)]
enum HookAgent {
    #[command(about = "Answer a hook of Claude Code, reading its input on stdin")]
    ClaudeCode {
        #[command(subcommand)]
        command: ClaudeCodeCommand,
    },
}

#[derive(Subcommand)]
enum ClaudeCodeCommand {
    #[command(
        about = "Run the check when the agent hands over its work, and send it back with what it finds"
    )]
    Check {
        #[arg(
            long,
            value_name = "N",
            default_value = "20",
            value_parser = parse_max_blocks,
            allow_hyphen_values = true,
            help = "Times the agent can be sent back before it is let go: a number, or infinity"
        )]
        max_blocks: MaxBlocks,
        #[arg(
            long,
            value_enum,
            default_value = "repeat",
            help = "What a working tree unchanged since the last check gets"
        )]
        on_unchanged: OnUnchangedArg,
        #[arg(
            long,
            value_enum,
            default_value = "block",
            help = "What an error that keeps the check from running gets"
        )]
        on_error: OnErrorArg,
        #[arg(
            long,
            value_name = "NAME",
            help = "Only check before a call of this tool, for a PreToolUse hook"
        )]
        tool: Option<String>,
    },
    #[command(about = "Give the agent the messages left for it")]
    Receive,
    #[command(about = "Check that the hook can work in this project, without running the check")]
    Verify,
}

#[derive(Clone, Copy, ValueEnum)]
enum OnUnchangedArg {
    Repeat,
    Release,
}

#[derive(Clone, Copy, ValueEnum)]
enum OnErrorArg {
    Block,
    Release,
}

fn parse_max_blocks(value: &str) -> Result<MaxBlocks, String> {
    if value == "infinity" {
        return Ok(MaxBlocks::Infinity);
    }
    value
        .parse()
        .map(MaxBlocks::Limit)
        .map_err(|_| "expected a number or infinity".to_string())
}

fn coverage_format_help() -> String {
    format!(
        "Format of the coverage report (supported formats: {})",
        CoverageFormat::names().join(", ")
    )
}

#[derive(serde::Serialize)]
struct ErrorDocument<'a> {
    error: &'a Error,
}

pub fn main() -> i32 {
    let cwd = std::env::current_dir()
        .ok()
        .and_then(|path| path.into_os_string().into_string().ok());
    run_in(
        std::env::args_os(),
        cwd,
        &system_temp_dir(),
        &mut std::io::stdin(),
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

pub fn run<I, T>(args: I, cwd: &str, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    run_with(
        args,
        cwd,
        &system_temp_dir(),
        &mut std::io::stdin(),
        stdout,
        stderr,
    )
}

pub fn run_with<I, T>(
    args: I,
    cwd: &str,
    temp_dir: &str,
    stdin: &mut dyn Read,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    run_in(args, Some(cwd.to_string()), temp_dir, stdin, stdout, stderr)
}

fn system_temp_dir() -> String {
    std::env::temp_dir().to_string_lossy().into_owned()
}

fn run_in<I, T>(
    args: I,
    cwd: Option<String>,
    temp_dir: &str,
    stdin: &mut dyn Read,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    let cli = match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        Err(error) => return report_argument_error(&args, &error, stdout, stderr),
    };
    let json = cli.format == Some(Format::Json);

    let cwd = match cwd {
        Some(cwd) => cwd,
        None if matches!(cli.command, Command::Explain { .. }) => String::new(),
        None => {
            let error = Error::CurrentDirUnavailable;
            return match cli.command {
                Command::Hook { .. } => answer_hook(Err(error), "", stdout),
                _ => report_error(&error, "", json, stderr),
            };
        }
    };

    // Warnings and the start line of the coverage command go to stderr during a check.
    let shared_stderr: RefCell<&mut dyn Write> = RefCell::new(&mut *stderr);
    let mut warn = |warning| {
        if !json {
            let _ = writeln!(shared_stderr.borrow_mut(), "warning: {warning}");
        }
    };
    let result = match cli.command {
        Command::Check { run_coverage } => {
            let options = CheckOptions {
                cwd: cwd.clone(),
                exfile: cli.exfile,
                run_coverage,
            };
            check(&options, &mut |notice| match notice {
                Notice::Warning(warning) => warn(warning),
                Notice::CoverageCommandStarted { command } => {
                    if !json {
                        let _ = writeln!(
                            shared_stderr.borrow_mut(),
                            "running the coverage command: {command}"
                        );
                    }
                }
            })
            .map(|response| {
                (
                    response.status.exit_code(),
                    encode(&response, json, render_check),
                )
            })
        }
        Command::Show {
            paths,
            context,
            no_line_numbers,
            no_snippets,
            page,
            per_page,
            all,
        } => {
            let pages = if all {
                Pages::All
            } else {
                Pages::Page {
                    page: NonZeroU32::new(page).expect("clap refuses a page of 0"),
                    per_page: NonZeroU32::new(per_page).expect("clap refuses a page size of 0"),
                }
            };
            let options = ShowOptions {
                cwd: cwd.clone(),
                exfile: cli.exfile,
                paths,
                snippets: (!no_snippets && !json).then_some(Snippets { context }),
                pages: if json { Pages::All } else { pages },
            };
            show(&options, &mut warn).map(|response| {
                (
                    response.status.exit_code(),
                    encode(&response, json, |response| {
                        render_show(response, !no_line_numbers)
                    }),
                )
            })
        }
        Command::Add {
            mut arguments,
            force,
        } => {
            let reason = arguments.pop().unwrap_or_default();
            let options = AddOptions {
                cwd: cwd.clone(),
                exfile: cli.exfile,
                ranges: arguments,
                reason,
                force,
            };
            add(&options, &mut warn).map(|response| {
                (
                    response.status.exit_code(),
                    encode(&response, json, render_add),
                )
            })
        }
        Command::Relocate { git_baseline } => {
            let options = RelocateOptions {
                cwd: cwd.clone(),
                exfile: cli.exfile,
                git_baseline,
            };
            relocate(&options, &mut warn).map(|response| {
                (
                    response.status.exit_code(),
                    encode(&response, json, render_relocate),
                )
            })
        }
        Command::Move { from, to } => {
            let options = MoveOptions {
                cwd: cwd.clone(),
                exfile: cli.exfile,
                from,
                to,
            };
            move_entry(&options, &mut warn).map(|response| {
                (
                    response.status.exit_code(),
                    encode(&response, json, render_move),
                )
            })
        }
        Command::Init {
            coverage_format,
            coverage_report,
            coverage_command,
            all_defaults,
        } => {
            let options = InitOptions {
                cwd: cwd.clone(),
                exfile: cli.exfile,
                format: coverage_format,
                report: coverage_report,
                coverage_command,
                all_defaults,
            };
            init(&options).map(|response| {
                (
                    response.status.exit_code(),
                    encode(&response, json, render_init),
                )
            })
        }
        Command::Rm { ranges, if_exists } => {
            let options = RmOptions {
                cwd: cwd.clone(),
                exfile: cli.exfile,
                ranges,
                if_exists,
            };
            rm(&options, &mut warn).map(|response| {
                (
                    response.status.exit_code(),
                    encode(&response, json, render_rm),
                )
            })
        }
        Command::Rehash {
            ranges,
            in_path,
            all,
        } => {
            let target = match in_path {
                Some(path) => RehashTarget::In(path),
                None if all => RehashTarget::All,
                None => RehashTarget::Ranges(ranges),
            };
            let options = RehashOptions {
                cwd: cwd.clone(),
                exfile: cli.exfile,
                target,
            };
            rehash(&options, &mut warn).map(|response| {
                (
                    response.status.exit_code(),
                    encode(&response, json, render_rehash),
                )
            })
        }
        Command::Explain { name, kind } => {
            let request = match (name, kind) {
                (None, _) => ExplainRequest::All,
                (Some(name), None) => ExplainRequest::Name(name),
                (Some(command), Some(kind)) => ExplainRequest::Problem { command, kind },
            };
            explain(&request).map(|response| (OK, encode(&response, json, render_explain)))
        }
        Command::Hook {
            agent: HookAgent::ClaudeCode { command },
        } => {
            // SAFETY: getuid has no precondition and cannot fail.
            let uid = unsafe { libc::getuid() };
            // `--format` is ignored by hooks, so the warnings are always written.
            let mut warn = |warning| {
                let _ = writeln!(shared_stderr.borrow_mut(), "warning: {warning}");
            };
            let answer = match command {
                ClaudeCodeCommand::Check {
                    max_blocks,
                    on_unchanged,
                    on_error,
                    tool,
                } => {
                    let options = CheckHookOptions {
                        cwd: cwd.clone(),
                        exfile: cli.exfile,
                        temp_dir: temp_dir.to_string(),
                        uid,
                        git: "git".to_string(),
                        max_blocks,
                        on_unchanged: match on_unchanged {
                            OnUnchangedArg::Repeat => OnUnchanged::Repeat,
                            OnUnchangedArg::Release => OnUnchanged::Release,
                        },
                        on_error: match on_error {
                            OnErrorArg::Block => OnError::Block,
                            OnErrorArg::Release => OnError::Release,
                        },
                        tool,
                    };
                    Ok(check_hook_answer(check_hook(&options, stdin, &mut warn)))
                }
                ClaudeCodeCommand::Receive => {
                    let options = ReceiveOptions {
                        temp_dir: temp_dir.to_string(),
                        uid,
                    };
                    receive(&options, stdin).map(receive_answer)
                }
                ClaudeCodeCommand::Verify => {
                    let options = VerifyOptions {
                        cwd: cwd.clone(),
                        exfile: cli.exfile,
                        temp_dir: temp_dir.to_string(),
                        uid,
                        git: "git".to_string(),
                    };
                    Ok(verify_answer(verify(&options, stdin, &mut warn)))
                }
            };
            return answer_hook(answer, &cwd, stdout);
        }
    };
    match result {
        Ok((code, output)) => {
            let _ = write!(stdout, "{output}");
            code
        }
        Err(error) => report_error(&error, &cwd, json, stderr),
    }
}

fn receive_answer(response: ReceiveResponse) -> Option<serde_json::Value> {
    response.additional_context.map(|context| {
        serde_json::json!({
            "hookSpecificOutput": {
                "hookEventName": "UserPromptSubmit",
                "additionalContext": context,
            }
        })
    })
}

fn check_hook_answer(answer: CheckHookAnswer) -> Option<serde_json::Value> {
    let mut document = serde_json::Map::new();
    if let Some(send_back) = answer.send_back {
        match send_back.event {
            HookEvent::Stop | HookEvent::Other => {
                document.insert("decision".to_string(), "block".into());
                document.insert("reason".to_string(), send_back.reason.into());
            }
            HookEvent::PreToolUse => {
                document.insert(
                    "hookSpecificOutput".to_string(),
                    serde_json::json!({
                        "hookEventName": "PreToolUse",
                        "permissionDecision": "deny",
                        "permissionDecisionReason": send_back.reason,
                    }),
                );
            }
        }
    }
    if let Some(message) = answer.system_message {
        document.insert("systemMessage".to_string(), message.into());
    }
    (!document.is_empty()).then(|| document.into())
}

fn verify_answer(answer: VerifyAnswer) -> Option<serde_json::Value> {
    let mut document = serde_json::Map::new();
    if let Some(context) = answer.context {
        document.insert(
            "hookSpecificOutput".to_string(),
            serde_json::json!({
                "hookEventName": context.event,
                "additionalContext": context.text,
            }),
        );
    }
    if let Some(message) = answer.system_message {
        document.insert("systemMessage".to_string(), message.into());
    }
    (!document.is_empty()).then(|| document.into())
}

// Claude Code gives the meaning of its own to the other exit codes: a failure of
// the hook is a message to the user.
fn answer_hook(
    answer: Result<Option<serde_json::Value>, Error>,
    cwd: &str,
    stdout: &mut dyn Write,
) -> i32 {
    let answer = answer.unwrap_or_else(|error| {
        Some(serde_json::json!({ "systemMessage": system_message(&error, cwd) }))
    });
    if let Some(answer) = answer {
        let _ = writeln!(stdout, "{answer}");
    }
    OK
}

fn encode<T: serde::Serialize>(response: &T, json: bool, render: impl Fn(&T) -> String) -> String {
    if json {
        serde_json::to_string(response)
            .map(|text| format!("{text}\n"))
            .unwrap_or_default()
    } else {
        render(response)
    }
}

fn report_error(error: &Error, cwd: &str, json: bool, stderr: &mut dyn Write) -> i32 {
    if json {
        let text = serde_json::to_string(&ErrorDocument { error })
            .expect("errors serialize to JSON without failing");
        let _ = writeln!(stderr, "{text}");
    } else {
        let _ = write!(stderr, "{}", render_error(error, cwd));
    }
    CANNOT_RUN
}

fn report_argument_error(
    args: &[OsString],
    error: &clap::Error,
    stdout: &mut dyn Write,
    stderr: &mut dyn Write,
) -> i32 {
    let text = error.to_string();
    match error.kind() {
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => {
            let _ = writeln!(stdout, "{}", text.trim_end());
            OK
        }
        _ if asks_for_json(args) => {
            let message = text.trim();
            let message = message.strip_prefix("error: ").unwrap_or(message);
            let error = Error::InvalidArguments {
                message: message.to_string(),
            };
            report_error(&error, "", true, stderr)
        }
        _ => {
            let _ = writeln!(stderr, "{}", text.trim_end());
            CANNOT_RUN
        }
    }
}

fn asks_for_json(args: &[OsString]) -> bool {
    args.windows(2)
        .any(|pair| pair[0] == "--format" && pair[1] == "json")
        || args.iter().any(|arg| arg == "--format=json")
}

#[cfg(test)]
mod tests;
