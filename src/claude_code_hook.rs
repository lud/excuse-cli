use std::fs;
use std::io::{self, Read};

use thiserror::Error;

use crate::atomic_write::write_if_changed;
use crate::check::{CheckOptions, check, load_document};
use crate::check_text::render_check;
use crate::error::Error;
use crate::error_text::render_error;
use crate::exit_codes::Status;
use crate::mailbox;
use crate::session_dir::session_dir;
use crate::tree_state::read_tree_state;
use crate::warning::Warning;

const CANNOT_RUN_INTRO: &str = "excuse check --run-coverage could not run, so the coverage of the code is not checked. Fix it if it belongs to the current work, otherwise report it.";
const VERIFY_INTRO: &str = "excuse hook claude-code check cannot work in this project, so the coverage of the code will not be checked. Fix it if it belongs to the current work, otherwise report it.";
const PROBLEMS_INTRO: &str = "excuse check found problems in the coverage of the code. Test or remove the uncovered code and fix the entries; excuse only what no test can reach.";
const REPEATED_PROBLEMS: &str =
    "The working tree did not change since the last check: these are its problems again.";
const REPEATED_ERROR: &str =
    "The working tree did not change since the last check: this is its error again.";
const WAY_OUT_RELEASE: &str =
    "If you cannot fix the problems, explain why and end your turn without changing files.";
const WAY_OUT_REPEAT: &str = "If you cannot fix the problems, report why.";
const OUTPUT_LINES_KEPT: usize = 50;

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
    #[error("no hook_event_name string")]
    NoEventName,
    #[error("agent_id must be 1 to 128 ASCII letters, digits, - or _")]
    InvalidAgentId,
    #[error("no tool_name string")]
    NoToolName,
}

struct CheckInput {
    session_id: String,
    agent_id: Option<String>,
    event: HookEvent,
    stop_hook_active: bool,
}

pub fn read_session_id(input: &mut dyn Read) -> Result<String, Error> {
    read_document(input)
        .and_then(|document| session_id_of(&document))
        .map_err(invalid_input)
}

fn invalid_input(source: HookInputError) -> Error {
    Error::HookInputInvalid { source }
}

fn read_document(input: &mut dyn Read) -> Result<serde_json::Value, HookInputError> {
    let mut bytes = Vec::new();
    input
        .read_to_end(&mut bytes)
        .map_err(HookInputError::Unreadable)?;
    serde_json::from_slice(&bytes).map_err(HookInputError::NotJson)
}

fn session_id_of(document: &serde_json::Value) -> Result<String, HookInputError> {
    let id = document
        .get("session_id")
        .and_then(serde_json::Value::as_str)
        .ok_or(HookInputError::NoSessionId)?;
    if !is_path_segment(id) {
        return Err(HookInputError::InvalidSessionId);
    }
    Ok(id.to_string())
}

fn is_path_segment(id: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    (1..=128).contains(&id.len()) && id.bytes().all(allowed)
}

fn agent_id_of(document: &serde_json::Value) -> Result<Option<String>, HookInputError> {
    let Some(value) = document.get("agent_id") else {
        return Ok(None);
    };
    let id = value
        .as_str()
        .filter(|id| is_path_segment(id))
        .ok_or(HookInputError::InvalidAgentId)?;
    Ok(Some(id.to_string()))
}

fn event_name_of(document: &serde_json::Value) -> Result<&str, HookInputError> {
    document
        .get("hook_event_name")
        .and_then(serde_json::Value::as_str)
        .ok_or(HookInputError::NoEventName)
}

