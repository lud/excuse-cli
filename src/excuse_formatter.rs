static COLON: &'static str = ":";
static DASH: &'static str = "-";
static BACKSLASH: &'static str = "\\";

pub(crate) fn format_path(path: &str, range: (u32, u32)) -> String {
    println!("path: {:?}", path);
    println!("needs_quotes(path): {:?}", needs_quotes(path));
    let new_path = if needs_quotes(path) {
        escape_and_quote(path)
    } else {
        path.to_string()
    };

    (new_path + &COLON) + &format_range(range)
}

fn format_range((a, b): (u32, u32)) -> String {
    if a == b {
        a.to_string()
    } else {
        a.to_string() + &DASH + &b.to_string()
    }
}

fn needs_quotes(path: &str) -> bool {
    path.chars().any(char_needs_quoting)
}

fn char_needs_quoting(c: char) -> bool {
    match c {
        ':' => true,
        ' ' => true,
        '#' => true,
        _ => c.is_ascii_control() || char_needs_escape(c) || c.is_whitespace(),
    }
}

fn char_needs_escape(c: char) -> bool {
    escape_char(c).is_some()
}

fn escape_char(c: char) -> Option<&'static str> {
    match c {
        '\\' => Some(r#"\\"#),
        '"' => Some(r#"\""#),
        '\t' => Some(r#"\t"#),
        '\u{8}' => Some(r#"\b"#),
        '\u{c}' => Some(r#"\f"#),
        '\n' => Some(r#"\n"#),
        '\r' => Some(r#"\r"#),
        _ => None,
    }
}

fn escape_and_quote(path: &str) -> String {
    let mut new_path: String = "\"".to_string();
    for c in path.chars() {
        let escaped = escape_char(c);

        if (escaped.is_some()) {
            new_path.push_str(escaped.unwrap());
            continue;
        }

        if c.is_ascii_control() {
            new_path.push_str(&format!("\\u{:04X}", c as u32));
            continue;
        }

        new_path.push(c);
    }
    new_path.push('"');
    return new_path;
}

#[cfg(test)]
mod tests;
