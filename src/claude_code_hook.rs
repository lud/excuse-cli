use std::fs;
use std::io::{self, Read};

use thiserror::Error;

use crate::atomic_write::write_if_changed;
use crate::check::{CheckOptions, CheckResponse, check};
use crate::check_text::render_check;
use crate::error::Error;
use crate::error_text::render_error;
use crate::exit_codes::Status;
use crate::mailbox;
use crate::session_dir::session_dir;
use crate::tree_state::read_tree_state;
use crate::warning::Warning;

const CANNOT_RUN_INTRO: &str = "excuse check --run-coverage could not run, so the coverage of the code is not checked. Fix it if it belongs to the current work, otherwise tell the user.";
const PROBLEMS_LEFT_INTRO: &str = "excuse check still found problems in the coverage of the code after sending you back 5 times in your previous turn. Fix them if they belong to the current work, otherwise tell the user.";
const OUTPUT_LINES_KEPT: usize = 50;
pub const MAX_BLOCKS: u32 = 5;

#[derive(Error, Debug)]
pub enum HookInputError {
    #[error("cannot read the input: {0}")]
    Unreadable(std::io::Error),
    #[error("not JSON: {0}")]
    NotJson(serde_json::Error),
    #[error("no session_id string")]
    NoSessionId,
    #[error("session_id must be 1 to 128 ASCII letters, digits, - or _")]
    InvalidSessionId,
}

struct HookInput {
    session_id: String,
    stop_hook_active: bool,
}

pub fn read_session_id(input: &mut dyn Read) -> Result<String, Error> {
    read_input(input).map(|input| input.session_id)
}

fn read_input(input: &mut dyn Read) -> Result<HookInput, Error> {
    parse_input(input).map_err(|source| Error::HookInputInvalid { source })
}

