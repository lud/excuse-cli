use std::fmt::Write;

use crate::rm::{CommentsMovedTo, RangeNotFound, RmResponse};

pub fn render_rm(response: &RmResponse) -> String {
    let mut text = format!(
        "status: ok\nexcuse_file: {}\nremoved: {}\n",
        response.excuse_file,
        response.removed.len()
    );
    for removed in &response.removed {
        let _ = writeln!(
            text,
            "  - entry: {}\n    line: {}\n    reason: {}",
            removed.entry.range, removed.entry.line, removed.entry.reason
        );
        if let Some(destination) = &removed.comments_moved_to {
            match destination {
                CommentsMovedTo::Entry { range, .. } => {
                    let _ = writeln!(text, "    comments: moved above {range}, to review");
                }
                CommentsMovedTo::EndOfFile => {
                    text.push_str("    comments: moved to the end of the file, to review\n");
                }
            }
            for comment in &removed.comments {
                let _ = writeln!(text, "      {comment}");
            }
        }
    }
    let _ = writeln!(text, "skipped: {}", response.skipped.len());
    for skipped in &response.skipped {
        match skipped {
            RangeNotFound::NotFound { range, .. } => {
                let _ = writeln!(text, "  - kind: not_found\n    range: {range}");
            }
            RangeNotFound::Overlap { range, entries, .. } => {
                let entries: Vec<String> = entries
                    .iter()
                    .map(|entry| format!("{} at line {}", entry.range, entry.line))
                    .collect();
                let _ = writeln!(
                    text,
                    "  - kind: overlap\n    range: {range}\n    entries: {}",
                    entries.join(", ")
                );
            }
        }
    }
    text
}

#[cfg(test)]
mod tests;
