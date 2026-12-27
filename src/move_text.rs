use std::fmt::Write;

use crate::move_entry::MoveResponse;

pub fn render_move(response: &MoveResponse) -> String {
    let mut text = format!(
        "status: ok\nexcuse_file: {}\nmoved: {}\n",
        response.excuse_file,
        response.moved.len()
    );
    for moved in &response.moved {
        let _ = writeln!(
            text,
            "  - entry: {}\n    line: {}\n    reason: {}\n    previous_range: {}",
            moved.entry.range, moved.entry.line, moved.entry.reason, moved.previous_range
        );
        if moved.previous_hash != moved.entry.hash {
            text.push_str("    code: changed, check that the reason still holds\n");
        }
    }
    text
}
