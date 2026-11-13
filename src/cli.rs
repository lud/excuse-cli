use std::ffi::OsString;
use std::io::Write;

use clap::error::ErrorKind;
use clap::{Parser, Subcommand, ValueEnum};

use crate::check::{CheckOptions, check};
use crate::check_text::render_check;
use crate::error::Error;
use crate::error_text::render_error;
use crate::exit_codes::{CANNOT_RUN, OK};

#[derive(Parser)]
#[command(name = "excuse", version)]
struct Cli {
    #[arg(long, global = true, value_enum)]
    format: Option<Format>,
    #[arg(short, long, global = true)]
    file: Option<String>,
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
    Check,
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
        &mut std::io::stdout().lock(),
        &mut std::io::stderr().lock(),
    )
}

pub fn run<I, T>(args: I, cwd: &str, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    run_in(args, Some(cwd.to_string()), stdout, stderr)
}

fn run_in<I, T>(args: I, cwd: Option<String>, stdout: &mut dyn Write, stderr: &mut dyn Write) -> i32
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
        return report_error(&Error::CurrentDirUnavailable, "", json, stderr);
    };

    let Command::Check = cli.command;
    let options = CheckOptions {
        cwd: cwd.clone(),
        file: cli.file,
    };
    let mut warn = |warning| {
        if !json {
            let _ = writeln!(stderr, "warning: {warning}");
        }
    };
    match check(&options, &mut warn) {
        Ok(response) => {
            if json {
                if let Ok(text) = serde_json::to_string(&response) {
                    let _ = writeln!(stdout, "{text}");
                }
            } else {
                let _ = write!(stdout, "{}", render_check(&response));
            }
            response.status.exit_code()
        }
        Err(error) => report_error(&error, &cwd, json, stderr),
    }
}

fn report_error(error: &Error, cwd: &str, json: bool, stderr: &mut dyn Write) -> i32 {
    if json {
        if let Ok(text) = serde_json::to_string(&ErrorDocument { error }) {
            let _ = writeln!(stderr, "{text}");
        }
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
            let _ = write!(stdout, "{}", with_newline(text));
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
            let _ = write!(stderr, "{}", with_newline(text));
            CANNOT_RUN
        }
    }
}

fn with_newline(mut text: String) -> String {
    if !text.ends_with('\n') {
        text.push('\n');
    }
    text
}

fn asks_for_json(args: &[OsString]) -> bool {
    args.windows(2)
        .any(|pair| pair[0] == "--format" && pair[1] == "json")
        || args.iter().any(|arg| arg == "--format=json")
}

#[cfg(test)]
mod tests;
