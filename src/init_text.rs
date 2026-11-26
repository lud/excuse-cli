use crate::init::InitResponse;

pub fn render_init(response: &InitResponse) -> String {
    format!(
        "status: ok\nexcuse_file: {}\nformat: {}\nreport: {}\n",
        response.excuse_file, response.format, response.report
    )
}

#[cfg(test)]
mod tests;
