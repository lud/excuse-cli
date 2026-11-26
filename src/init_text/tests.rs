use super::*;
use crate::exit_codes::Status;

fn response(excuse_file: &str, report: &str) -> InitResponse {
    InitResponse {
        status: Status::Ok,
        excuse_file: excuse_file.to_string(),
        format: "lcov".to_string(),
        report: report.to_string(),
    }
}

#[test]
fn follows_the_structure_of_the_json() {
    assert_eq!(
        render_init(&response("test-excuses.txt", "cover/lcov.info")),
        "status: ok\nexcuse_file: test-excuses.txt\nformat: lcov\nreport: cover/lcov.info\n"
    );
}

#[test]
fn paths_are_written_as_in_the_response() {
    assert_eq!(
        render_init(&response("../my excuses.txt", "../cover/lcöv.info")),
        "status: ok\nexcuse_file: ../my excuses.txt\nformat: lcov\nreport: ../cover/lcöv.info\n"
    );
    assert_eq!(
        render_init(&response("test-excuses.txt", ".")),
        "status: ok\nexcuse_file: test-excuses.txt\nformat: lcov\nreport: .\n"
    );
}
