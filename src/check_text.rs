use std::fmt::Write;

use crate::check::{CheckResponse, CoverageProblemReport, EntryProblemReport, EntryRef};
use crate::exit_codes::Status;
use crate::explain::{pointers as pointers_block, problem_pointers};

pub fn render_check(response: &CheckResponse) -> String {
    let status = match response.status {
        Status::Ok => "ok",
        Status::ProblemsFound => "problems_found",
    };
    let mut text = format!(
        "status: {status}\nexcuse_file: {}\nreport: {}\nlines:\n  covered: {}\n  excused: {}\n  unexcused: {}\n",
        response.excuse_file,
        response.report,
        response.lines.covered,
        response.lines.excused,
        response.lines.unexcused,
    );
    write_list(
        &mut text,
        "entry_problems",
        &response.entry_problems,
        response.max_entry_problems_shown,
        entry_problem_text,
    );
    write_list(
        &mut text,
        "coverage_problems",
        &response.coverage_problems,
        response.max_coverage_problems_shown,
        coverage_problem_text,
    );
    let kinds = response
        .entry_problems
        .iter()
        .map(EntryProblemReport::kind)
        .chain(
            response
                .coverage_problems
                .iter()
                .map(CoverageProblemReport::kind),
        );
    let pointers = problem_pointers("check", kinds);
    if !pointers.is_empty() {
        text.push_str(&pointers_block(&pointers));
    }
    text
}

pub(crate) fn write_list<T>(
    text: &mut String,
    name: &str,
    problems: &[T],
    limit: u32,
    render: fn(&mut String, &T),
) {
    let _ = writeln!(text, "{name}: {}", problems.len());
    let shown = problems.len().min(limit as usize);
    for problem in &problems[..shown] {
        render(text, problem);
    }
    let rest = problems.len() - shown;
    if shown > 0 && rest > 0 {
        let plural = if rest == 1 { "" } else { "s" };
        let _ = writeln!(text, "  and {rest} other problem{plural}");
    }
}

fn entry_fields(text: &mut String, kind: &str, entry: &EntryRef) {
    let _ = write!(
        text,
        "  - kind: {kind}\n    entry: {}\n    line: {}\n    reason: {}\n",
        entry.range, entry.line, entry.reason
    );
}

fn entry_problem_text(text: &mut String, problem: &EntryProblemReport) {
    match problem {
        EntryProblemReport::OutsideRoot { entry } => entry_fields(text, "outside_root", entry),
        EntryProblemReport::MissingFile { entry } => entry_fields(text, "missing_file", entry),
        EntryProblemReport::NotAFile { entry } => entry_fields(text, "not_a_file", entry),
        EntryProblemReport::Stale { entry } => entry_fields(text, "stale", entry),
        EntryProblemReport::PastEndOfFile { entry, file_lines } => {
            entry_fields(text, "past_end_of_file", entry);
            let _ = writeln!(text, "    file_lines: {file_lines}");
        }
        EntryProblemReport::Overlap { entry, other } => {
            entry_fields(text, "overlap", entry);
            let _ = write!(
                text,
                "    other: {}\n    other_line: {}\n",
                other.range, other.line
            );
        }
    }
}

fn coverage_problem_text(text: &mut String, problem: &CoverageProblemReport) {
    match problem {
        CoverageProblemReport::Uncovered { range, .. } => {
            let _ = write!(text, "  - kind: uncovered\n    range: {range}\n");
        }
        CoverageProblemReport::ExcusedCovered { entry, covered } => {
            entry_fields(text, "excused_covered", entry);
            let _ = writeln!(text, "    covered: {}", covered_ranges(covered));
        }
        CoverageProblemReport::NothingToExcuse { entry } => {
            entry_fields(text, "nothing_to_excuse", entry)
        }
    }
}

pub(crate) fn covered_ranges(lines: &[u32]) -> String {
    let mut parts: Vec<String> = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        let first = lines[index];
        let mut last = first;
        index += 1;
        while index < lines.len() && u64::from(lines[index]) == u64::from(last) + 1 {
            last = lines[index];
            index += 1;
        }
        parts.push(if last == first {
            first.to_string()
        } else {
            format!("{first}-{last}")
        });
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests;
