use std::io::Write;

use crate::coverage_format::CoverageFormat;
use crate::error::Error;
use crate::excuse_frontmatter::{
    DEFAULT_MAX_COVERAGE_PROBLEMS_SHOWN, DEFAULT_MAX_ENTRY_PROBLEMS_SHOWN, SUPPORTED_VERSION,
};
use crate::exit_codes::Status;
use crate::paths::{self, EXCUSE_FILE_NAME};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InitOptions {
    pub cwd: String,
    pub exfile: Option<String>,
    pub format: Option<String>,
    pub report: Option<String>,
    pub coverage_command: Option<String>,
    pub all_defaults: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct InitResponse {
    pub status: Status,
    pub excuse_file: String,
    pub format: String,
    pub report: String,
    pub coverage_command: Option<String>,
}

pub fn init(options: &InitOptions) -> Result<InitResponse, Error> {
    let (format, report) = check_arguments(options)?;
    let cwd = options.cwd.as_str();

    let excuse_path = paths::resolve(cwd, options.exfile.as_deref().unwrap_or(EXCUSE_FILE_NAME));
    let report_path = paths::resolve(cwd, report);
    let written_report = paths::relative(paths::parent_dir(&excuse_path), &report_path);

    let content = frontmatter_text(
        format,
        &written_report,
        options.coverage_command.as_deref(),
        options.all_defaults,
    );
    create_file(&excuse_path, &content)?;

    Ok(InitResponse {
        status: Status::Ok,
        excuse_file: paths::relative(cwd, &excuse_path),
        format: format.name().to_string(),
        report: paths::relative(cwd, &report_path),
        coverage_command: options.coverage_command.clone(),
    })
}

fn check_arguments(options: &InitOptions) -> Result<(CoverageFormat, &str), Error> {
    let invalid = |message: String| Error::InvalidArguments { message };
    let (name, report) = match (options.format.as_deref(), options.report.as_deref()) {
        (Some(name), Some(report)) => (name, report),
        (None, Some(_)) => return Err(invalid("missing --coverage-format".to_string())),
        (Some(_), None) => return Err(invalid("missing --coverage-report".to_string())),
        (None, None) => {
            return Err(invalid(
                "missing --coverage-format and --coverage-report".to_string(),
            ));
        }
    };
    let Some(format) = CoverageFormat::from_name(name) else {
        return Err(invalid(format!(
            "unknown coverage format {name:?}, supported formats: {}",
            CoverageFormat::names().join(", ")
        )));
    };
    if report.is_empty() {
        return Err(invalid("--coverage-report is empty".to_string()));
    }
    if let Some(command) = options.coverage_command.as_deref() {
        if command.is_empty() {
            return Err(invalid("--coverage-command is empty".to_string()));
        }
        if command.contains('\0') {
            return Err(invalid(
                "--coverage-command contains a NUL character".to_string(),
            ));
        }
    }
    Ok((format, report))
}

fn frontmatter_text(
    format: CoverageFormat,
    report: &str,
    coverage_command: Option<&str>,
    all_defaults: bool,
) -> String {
    let mut text = format!(
        "+++\nversion = {SUPPORTED_VERSION}\nformat = \"{}\"\nreport = {}\n",
        format.name(),
        toml_basic_string(report)
    );
    if let Some(command) = coverage_command {
        text.push_str(&format!(
            "coverage_command = {}\n",
            toml_basic_string(command)
        ));
    }
    if all_defaults {
        text.push_str(&format!(
            "max_coverage_problems_shown = {DEFAULT_MAX_COVERAGE_PROBLEMS_SHOWN}\n\
             max_entry_problems_shown = {DEFAULT_MAX_ENTRY_PROBLEMS_SHOWN}\n"
        ));
    }
    text.push_str("+++\n");
    text
}

fn toml_basic_string(value: &str) -> String {
    let mut quoted = String::with_capacity(value.len() + 2);
    quoted.push('"');
    for character in value.chars() {
        match character {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\u{0}'..='\u{1f}' | '\u{7f}' => {
                quoted.push_str(&format!("\\u{:04X}", character as u32))
            }
            _ => quoted.push(character),
        }
    }
    quoted.push('"');
    quoted
}

fn create_file(path: &str, content: &str) -> Result<(), Error> {
    let unwritable = |source| Error::ExcuseFileUnwritable {
        path: path.to_string(),
        source,
    };
    let mut file = std::fs::File::options()
        .write(true)
        .create_new(true)
        .open(path)
        .map_err(|source| {
            if std::fs::symlink_metadata(path).is_ok() {
                Error::ExcuseFileExists {
                    path: path.to_string(),
                }
            } else {
                unwritable(source)
            }
        })?;
    file.write_all(content.as_bytes()).map_err(unwritable)
}

#[cfg(test)]
mod tests;