// `None`: the input is a call of another tool than `tool`.
fn parse_check_input(
    document: &serde_json::Value,
    tool: Option<&str>,
) -> Result<Option<CheckInput>, HookInputError> {
    let session_id = session_id_of(document)?;
    let agent_id = agent_id_of(document)?;
    let event = match event_name_of(document)? {
        "Stop" => HookEvent::Stop,
        "PreToolUse" => HookEvent::PreToolUse,
        _ => HookEvent::Other,
    };
    if let Some(tool) = tool {
        let name = document
            .get("tool_name")
            .and_then(serde_json::Value::as_str)
            .ok_or(HookInputError::NoToolName)?;
        if name != tool {
            return Ok(None);
        }
    }
    let stop_hook_active = document.get("stop_hook_active") == Some(&serde_json::Value::Bool(true));
    Ok(Some(CheckInput {
        session_id,
        agent_id,
        event,
        stop_hook_active,
    }))
}

fn take_messages(session: &str) -> Result<Option<String>, Error> {
    let messages = mailbox::take(&format!("{session}/mailbox"))?;
    Ok((!messages.is_empty()).then(|| {
        messages
            .iter()
            .map(|message| message.trim_end_matches(['\n', '\r']))
            .collect::<Vec<_>>()
            .join("\n\n")
    }))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiveOptions {
    pub temp_dir: String,
    pub uid: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ReceiveResponse {
    pub additional_context: Option<String>,
}

pub fn receive(options: &ReceiveOptions, input: &mut dyn Read) -> Result<ReceiveResponse, Error> {
    let session_id = read_session_id(input)?;
    let dir = session_dir(&options.temp_dir, options.uid, &session_id)?;
    let additional_context = take_messages(&dir)?;
    Ok(ReceiveResponse { additional_context })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaxBlocks {
    Limit(u32),
    Infinity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnUnchanged {
    Repeat,
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnError {
    Block,
    Release,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckHookOptions {
    pub cwd: String,
    pub exfile: Option<String>,
    pub temp_dir: String,
    pub uid: u32,
    pub git: String,
    pub max_blocks: MaxBlocks,
    pub on_unchanged: OnUnchanged,
    pub on_error: OnError,
    pub tool: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookEvent {
    Stop,
    PreToolUse,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SendBack {
    pub event: HookEvent,
    pub reason: String,
}

// What Claude Code is told: no field set is no answer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CheckHookAnswer {
    pub send_back: Option<SendBack>,
    pub system_message: Option<String>,
}

pub fn check_hook(
    options: &CheckHookOptions,
    input: &mut dyn Read,
    warn: &mut dyn FnMut(Warning),
) -> CheckHookAnswer {
    let mut answer = CheckHookAnswer::default();
    // A count that cannot be kept could send the agent back forever: such a failure
    // replaces the whole answer.
    if let Err(failure) = run_check_hook(options, input, warn, &mut answer) {
        answer = CheckHookAnswer::default();
        answer.tell(&failure, &options.cwd);
    }
    answer
}

impl CheckHookAnswer {
    fn add_message(&mut self, message: String) {
        match &mut self.system_message {
            Some(messages) => {
                messages.push_str("\n\n");
                messages.push_str(&message);
            }
            None => self.system_message = Some(message),
        }
    }

    fn tell(&mut self, failure: &Error, cwd: &str) {
        self.add_message(system_message(failure, cwd));
    }

    fn post(&mut self, session: &str, message: &str, cwd: &str) {
        if let Err(failure) = mailbox::post(&format!("{session}/mailbox"), message) {
            self.tell(&failure, cwd);
        }
    }

    fn refuse_input(
        &mut self,
        source: HookInputError,
        document: Option<&serde_json::Value>,
        options: &CheckHookOptions,
    ) {
        let error = invalid_input(source);
        self.tell(&error, &options.cwd);
        let Some(Ok(session_id)) = document.map(session_id_of) else {
            return;
        };
        match session_dir(&options.temp_dir, options.uid, &session_id) {
            Ok(session) => self.post(
                &session,
                &cannot_run_message(&error, &options.cwd, &[]),
                &options.cwd,
            ),
            Err(failure) => self.tell(&failure, &options.cwd),
        }
    }
}

pub(crate) fn system_message(error: &Error, cwd: &str) -> String {
    let text = render_error(error, cwd);
    let text = text.strip_prefix("error: ").unwrap_or(&text).trim_end();
    format!("excuse: {text}")
}

fn run_check_hook(
    options: &CheckHookOptions,
    input: &mut dyn Read,
    warn: &mut dyn FnMut(Warning),
    answer: &mut CheckHookAnswer,
) -> Result<(), Error> {
    let document = match read_document(input) {
        Ok(document) => document,
        Err(source) => {
            answer.refuse_input(source, None, options);
            return Ok(());
        }
    };
    let input = match parse_check_input(&document, options.tool.as_deref()) {
        Ok(Some(input)) => input,
        Ok(None) => return Ok(()),
        Err(source) => {
            answer.refuse_input(source, Some(&document), options);
            return Ok(());
        }
    };
    let Some(tree) = read_tree_state(&options.cwd, &options.git).transpose() else {
        return Ok(());
    };
    let session = session_dir(&options.temp_dir, options.uid, &input.session_id)?;
    let result = Agent::open(&session, &input).and_then(|agent| {
        let mut hook = Hook {
            options,
            event: input.event,
            is_subagent: input.agent_id.is_some(),
            session: &session,
            agent,
            answer,
        };
        match tree {
            Ok(tree) => hook.check_tree(&tree, warn),
            Err(error) => hook.handle_error(&error, &error_details(&error, &options.cwd, &[])),
        }
    });
    if let Err(failure) = &result {
        let message = cannot_run_message(failure, &options.cwd, &[]);
        let _ = mailbox::post(&format!("{session}/mailbox"), &message);
    }
    result
}

struct Agent {
    dir: String,
    blocks: u32,
}

impl Agent {
    fn open(session: &str, input: &CheckInput) -> Result<Agent, Error> {
        let dir = match &input.agent_id {
            None => session.to_string(),
            Some(id) => {
                let dir = format!("{session}/agents/{id}");
                fs::create_dir_all(&dir).map_err(|source| unusable(&dir, source))?;
                dir
            }
        };
        let blocks = read_blocks(&format!("{dir}/blocks"))?;
        let mut agent = Agent { dir, blocks };
        let new_turn = input.event == HookEvent::Stop && !input.stop_hook_active;
        if new_turn {
            agent.reset_blocks()?;
        }
        Ok(agent)
    }

    fn set_blocks(&mut self, blocks: u32) -> Result<(), Error> {
        write_state(
            &format!("{}/blocks", self.dir),
            blocks.to_string().as_bytes(),
        )?;
        self.blocks = blocks;
        Ok(())
    }

    fn reset_blocks(&mut self) -> Result<(), Error> {
        if self.blocks > 0 {
            self.set_blocks(0)?;
        }
        Ok(())
    }

    fn has_checked(&self, tree: &str) -> Result<bool, Error> {
        let recorded = read_state(&format!("{}/tree-state", self.dir))?;
        Ok(recorded.is_some_and(|recorded| recorded == tree.as_bytes()))
    }

    fn last_result(&self) -> Result<Option<LastResult>, Error> {
        let saved = read_state(&format!("{}/last-result", self.dir))?;
        Ok(saved.and_then(|saved| LastResult::decode(&saved)))
    }

    // The result goes first: a recorded tree never comes with the result of another one.
    fn record(&self, tree: &str, result: &LastResult) -> Result<(), Error> {
        write_state(
            &format!("{}/last-result", self.dir),
            result.encode().as_bytes(),
        )?;
        write_state(&format!("{}/tree-state", self.dir), tree.as_bytes())
    }
}

enum LastResult {
    Ok,
    Problems(String),
    Error(String),
}

impl LastResult {
    fn encode(&self) -> String {
        match self {
            LastResult::Ok => "ok\n".to_string(),
            LastResult::Problems(text) => format!("problems\n{text}"),
            LastResult::Error(details) => format!("error\n{details}"),
        }
    }

    fn decode(saved: &[u8]) -> Option<LastResult> {
        let (kind, text) = std::str::from_utf8(saved).ok()?.split_once('\n')?;
        match kind {
            "ok" => Some(LastResult::Ok),
            "problems" => Some(LastResult::Problems(text.to_string())),
            "error" => Some(LastResult::Error(text.to_string())),
            _ => None,
        }
    }
}

struct Hook<'a> {
    options: &'a CheckHookOptions,
    event: HookEvent,
    is_subagent: bool,
    session: &'a str,
    agent: Agent,
    answer: &'a mut CheckHookAnswer,
}

impl Hook<'_> {
    fn check_tree(&mut self, tree: &str, warn: &mut dyn FnMut(Warning)) -> Result<(), Error> {
        if self.agent.has_checked(tree)? {
            match self.options.on_unchanged {
                OnUnchanged::Release => return Ok(()),
                OnUnchanged::Repeat => {
                    if let Some(last) = self.agent.last_result()? {
                        return self.repeat(&last);
                    }
                }
            }
        }

        let check_options = CheckOptions {
            cwd: self.options.cwd.clone(),
            exfile: self.options.exfile.clone(),
            run_coverage: true,
        };
        let mut output = Vec::new();
        let checked = check(&check_options, warn, &mut output);
        // The tree is read again: the files written by the coverage command are part of it.
        let tree_after = read_tree_state(&self.options.cwd, &self.options.git);
        let record = |agent: &Agent, result: &LastResult| match &tree_after {
            Ok(Some(tree)) => agent.record(tree, result),
            _ => Ok(()),
        };
        match checked {
            Ok(response) => match response.status {
                Status::Ok => {
                    record(&self.agent, &LastResult::Ok)?;
                    self.agent.reset_blocks()?;
                }
                Status::ProblemsFound => {
                    let text = render_check(&response).trim_end_matches('\n').to_string();
                    record(&self.agent, &LastResult::Problems(text.clone()))?;
                    self.handle_problems(&text)?;
                }
            },
            Err(error) => {
                let details = error_details(&error, &self.options.cwd, &output);
                record(&self.agent, &LastResult::Error(details.clone()))?;
                self.handle_error(&error, &details)?;
            }
        }
        if let Err(failure) = tree_after {
            self.answer.tell(&failure, &self.options.cwd);
            self.post(&cannot_run_message(&failure, &self.options.cwd, &[]));
        }
        Ok(())
    }

    fn repeat(&mut self, last: &LastResult) -> Result<(), Error> {
        match last {
            LastResult::Ok => self.agent.reset_blocks(),
            LastResult::Problems(text) if self.can_send_back() => {
                self.send_back_problems(text, Some(REPEATED_PROBLEMS))
            }
            LastResult::Error(details) if self.sends_errors_back() => {
                self.send_back_error(details, Some(REPEATED_ERROR))
            }
            LastResult::Problems(_) | LastResult::Error(_) => Ok(()),
        }
    }

    fn can_send_back(&self) -> bool {
        match self.options.max_blocks {
            MaxBlocks::Limit(limit) => self.agent.blocks < limit,
            MaxBlocks::Infinity => true,
        }
    }

    fn sends_errors_back(&self) -> bool {
        self.options.on_error == OnError::Block && self.can_send_back()
    }

    fn handle_problems(&mut self, text: &str) -> Result<(), Error> {
        match self.options.max_blocks {
            MaxBlocks::Limit(limit) if !self.can_send_back() => {
                self.answer.add_message(format!(
                    "excuse: coverage problems remain after rejecting the changes {limit} times; run excuse check to see them"
                ));
                self.post(&format!(
                    "excuse check still found problems in the coverage of the code after rejecting the changes {limit} times. Fix them if they belong to the current work, otherwise report them.\n\n{text}"
                ));
                Ok(())
            }
            _ => self.send_back_problems(text, None),
        }
    }

    fn handle_error(&mut self, error: &Error, details: &str) -> Result<(), Error> {
        if self.sends_errors_back() {
            return self.send_back_error(details, None);
        }
        self.answer.tell(error, &self.options.cwd);
        self.post(&format!("{CANNOT_RUN_INTRO}\n\n{details}"));
        Ok(())
    }

    fn send_back_problems(&mut self, text: &str, repeated: Option<&str>) -> Result<(), Error> {
        let count = self.count_block()?;
        let way_out = match self.options.on_unchanged {
            OnUnchanged::Repeat => WAY_OUT_REPEAT,
            OnUnchanged::Release => WAY_OUT_RELEASE,
        };
        let last_line = match count {
            Some(count) => format!("{count} {way_out}"),
            None => way_out.to_string(),
        };
        let head: Vec<&str> = [Some(PROBLEMS_INTRO), repeated, Some(&last_line)]
            .into_iter()
            .flatten()
            .collect();
        self.send_back(format!("{}\n\n{text}", head.join("\n")));
        Ok(())
    }

    fn send_back_error(&mut self, details: &str, repeated: Option<&str>) -> Result<(), Error> {
        let count = self.count_block()?;
        let head: Vec<&str> = [Some(CANNOT_RUN_INTRO), repeated, count.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        self.send_back(format!("{}\n\n{details}", head.join("\n")));
        Ok(())
    }

    // Counts one more send-back, and tells where the count stands when it has a limit.
    fn count_block(&mut self) -> Result<Option<String>, Error> {
        let sent_back = self.agent.blocks.saturating_add(1);
        self.agent.set_blocks(sent_back)?;
        let MaxBlocks::Limit(limit) = self.options.max_blocks else {
            return Ok(None);
        };
        let times_left = match limit.saturating_sub(sent_back) {
            0 => "this is the last time".to_string(),
            1 => "at most 1 more time".to_string(),
            left => format!("at most {left} more times"),
        };
        Ok(Some(format!(
            "You were sent back {sent_back} of {limit} times, {times_left}."
        )))
    }

    fn send_back(&mut self, mut reason: String) {
        // The mailbox is the main agent's.
        if !self.is_subagent {
            match take_messages(self.session) {
                Ok(Some(messages)) => {
                    reason.push_str("\n\n");
                    reason.push_str(&messages);
                }
                Ok(None) => {}
                Err(failure) => self.answer.tell(&failure, &self.options.cwd),
            }
        }
        self.answer.send_back = Some(SendBack {
            event: self.event,
            reason,
        });
    }

    fn post(&mut self, message: &str) {
        self.answer.post(self.session, message, &self.options.cwd);
    }
}

fn read_blocks(path: &str) -> Result<u32, Error> {
    let content = read_state(path)?.unwrap_or_default();
    if !content.iter().all(u8::is_ascii_digit) {
        return Ok(0);
    }
    Ok(String::from_utf8_lossy(&content).parse().unwrap_or(0))
}

fn read_state(path: &str) -> Result<Option<Vec<u8>>, Error> {
    match fs::read(path) {
        Ok(content) => Ok(Some(content)),
        Err(source) if source.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(source) => Err(unusable(path, source)),
    }
}

fn write_state(path: &str, content: &[u8]) -> Result<(), Error> {
    write_if_changed(path, content).map_err(|error| unusable(&error.path, error.source))?;
    Ok(())
}

fn unusable(path: &str, source: io::Error) -> Error {
    Error::HookStateUnusable {
        path: path.to_string(),
        source,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyOptions {
    pub cwd: String,
    pub exfile: Option<String>,
    pub temp_dir: String,
    pub uid: u32,
    pub git: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentContext {
    pub event: String,
    pub text: String,
}

// What Claude Code is told: no field set is no answer.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VerifyAnswer {
    pub context: Option<AgentContext>,
    pub system_message: Option<String>,
}

pub fn verify(
    options: &VerifyOptions,
    input: &mut dyn Read,
    warn: &mut dyn FnMut(Warning),
) -> VerifyAnswer {
    let mut problems = Vec::new();
    let document = match read_document(input) {
        Ok(document) => Some(document),
        Err(source) => {
            problems.push(invalid_input(source));
            None
        }
    };
    let mut event = None;
    let mut state = None;
    let mut is_subagent = false;
    if let Some(document) = &document {
        let session_id = session_id_of(document)
            .map_err(|source| problems.push(invalid_input(source)))
            .ok();
        let agent_id = agent_id_of(document)
            .map_err(|source| problems.push(invalid_input(source)))
            .ok();
        let name = event_name_of(document)
            .map_err(|source| problems.push(invalid_input(source)))
            .ok();
        // The input is valid as far as it was read: the answer can name its event.
        if problems.is_empty() {
            event = name;
        }
        if let (Some(session_id), Some(agent_id)) = (session_id, agent_id) {
            is_subagent = agent_id.is_some();
            state = Some((session_id, agent_id));
        }
    }

    let mut session = None;
    if let Some((session_id, agent_id)) = state {
        match session_dir(&options.temp_dir, options.uid, &session_id) {
            Ok(dir) => {
                if let Err(problem) = verify_state(&dir, agent_id.as_deref()) {
                    problems.push(problem);
                }
                session = Some(dir);
            }
            Err(problem) => problems.push(problem),
        }
    }
    match read_tree_state(&options.cwd, &options.git) {
        Ok(Some(_)) => {}
        Ok(None) => problems.push(Error::NotAGitRepository),
        Err(problem) => problems.push(problem),
    }
    match load_document(&options.cwd, options.exfile.as_deref(), warn) {
        Ok((_, excuses)) if excuses.frontmatter.config.coverage_command.is_none() => {
            problems.push(Error::CoverageCommandNotConfigured);
        }
        Ok(_) => {}
        Err(problem) => problems.push(problem),
    }

    if problems.is_empty() {
        return VerifyAnswer::default();
    }
    let mut messages: Vec<String> = problems
        .iter()
        .map(|problem| system_message(problem, &options.cwd))
        .collect();
    let context = event.map(|event| {
        let details: Vec<String> = problems
            .iter()
            .map(|problem| error_details(problem, &options.cwd, &[]))
            .collect();
        AgentContext {
            event: event.to_string(),
            text: format!("{VERIFY_INTRO}\n\n{}", details.join("\n\n")),
        }
    });
    // Claude Code does not show the user the messages of a subagent: the main agent
    // gets them from the mailbox.
    if is_subagent
        && let (Some(context), Some(session)) = (&context, &session)
        && let Err(failure) = mailbox::post(&format!("{session}/mailbox"), &context.text)
    {
        messages.push(system_message(&failure, &options.cwd));
    }
    VerifyAnswer {
        context,
        system_message: Some(messages.join("\n\n")),
    }
}

// A file of its own tries the directory, so that no state of `check` is touched.
fn verify_state(session: &str, agent_id: Option<&str>) -> Result<(), Error> {
    let dir = match agent_id {
        None => session.to_string(),
        Some(id) => format!("{session}/agents/{id}"),
    };
    let probe = format!("{dir}/verify.{}", std::process::id());
    fs::create_dir_all(&dir)
        .and_then(|()| fs::File::create_new(&probe))
        .and_then(|_| fs::remove_file(&probe))
        .map_err(|source| unusable(&dir, source))
}

pub fn cannot_run_message(error: &Error, cwd: &str, output: &[u8]) -> String {
    format!(
        "{CANNOT_RUN_INTRO}\n\n{}",
        error_details(error, cwd, output)
    )
}

fn error_details(error: &Error, cwd: &str, output: &[u8]) -> String {
    let mut details = render_error(error, cwd).trim_end_matches('\n').to_string();
    if matches!(error, Error::CoverageCommandFailed { .. })
        && let Some(end) = last_lines(output, OUTPUT_LINES_KEPT)
    {
        details.push_str("\n\nEnd of the output of the coverage command:\n");
        details.push_str(&end);
    }
    details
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
