use std::fmt::Write;

use crate::rehash::RehashResponse;

pub fn render_rehash(response: &RehashResponse) -> String {
    let mut text = format!(
        "status: ok\nexcuse_file: {}\nrehashed: {}\n",
        response.excuse_file,
        response.rehashed.len()
    );
    for rehashed in &response.rehashed {
        let _ = writeln!(
            text,
            "  - entry: {}\n    line: {}\n    reason: {}",
            rehashed.entry.range, rehashed.entry.line, rehashed.entry.reason
        );
    }
    let _ = writeln!(text, "unchanged: {}", response.unchanged.len());
    text
}

#[cfg(test)]
mod tests;
