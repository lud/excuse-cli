use std::cell::RefCell;
use std::ffi::OsString;
use std::io::{Read, Write};

use clap::error::ErrorKind;
use clap::{ArgGroup, Parser, Subcommand, ValueEnum};

use crate::add::{AddOptions, add};
use crate::add_text::render_add;
use crate::check::{CheckOptions, check};
use crate::check_text::render_check;
use crate::claude_code_hook::{
    MAX_BLOCKS, StopOptions, StopOutcome, StopResponse, UserPromptSubmitOptions,
    UserPromptSubmitResponse, stop, user_prompt_submit,
};
use crate::coverage_format::CoverageFormat;
use crate::error::Error;
use crate::error_text::render_error;
use crate::exit_codes::{CANNOT_RUN, OK};
use crate::init::{InitOptions, init};
use crate::init_text::render_init;
use crate::rehash::{RehashOptions, RehashTarget, rehash};
use crate::rehash_text::render_rehash;
use crate::relocate::{RelocateOptions, relocate};
use crate::relocate_text::render_relocate;
use crate::rm::{RmOptions, rm};
use crate::rm_text::render_rm;

const PROBLEMS_LEFT_MESSAGE: &str = "excuse: coverage problems remain after sending the agent back 5 times in this turn; run excuse check to see them";
const PROBLEMS_INTRO: &str = "excuse check found problems in the coverage of the code. Test or remove the uncovered code and fix the entries; excuse only what no test can reach.";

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
    Relocate,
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
        #[arg(
            value_enum,
            value_name = "EVENT",
            help = "Event the hook is configured on"
        )]
        event: ClaudeCodeEvent,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum ClaudeCodeEvent {
    Stop,
    UserPromptSubmit,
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

    let Some(cwd) = cwd else {
        let error = Error::CurrentDirUnavailable;
        return match cli.command {
            Command::Hook { .. } => answer_hook(Err(error), "", stdout),
            _ => report_error(&error, "", json, stderr),
        };
    };

    // Warnings and the output of the coverage command both go to stderr during a check.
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
            let mut output = CommandOutput {
                stderr: &shared_stderr,
                mid_line: false,
            };
            let result = check(&options, &mut warn, &mut output);
            // An error starts on its own line, whatever the command wrote last.
            if result.is_err() && output.mid_line {
                let _ = writeln!(output);
            }
            result.map(|response| {
                (
                    response.status.exit_code(),
                    encode(&response, json, render_check),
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
        Command::Relocate => {
            let options = RelocateOptions {
                cwd: cwd.clone(),
                exfile: cli.exfile,
            };
            relocate(&options, &mut warn).map(|response| {
                (
                    response.status.exit_code(),
                    encode(&response, json, render_relocate),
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
        Command::Hook {
            agent: HookAgent::ClaudeCode { event },
        } => {
            // SAFETY: getuid has no precondition and cannot fail.
            let uid = unsafe { libc::getuid() };
            let answer = match event {
                ClaudeCodeEvent::Stop => {
                    let options = StopOptions {
                        cwd: cwd.clone(),
                        exfile: cli.exfile,
                        temp_dir: temp_dir.to_string(),
                        uid,
                        git: "git".to_string(),
                    };
                    // `--format` is ignored by hooks, so the warnings are always written.
                    let mut warn = |warning| {
                        let _ = writeln!(shared_stderr.borrow_mut(), "warning: {warning}");
                    };
                    stop(&options, stdin, &mut warn).map(|response| stop_answer(response, &cwd))
                }
                ClaudeCodeEvent::UserPromptSubmit => {
                    let options = UserPromptSubmitOptions {
                        temp_dir: temp_dir.to_string(),
                        uid,
                    };
                    user_prompt_submit(&options, stdin).map(user_prompt_submit_answer)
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

fn user_prompt_submit_answer(response: UserPromptSubmitResponse) -> Option<serde_json::Value> {
    response.additional_context.map(|context| {
        serde_json::json!({
            "hookSpecificOutput": {
                "hookEventName": "UserPromptSubmit",
                "additionalContext": context,
            }
        })
    })
}

fn stop_answer(response: StopResponse, cwd: &str) -> Option<serde_json::Value> {
    let mut answer = serde_json::Map::new();
    let mut messages = Vec::new();
    match response.outcome {
        StopOutcome::Skipped | StopOutcome::Ok => {}
        StopOutcome::ProblemsFound {
            response,
            sent_back,
        } => {
            let reason = format!(
                "{PROBLEMS_INTRO}\n{}\n\n{}",
                sent_back_line(sent_back),
                render_check(&response).trim_end()
            );
            answer.insert("decision".to_string(), "block".into());
            answer.insert("reason".to_string(), reason.into());
        }
        StopOutcome::ProblemsLeft(_) => messages.push(PROBLEMS_LEFT_MESSAGE.to_string()),
        StopOutcome::CannotRun(error) => messages.push(system_message(&error, cwd)),
    }
    messages.extend(
        response
            .failures
            .iter()
            .map(|failure| system_message(failure, cwd)),
    );
    if !messages.is_empty() {
        answer.insert("systemMessage".to_string(), messages.join("\n\n").into());
    }
    (!answer.is_empty()).then(|| answer.into())
}

fn sent_back_line(sent_back: u32) -> String {
    let left = MAX_BLOCKS.saturating_sub(sent_back);
    let times_left = match left {
        0 => "this is the last time".to_string(),
        1 => "at most 1 more time".to_string(),
        _ => format!("at most {left} more times"),
    };
    format!(
        "You were sent back {sent_back} of {MAX_BLOCKS} times in this turn, {times_left}. If you cannot fix the problems, explain why and end your turn without changing files."
    )
}

fn system_message(error: &Error, cwd: &str) -> String {
    let text = render_error(error, cwd);
    let text = text.strip_prefix("error: ").unwrap_or(&text).trim_end();
    format!("excuse: {text}")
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

struct CommandOutput<'a, 'w> {
    stderr: &'a RefCell<&'w mut dyn Write>,
    mid_line: bool,
}

impl Write for CommandOutput<'_, '_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let written = self.stderr.borrow_mut().write(buf)?;
        self.mid_line = buf[..written]
            .last()
            .map_or(self.mid_line, |&last| last != b'\n');
        Ok(written)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.stderr.borrow_mut().flush()
    }
}

fn encode<T: serde::Serialize>(response: &T, json: bool, render: fn(&T) -> String) -> String {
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