fn parse_input(input: &mut dyn Read) -> Result<HookInput, HookInputError> {
    let mut bytes = Vec::new();
    input
        .read_to_end(&mut bytes)
        .map_err(HookInputError::Unreadable)?;
    let document: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(HookInputError::NotJson)?;
    let id = document
        .get("session_id")
        .and_then(serde_json::Value::as_str)
        .ok_or(HookInputError::NoSessionId)?;
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    if !(1..=128).contains(&id.len()) || !id.bytes().all(allowed) {
        return Err(HookInputError::InvalidSessionId);
    }
    let stop_hook_active = document.get("stop_hook_active") == Some(&serde_json::Value::Bool(true));
    Ok(HookInput {
        session_id: id.to_string(),
        stop_hook_active,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserPromptSubmitOptions {
    pub temp_dir: String,
    pub uid: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct UserPromptSubmitResponse {
    pub additional_context: Option<String>,
}

pub fn user_prompt_submit(
    options: &UserPromptSubmitOptions,
    input: &mut dyn Read,
) -> Result<UserPromptSubmitResponse, Error> {
    let session_id = read_session_id(input)?;
    let dir = session_dir(&options.temp_dir, options.uid, &session_id)?;
    let messages = mailbox::take(&format!("{dir}/mailbox"))?;
    let additional_context = (!messages.is_empty()).then(|| {
        messages
            .iter()
            .map(|message| message.trim_end_matches(['\n', '\r']))
            .collect::<Vec<_>>()
            .join("\n\n")
    });
    Ok(UserPromptSubmitResponse { additional_context })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StopOptions {
    pub cwd: String,
    pub exfile: Option<String>,
    pub temp_dir: String,
    pub uid: u32,
    pub git: String,
}

#[derive(Debug)]
pub enum StopOutcome {
    Skipped,
    Ok,
    ProblemsFound {
        response: CheckResponse,
        sent_back: u32,
    },
    ProblemsLeft(CheckResponse),
    CannotRun(Error),
}

#[derive(Debug)]
pub struct StopResponse {
    pub outcome: StopOutcome,
    pub failures: Vec<Error>,
}

pub fn stop(
    options: &StopOptions,
    input: &mut dyn Read,
    warn: &mut dyn FnMut(Warning),
) -> Result<StopResponse, Error> {
    let skipped = StopResponse {
        outcome: StopOutcome::Skipped,
        failures: Vec::new(),
    };
    let hook_input = read_input(input)?;
    let Some(state) = read_tree_state(&options.cwd, &options.git)? else {
        return Ok(skipped);
    };
    let dir = session_dir(&options.temp_dir, options.uid, &hook_input.session_id)?;
    let blocks_path = format!("{dir}/stop-blocks");
    let mut blocks = read_blocks(&blocks_path);
    if !hook_input.stop_hook_active && blocks > 0 {
        write_blocks(&blocks_path, 0)?;
        blocks = 0;
    }
    let record = format!("{dir}/stop-state");
    if recorded_state(&record)?.is_some_and(|recorded| recorded == state.as_bytes()) {
        return Ok(skipped);
    }

    let check_options = CheckOptions {
        cwd: options.cwd.clone(),
        exfile: options.exfile.clone(),
        run_coverage: true,
    };
    let mut output = Vec::new();
    let result = check(&check_options, warn, &mut output);

    let mut failures = Vec::new();
    if let Err(failure) = record_state(options, &record) {
        failures.push(failure);
    }
    let outcome = match result {
        Ok(response) => match response.status {
            Status::Ok => StopOutcome::Ok,
            Status::ProblemsFound if blocks < MAX_BLOCKS => {
                let sent_back = blocks + 1;
                if let Err(failure) = write_blocks(&blocks_path, sent_back) {
                    failures.push(failure);
                }
                StopOutcome::ProblemsFound {
                    response,
                    sent_back,
                }
            }
            Status::ProblemsFound => {
                let message = format!(
                    "{PROBLEMS_LEFT_INTRO}\n\n{}",
                    render_check(&response).trim_end_matches('\n')
                );
                if let Err(failure) = mailbox::post(&format!("{dir}/mailbox"), &message) {
                    failures.push(failure);
                }
                StopOutcome::ProblemsLeft(response)
            }
        },
        Err(error) => {
            let message = cannot_run_message(&error, &options.cwd, &output);
            if let Err(failure) = mailbox::post(&format!("{dir}/mailbox"), &message) {
                failures.push(failure);
            }
            StopOutcome::CannotRun(error)
        }
    };
    Ok(StopResponse { outcome, failures })
}

fn read_blocks(path: &str) -> u32 {
    let Ok(content) = fs::read(path) else {
        return 0;
    };
    if content.is_empty() || !content.iter().all(u8::is_ascii_digit) {
        return 0;
    }
    String::from_utf8_lossy(&content).parse().unwrap_or(0)
}

fn write_blocks(path: &str, blocks: u32) -> Result<(), Error> {
    write_if_changed(path, blocks.to_string().as_bytes()).map_err(|error| {
        Error::HookStateUnusable {
            path: error.path,
            source: error.source,
        }
    })?;
    Ok(())
}

fn recorded_state(path: &str) -> Result<Option<Vec<u8>>, Error> {
    match fs::read(path) {
        Ok(state) => Ok(Some(state)),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(Error::HookStateUnusable {
            path: path.to_string(),
            source,
        }),
    }
}

// The tree is read again: the files written by the coverage command are part of it.
fn record_state(options: &StopOptions, path: &str) -> Result<(), Error> {
    if let Some(state) = read_tree_state(&options.cwd, &options.git)? {
        write_if_changed(path, state.as_bytes()).map_err(|error| Error::HookStateUnusable {
            path: error.path,
            source: error.source,
        })?;
    }
    Ok(())
}

pub fn cannot_run_message(error: &Error, cwd: &str, output: &[u8]) -> String {
    let text = render_error(error, cwd);
    let mut message = format!("{CANNOT_RUN_INTRO}\n\n{}", text.trim_end_matches('\n'));
    if matches!(error, Error::CoverageCommandFailed { .. })
        && let Some(end) = last_lines(output, OUTPUT_LINES_KEPT)
    {
        message.push_str("\n\nEnd of the output of the coverage command:\n");
        message.push_str(&end);
    }
    message
}

fn last_lines(output: &[u8], kept: usize) -> Option<String> {
    let text = String::from_utf8_lossy(output);
    let mut lines: Vec<&str> = text
        .split_inclusive('\n')
        .map(|line| match line.strip_suffix('\n') {
            Some(line) => line.strip_suffix('\r').unwrap_or(line),
            None => line,
        })
        .collect();
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }
    if lines.is_empty() {
        return None;
    }
    let left_out = lines.len().saturating_sub(kept);
    let end = lines[left_out..].join("\n");
    Some(if left_out == 0 {
        end
    } else {
        format!("\u{2026} {left_out} earlier lines left out\n{end}")
    })
}

#[cfg(test)]
mod tests;
