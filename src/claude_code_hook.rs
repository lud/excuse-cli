use std::io::Read;

use thiserror::Error;

use crate::error::Error;
use crate::mailbox;
use crate::session_dir::session_dir;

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

pub fn read_session_id(input: &mut dyn Read) -> Result<String, Error> {
    parse_session_id(input).map_err(|source| Error::HookInputInvalid { source })
}

fn parse_session_id(input: &mut dyn Read) -> Result<String, HookInputError> {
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
    Ok(id.to_string())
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

#[cfg(test)]
mod tests;
