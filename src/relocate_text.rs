use std::fmt::Write;

use crate::check::{EntryRef, OtherEntry};
use crate::check_text::write_list;
use crate::exit_codes::Status;
use crate::explain::{pointers as pointers_block, problem_pointers};
use crate::relocate::{MatchRange, RelocateResponse, Unresolved};

pub fn render_relocate(response: &RelocateResponse) -> String {
    let status = match response.status {
        Status::Ok => "ok",
        Status::ProblemsFound => "problems_found",
    };
    let mut text = format!(
        "status: {status}\nexcuse_file: {}\nmoved: {}\n",
        response.excuse_file,
        response.moved.len()
    );
    for moved in &response.moved {
        let _ = writeln!(
            text,
            "  - entry: {}\n    line: {}\n    reason: {}\n    previous_range: {}",
            moved.entry.range, moved.entry.line, moved.entry.reason, moved.previous_range
        );
    }

    write_list(
        &mut text,
        "unresolved",
        &response.unresolved,
        response.max_entry_problems_shown,
        unresolved_text,
    );
    let pointers = problem_pointers("relocate", response.unresolved.iter().map(Unresolved::kind));
    if !pointers.is_empty() {
        text.push_str(&pointers_block(&pointers));
    }
    text
}

fn entry_fields(text: &mut String, kind: &str, entry: &EntryRef) {
    let _ = write!(
        text,
        "  - kind: {kind}\n    entry: {}\n    line: {}\n    reason: {}\n",
        entry.range, entry.line, entry.reason
    );
}

fn conflict_fields(text: &mut String, target: &MatchRange, entries: &[OtherEntry]) {
    let entries: Vec<String> = entries
        .iter()
        .map(|entry| format!("{} at line {}", entry.range, entry.line))
        .collect();
    let _ = write!(
        text,
        "    match: {}\n    entries: {}\n",
        target.range,
        entries.join(", ")
    );
}

fn unresolved_text(text: &mut String, problem: &Unresolved) {
    match problem {
        Unresolved::NoMatch { entry } => entry_fields(text, "no_match", entry),
        Unresolved::SeveralMatches {
            entry,
            matches,
            match_count,
        } => {
            entry_fields(text, "several_matches", entry);
            let ranges: Vec<&str> = matches.iter().map(|found| found.range.as_str()).collect();
            let _ = write!(text, "    matches: {}", ranges.join(", "));
            let others = (*match_count as usize).saturating_sub(matches.len());
            if others > 0 {
                let plural = if others == 1 { "" } else { "s" };
                let _ = write!(text, " and {others} other{plural}");
            }
            text.push('\n');
        }
        Unresolved::Overlap {
            entry,
            target,
            entries,
        } => {
            entry_fields(text, "overlap", entry);
            conflict_fields(text, target, entries);
        }
        Unresolved::RepeatedMatch {
            entry,
            target,
            entries,
        } => {
            entry_fields(text, "repeated_match", entry);
            conflict_fields(text, target, entries);
        }
    }
}

#[cfg(test)]
mod tests;
