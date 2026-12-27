use super::*;
use crate::exit_codes::Status;
use crate::explain::{
    ErrorExplanation, ExplainAll, ExplainKinds, ProblemExplanation, ProblemKinds,
};

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

#[test]
fn an_error_is_its_text_and_a_newline() {
    let response = ExplainResponse::Error(ErrorExplanation {
        status: Status::Ok,
        code: "report_empty".to_string(),
        explanation: "The report has no line. Generate it again.".to_string(),
    });
    assert_eq!(
        render_explain(&response),
        "The report has no line. Generate it again.\n"
    );
}

#[test]
fn a_problem_is_its_text_and_a_newline() {
    let response = ExplainResponse::Problem(ProblemExplanation {
        status: Status::Ok,
        command: "check".to_string(),
        kind: "stale".to_string(),
        explanation: "The code changed, use `excuse rehash`.".to_string(),
    });
    assert_eq!(
        render_explain(&response),
        "The code changed, use `excuse rehash`.\n"
    );
}

#[test]
fn a_text_on_several_lines_is_printed_as_it_is() {
    let response = ExplainResponse::Error(ErrorExplanation {
        status: Status::Ok,
        code: "report_empty".to_string(),
        explanation: "First line\nsecond line".to_string(),
    });
    assert_eq!(render_explain(&response), "First line\nsecond line\n");
}

#[test]
fn the_kinds_of_a_command_with_the_arguments_that_explain_them() {
    let response = ExplainResponse::Kinds(ExplainKinds {
        status: Status::Ok,
        command: "rm".to_string(),
        kinds: strings(&["not_found", "overlap"]),
    });
    assert_eq!(render_explain(&response), "rm not_found\nrm overlap\n");
}

#[test]
fn everything_errors_first_then_problems_by_command() {
    let response = ExplainResponse::All(ExplainAll {
        status: Status::Ok,
        errors: strings(&["add_refused", "report_empty"]),
        problems: ProblemKinds {
            check: strings(&["stale", "uncovered"]),
            add: strings(&["blank"]),
            rm: strings(&["not_found"]),
            relocate: strings(&["no_match"]),
            r#move: strings(&["blank", "not_found"]),
            rehash: strings(&["missing_file", "not_found"]),
        },
    });
    assert_eq!(
        render_explain(&response),
        "add_refused\n\
         report_empty\n\
         check stale\n\
         check uncovered\n\
         add blank\n\
         rm not_found\n\
         relocate no_match\n\
         move blank\n\
         move not_found\n\
         rehash missing_file\n\
         rehash not_found\n"
    );
}

#[test]
fn the_list_of_everything_from_the_core() {
    let response = crate::explain::explain(&crate::explain::ExplainRequest::All).expect("the list");
    let text = render_explain(&response);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 30 + 9 + 9 + 2 + 4 + 7 + 6);
    assert_eq!(lines[0], "add_refused");
    assert_eq!(lines[29], "source_unreadable");
    assert_eq!(lines[30], "check excused_covered");
    assert_eq!(lines[lines.len() - 1], "rehash past_end_of_file");
    assert!(text.ends_with('\n') && !text.ends_with("\n\n"));
}
