use std::io::{self, PipeReader, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::process::{Command, ExitStatus, Stdio};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::check::Notice;
use crate::coverage_report::configured_report;
use crate::error::Error;
use crate::excuse_frontmatter::Config;
use crate::output_tail::OutputTail;
use crate::paths;

pub(crate) fn run_coverage_command(
    root: &str,
    config: &Config,
    notify: &mut dyn FnMut(Notice),
) -> Result<(), Error> {
    let (_, report) = configured_report(config)?;
    let command = config
        .coverage_command
        .as_deref()
        .ok_or(Error::CoverageCommandNotConfigured)?;
    let report_path = paths::resolve(root, report);
    let modified_before = modification_time(&report_path).ok();

    notify(Notice::CoverageCommandStarted {
        command: command.to_string(),
    });
    let mut tail = OutputTail::new();
    let status =
        run_shell(root, command, &mut tail).map_err(|source| Error::CoverageCommandFailed {
            command: command.to_string(),
            exit_code: None,
            signal: None,
            source: Some(source),
            output: None,
        })?;
    if !status.success() {
        return Err(Error::CoverageCommandFailed {
            command: command.to_string(),
            exit_code: status.code(),
            signal: status.signal(),
            source: None,
            output: tail.finish(),
        });
    }

    let updated = match modification_time(&report_path) {
        Ok(modified) => Some(modified) != modified_before,
        // Other failures are left to the loading of the report, which names them.
        Err(error) => error.kind() != io::ErrorKind::NotFound,
    };
    if updated {
        Ok(())
    } else {
        Err(Error::CoverageReportNotUpdated {
            path: report_path,
            output: tail.finish(),
        })
    }
}

fn modification_time(path: &str) -> io::Result<SystemTime> {
    std::fs::metadata(path)?.modified()
}

fn run_shell(root: &str, command: &str, output: &mut OutputTail) -> io::Result<ExitStatus> {
    // One pipe for both streams keeps the order of the writes.
    let (reader, writer) = io::pipe()?;
    let mut end_writer = writer.try_clone()?;
    let mut child = Command::new("sh")
        .arg("-c")
        .arg(command)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(writer.try_clone()?)
        .stderr(writer)
        .spawn()?;

    // Processes left running keep the pipe open, so its end cannot be awaited.
    // A marker written after the exit follows everything the command wrote.
    let marker = end_marker();
    let written_marker = marker.clone();
    let waiter = thread::spawn(move || {
        let status = child.wait();
        let _ = end_writer.write_all(&written_marker);
        status
    });
    forward_until(reader, &marker, output);
    waiter.join().expect("waiting for a process does not panic")
}

// Shorter than PIPE_BUF, so it is never interleaved with other writes.
fn end_marker() -> Vec<u8> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    format!("\0excuse-end-of-command-{}-{nanos}\0", std::process::id()).into_bytes()
}

fn forward_until(mut reader: PipeReader, marker: &[u8], output: &mut OutputTail) {
    let mut chunk = [0; 8192];
    let mut pending = Vec::new();
    loop {
        let read = match reader.read(&mut chunk) {
            Ok(0) => break,
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        };
        pending.extend_from_slice(&chunk[..read]);
        if let Some(end) = pending.windows(marker.len()).position(|w| w == marker) {
            pending.truncate(end);
            break;
        }
        // The end of the chunk may be the beginning of the marker.
        let held = (1..marker.len().min(pending.len() + 1))
            .rev()
            .find(|&length| pending.ends_with(&marker[..length]))
            .unwrap_or(0);
        forward(output, &pending[..pending.len() - held]);
        pending.drain(..pending.len() - held);
    }
    forward(output, &pending);
}

fn forward(output: &mut OutputTail, bytes: &[u8]) {
    output.push(bytes);
}
