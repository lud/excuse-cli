use crate::init::InitResponse;

pub fn render_init(response: &InitResponse) -> String {
    let mut text = format!(
        "status: ok\nexcuse_file: {}\nformat: {}\nreport: {}\n",
        response.excuse_file, response.format, response.report
    );
    if let Some(command) = &response.coverage_command {
        text.push_str(&format!("coverage_command: {command}\n"));
    }
    text
}

#[cfg(test)]
mod tests;
