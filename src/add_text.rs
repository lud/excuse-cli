use std::fmt::Write;

use crate::add::AddResponse;

pub fn render_add(response: &AddResponse) -> String {
    let mut text = format!(
        "status: ok\nexcuse_file: {}\nadded: {}\n",
        response.excuse_file,
        response.added.len()
    );
    for entry in &response.added {
        let _ = writeln!(
            text,
            "  - range: {}\n    reason: {}",
            entry.range, entry.reason
        );
    }
    text
}

#[cfg(test)]
mod tests;
