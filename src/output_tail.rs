use std::collections::VecDeque;

const LINES_KEPT: usize = 20;
const BYTES_KEPT: usize = 4096;
// More than BYTES_KEPT, so the decoding of the bytes kept starts where a character may have been
// cut, without reaching the last BYTES_KEPT bytes of the result.
const RAW_KEPT: usize = 2 * BYTES_KEPT;

pub(crate) struct OutputTail {
    lines: VecDeque<KeptLine>,
    left_out: u64,
    empty_lines: u64,
    current: Vec<u8>,
    current_cut: bool,
}

struct KeptLine {
    text: String,
    cut: bool,
}

impl OutputTail {
    pub(crate) fn new() -> Self {
        Self {
            lines: VecDeque::new(),
            left_out: 0,
            empty_lines: 0,
            current: Vec::new(),
            current_cut: false,
        }
    }

    pub(crate) fn push(&mut self, mut bytes: &[u8]) {
        while let Some(newline) = bytes.iter().position(|&byte| byte == b'\n') {
            self.extend_current(&bytes[..newline]);
            self.end_line();
            bytes = &bytes[newline + 1..];
        }
        self.extend_current(bytes);
    }

    pub(crate) fn finish(mut self) -> Option<String> {
        if !self.current.is_empty() {
            self.keep_current();
        }
        if self.lines.is_empty() {
            return None;
        }

        let text = self
            .lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        let mut start = 0;
        if text.len() > BYTES_KEPT {
            start = text.len() - BYTES_KEPT;
            while !text.is_char_boundary(start) {
                start += 1;
            }
            if text[start..].starts_with('\n') {
                start += 1;
            }
        }

        let mut left_out = self.left_out;
        let mut offset = 0;
        for line in &self.lines {
            if line.cut || offset < start {
                left_out += 1;
            }
            offset += line.text.len() + 1;
        }
        let kept = &text[start..];
        Some(if left_out == 0 {
            kept.to_string()
        } else {
            format!("\u{2026} {left_out} earlier lines left out\n{kept}")
        })
    }

    fn extend_current(&mut self, bytes: &[u8]) {
        self.current.extend_from_slice(bytes);
        if self.current.len() > 2 * RAW_KEPT {
            self.current.drain(..self.current.len() - RAW_KEPT);
            self.current_cut = true;
        }
    }

    fn end_line(&mut self) {
        if self.current.last() == Some(&b'\r') {
            self.current.pop();
        }
        if self.current.is_empty() && !self.current_cut {
            self.empty_lines += 1;
        } else {
            self.keep_current();
        }
    }

    fn keep_current(&mut self) {
        for _ in 0..self.empty_lines {
            self.keep(String::new(), false);
        }
        self.empty_lines = 0;

        let raw = std::mem::take(&mut self.current);
        let mut cut = std::mem::take(&mut self.current_cut);
        let mut text = String::from_utf8_lossy(&raw).into_owned();
        if text.len() > BYTES_KEPT {
            let mut start = text.len() - BYTES_KEPT;
            while !text.is_char_boundary(start) {
                start += 1;
            }
            text.drain(..start);
            cut = true;
        }
        self.keep(text, cut);
    }

    fn keep(&mut self, text: String, cut: bool) {
        if self.lines.len() == LINES_KEPT {
            self.lines.pop_front();
            self.left_out += 1;
        }
        self.lines.push_back(KeptLine { text, cut });
    }
}

#[cfg(test)]
mod tests;
