use std::fmt::Write;

use crate::show::{CodeLine, EntryCode, Pages, ShowResponse, ShownEntry};

pub fn render_show(response: &ShowResponse, line_numbers: bool) -> String {
    if response.matching == 0 {
        return "No entries.\n".to_string();
    }
    let mut text = String::new();
    for shown in &response.entries {
        write_block(&mut text, shown, line_numbers);
        text.push('\n');
    }
    text.push_str(&last_line(response));
    text.push('\n');
    text
}

fn write_block(text: &mut String, shown: &ShownEntry, line_numbers: bool) {
    let entry = &shown.entry;
    let _ = write!(
        text,
        "{}\n  line: {}\n  reason: {}\n",
        entry.range, entry.line, entry.reason
    );
    let (state, lines): (Option<String>, &[CodeLine]) = match &shown.code {
        None => (None, &[]),
        Some(EntryCode::Sound(lines)) => (None, lines),
        Some(EntryCode::Stale(lines)) => (
            Some("stale, the code changed since the entry was recorded".to_string()),
            lines,
        ),
        Some(EntryCode::OutsideRoot) => (
            Some("outside_root, outside the directory of the excuse file".to_string()),
            &[],
        ),
        Some(EntryCode::NotAFile) => (Some("not_a_file, not a file".to_string()), &[]),
        Some(EntryCode::MissingFile) => (Some("missing_file, no such file".to_string()), &[]),
        Some(EntryCode::PastEndOfFile { file_lines }) => {
            let plural = if *file_lines == 1 { "" } else { "s" };
            (
                Some(format!(
                    "past_end_of_file, the file has {file_lines} line{plural}"
                )),
                &[],
            )
        }
    };
    if let Some(state) = state {
        let _ = writeln!(text, "  state: {state}");
    }
    if lines.is_empty() {
        return;
    }
    let width = lines
        .iter()
        .map(|line| line.number.to_string().len())
        .max()
        .unwrap_or(0);
    text.push('\n');
    for line in lines {
        text.push_str("  ");
        if line_numbers {
            let _ = write!(text, "{:>width$} ", line.number);
        }
        text.push(if line.excused { '>' } else { '|' });
        if !line.text.is_empty() {
            text.push(' ');
            text.push_str(&line.text);
        }
        text.push('\n');
    }
}

fn last_line(response: &ShowResponse) -> String {
    let matching = response.matching as u64;
    let Pages::Page { page, per_page } = response.pages else {
        let plural = if matching == 1 { "entry" } else { "entries" };
        return format!("{matching} {plural}.");
    };
    let (page, per_page) = (u64::from(page.get()), u64::from(per_page.get()));
    let total = matching.div_ceil(per_page);
    if response.entries.is_empty() {
        let verb = if total == 1 { "is" } else { "are" };
        return format!("No page {page}, there {verb} {total}.");
    }
    let first = (page - 1) * per_page + 1;
    let count = response.entries.len() as u64;
    let shown = if count == 1 {
        format!("entry {first}")
    } else {
        format!("entries {first}-{}", first + count - 1)
    };
    let next = if page < total {
        format!(" Next: --page {}", page + 1)
    } else {
        String::new()
    };
    format!("Page {page} of {total} ({shown} of {matching}).{next}")
}

#[cfg(test)]
mod tests;
