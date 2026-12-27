use super::*;

// The error codes of the Errors section of `003.spec.cli-commands`, and those of the Claude Code
// hook, in alphabetical order.
const ERRORS: [&str; 30] = [
    "add_refused",
    "coverage_command_failed",
    "coverage_command_not_configured",
    "coverage_report_not_updated",
    "current_dir_unavailable",
    "excuse_file_exists",
    "excuse_file_invalid",
    "excuse_file_missing",
    "excuse_file_not_a_file",
    "excuse_file_not_found",
    "excuse_file_unreadable",
    "excuse_file_unwritable",
    "git_baseline_unusable",
    "git_unavailable",
    "hook_input_invalid",
    "hook_state_unusable",
    "invalid_arguments",
    "move_refused",
    "not_a_git_repository",
    "rehash_refused",
    "report_empty",
    "report_invalid",
    "report_line_zero",
    "report_not_configured",
    "report_not_found",
    "report_source_not_found",
    "report_source_unreadable",
    "report_unreadable",
    "rm_refused",
    "source_unreadable",
];

const CHECK: [&str; 9] = [
    "excused_covered",
    "missing_file",
    "not_a_file",
    "nothing_to_excuse",
    "outside_root",
    "overlap",
    "past_end_of_file",
    "stale",
    "uncovered",
];

const ADD: [&str; 9] = [
    "blank",
    "covered",
    "missing_file",
    "not_a_file",
    "nothing_to_excuse",
    "outside_root",
    "overlap",
    "overlap_in_request",
    "past_end_of_file",
];

const RM: [&str; 2] = ["not_found", "overlap"];

const RELOCATE: [&str; 4] = ["no_match", "overlap", "repeated_match", "several_matches"];

const MOVE: [&str; 7] = [
    "blank",
    "missing_file",
    "not_a_file",
    "not_found",
    "outside_root",
    "overlap",
    "past_end_of_file",
];

const REHASH: [&str; 6] = [
    "missing_file",
    "not_a_file",
    "not_found",
    "outside_root",
    "overlap",
    "past_end_of_file",
];

fn commands() -> [(&'static str, &'static [&'static str]); 6] {
    [
        ("check", &CHECK),
        ("add", &ADD),
        ("rm", &RM),
        ("relocate", &RELOCATE),
        ("move", &MOVE),
        ("rehash", &REHASH),
    ]
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(ToString::to_string).collect()
}

fn name(name: &str) -> ExplainRequest {
    ExplainRequest::Name(name.to_string())
}

fn problem(command: &str, kind: &str) -> ExplainRequest {
    ExplainRequest::Problem {
        command: command.to_string(),
        kind: kind.to_string(),
    }
}

fn explained(request: &ExplainRequest) -> ExplainResponse {
    explain(request).unwrap_or_else(|error| panic!("{request:?}: {error}"))
}

fn error_text(code: &str) -> String {
    match explained(&name(code)) {
        ExplainResponse::Error(explanation) => explanation.explanation,
        other => panic!("{code}: expected an error explanation, got {other:?}"),
    }
}

fn problem_text(command: &str, kind: &str) -> String {
    match explained(&problem(command, kind)) {
        ExplainResponse::Problem(explanation) => explanation.explanation,
        other => panic!("{command} {kind}: expected a problem explanation, got {other:?}"),
    }
}

fn invalid_arguments(request: &ExplainRequest) -> String {
    match explain(request) {
        Err(Error::InvalidArguments { message }) => message,
        other => panic!("{request:?}: expected invalid_arguments, got {other:?}"),
    }
}

// Checks that the keys appear in this order in the encoded response.
fn assert_key_order(response: &ExplainResponse, keys: &[&str]) {
    let text = serde_json::to_string(response).expect("serializable");
    let positions: Vec<usize> = keys
        .iter()
        .map(|key| {
            text.find(&format!("\"{key}\":"))
                .unwrap_or_else(|| panic!("no key {key} in {text}"))
        })
        .collect();
    assert!(positions.is_sorted(), "{keys:?} in {text}");
}

fn without_final_newline(text: &str) -> &str {
    text.strip_suffix('\n')
        .expect("the file ends with a newline")
}

mod everything {
    use super::*;

    #[test]
    fn lists_every_error_and_every_kind_of_problem() {
        assert_eq!(
            explained(&ExplainRequest::All),
            ExplainResponse::All(ExplainAll {
                status: Status::Ok,
                errors: strings(&ERRORS),
                problems: ProblemKinds {
                    check: strings(&CHECK),
                    add: strings(&ADD),
                    rm: strings(&RM),
                    relocate: strings(&RELOCATE),
                    r#move: strings(&MOVE),
                    rehash: strings(&REHASH),
                },
            })
        );
    }

    #[test]
    fn json_shape() {
        let response = explained(&ExplainRequest::All);
        let value = serde_json::to_value(&response).expect("serializable");
        assert_eq!(value["status"], "ok");
        assert_eq!(value["errors"][0], "add_refused");
        assert_eq!(value["problems"]["check"][0], "excused_covered");
        assert_eq!(value["problems"]["move"][0], "blank");
        assert_key_order(
            &response,
            &[
                "status", "errors", "problems", "check", "add", "rm", "relocate", "move", "rehash",
            ],
        );
    }

    #[test]
    fn every_error_has_a_paragraph() {
        for code in ERRORS {
            let text = error_text(code);
            assert!(!text.trim().is_empty(), "{code}");
            assert_eq!(text, text.trim(), "{code}: surrounding whitespace");
            assert!(!text.contains("\n\n"), "{code}: more than one paragraph");
        }
    }

    #[test]
    fn every_kind_of_problem_has_a_paragraph() {
        for (command, kinds) in commands() {
            for kind in kinds {
                let text = problem_text(command, kind);
                assert!(!text.trim().is_empty(), "{command} {kind}");
                assert_eq!(
                    text,
                    text.trim(),
                    "{command} {kind}: surrounding whitespace"
                );
                assert!(
                    !text.contains("\n\n"),
                    "{command} {kind}: more than one paragraph"
                );
            }
        }
    }

    #[test]
    fn a_kind_found_in_several_commands_is_explained_for_each() {
        let overlaps: Vec<String> = commands()
            .iter()
            .map(|(command, _)| problem_text(command, "overlap"))
            .collect();
        for (index, text) in overlaps.iter().enumerate() {
            for other in &overlaps[index + 1..] {
                assert_ne!(text, other);
            }
        }
        assert_ne!(
            problem_text("check", "missing_file"),
            problem_text("add", "missing_file")
        );
    }
}

mod errors {
    use super::*;

    #[test]
    fn explains_an_error_with_the_text_of_its_file() {
        assert_eq!(
            explained(&name("report_not_configured")),
            ExplainResponse::Error(ErrorExplanation {
                status: Status::Ok,
                code: "report_not_configured".to_string(),
                explanation: without_final_newline(include_str!("report_not_configured.md"))
                    .to_string(),
            })
        );
        assert_eq!(
            error_text("coverage_command_not_configured"),
            without_final_newline(include_str!("coverage_command_not_configured.md"))
        );
    }

    #[test]
    fn invalid_excuse_file_describes_the_version_written() {
        let text = without_final_newline(include_str!("excuse_file_invalid.md"));
        assert!(text.contains("`version = 2`"), "{text}");
        assert!(!text.contains("`version = 1`"), "{text}");
        assert!(text.contains("The path can be on a line above"), "{text}");
    }

    #[test]
    fn a_code_shared_by_several_errors() {
        assert_eq!(
            error_text("excuse_file_unreadable"),
            without_final_newline(include_str!("excuse_file_unreadable.md"))
        );
    }

    #[test]
    fn errors_of_the_claude_code_hook() {
        assert_eq!(
            error_text("not_a_git_repository"),
            without_final_newline(include_str!("not_a_git_repository.md"))
        );
        assert_eq!(
            error_text("git_unavailable"),
            without_final_newline(include_str!("git_unavailable.md"))
        );
    }

    #[test]
    fn json_shape() {
        let value = serde_json::to_value(explained(&name("report_empty"))).expect("serializable");
        assert_eq!(
            value,
            serde_json::json!({
                "status": "ok",
                "code": "report_empty",
                "explanation": without_final_newline(include_str!("report_empty.md")),
            })
        );
        assert_key_order(
            &explained(&name("report_empty")),
            &["status", "code", "explanation"],
        );
    }
}

mod kinds_of_a_command {
    use super::*;

    #[test]
    fn lists_the_kinds_of_each_command() {
        for (command, kinds) in commands() {
            assert_eq!(
                explained(&name(command)),
                ExplainResponse::Kinds(ExplainKinds {
                    status: Status::Ok,
                    command: command.to_string(),
                    kinds: strings(kinds),
                }),
                "{command}"
            );
        }
    }

    #[test]
    fn json_shape() {
        let value = serde_json::to_value(explained(&name("rm"))).expect("serializable");
        assert_eq!(
            value,
            serde_json::json!({"status": "ok", "command": "rm", "kinds": ["not_found", "overlap"]})
        );
        assert_key_order(&explained(&name("rm")), &["status", "command", "kinds"]);
    }
}

mod problems {
    use super::*;

    #[test]
    fn explains_a_problem_with_the_text_of_its_file() {
        assert_eq!(
            explained(&problem("check", "stale")),
            ExplainResponse::Problem(ProblemExplanation {
                status: Status::Ok,
                command: "check".to_string(),
                kind: "stale".to_string(),
                explanation: without_final_newline(include_str!("check/stale.md")).to_string(),
            })
        );
        assert_eq!(
            problem_text("add", "overlap_in_request"),
            without_final_newline(include_str!("add/overlap_in_request.md"))
        );
        assert_eq!(
            problem_text("rm", "not_found"),
            without_final_newline(include_str!("rm/not_found.md"))
        );
        assert_eq!(
            problem_text("relocate", "several_matches"),
            without_final_newline(include_str!("relocate/several_matches.md"))
        );
        assert_eq!(
            problem_text("rehash", "past_end_of_file"),
            without_final_newline(include_str!("rehash/past_end_of_file.md"))
        );
    }

    #[test]
    fn json_shape() {
        let value =
            serde_json::to_value(explained(&problem("check", "uncovered"))).expect("serializable");
        assert_eq!(
            value,
            serde_json::json!({
                "status": "ok",
                "command": "check",
                "kind": "uncovered",
                "explanation": without_final_newline(include_str!("check/uncovered.md")),
            })
        );
        assert_key_order(
            &explained(&problem("check", "uncovered")),
            &["status", "command", "kind", "explanation"],
        );
    }
}

mod code_that_is_now_elsewhere {
    use super::*;

    fn assert_moves_with_move(command: &str, kind: &str) {
        let text = problem_text(command, kind);
        assert!(text.contains("excuse move"), "{command} {kind}: {text}");
        assert!(!text.contains("excuse add"), "{command} {kind}: {text}");
    }

    #[test]
    fn relocate_several_matches_names_move_and_git_baseline() {
        assert_moves_with_move("relocate", "several_matches");
        let text = problem_text("relocate", "several_matches");
        assert!(text.contains("--git-baseline"), "{text}");
    }

    #[test]
    fn relocate_overlap_names_move() {
        let text = problem_text("relocate", "overlap");
        assert!(text.contains("excuse move"), "{text}");
    }

    #[test]
    fn the_other_kinds_name_move() {
        assert_moves_with_move("relocate", "no_match");
        for command in ["check", "rehash"] {
            for kind in [
                "missing_file",
                "not_a_file",
                "outside_root",
                "past_end_of_file",
            ] {
                assert_moves_with_move(command, kind);
            }
        }
    }
}

mod unknown_names {
    use super::*;

    #[test]
    fn unknown_error_code_or_command() {
        for unknown in [
            "foo",
            "",
            " ",
            "Check",
            "check ",
            " check",
            "REPORT_EMPTY",
            "report-empty",
            "report_empty ",
            "stale",
            "init",
            "show",
            "hook",
            "explain",
            "help",
            "problem",
        ] {
            assert_eq!(
                invalid_arguments(&name(unknown)),
                format!(
                    "unknown error code or command `{unknown}`, run `excuse explain` for the list"
                ),
                "{unknown:?}"
            );
        }
    }

    #[test]
    fn unknown_problem() {
        for (command, kind) in [
            ("check", "foo"),
            ("check", "Stale"),
            ("check", "stale "),
            ("check", ""),
            ("Check", "stale"),
            ("init", "stale"),
            ("show", "stale"),
            ("report_empty", "stale"),
            ("rm", "stale"),
            ("rm", "missing_file"),
            ("relocate", "stale"),
            ("rehash", "stale"),
            ("add", "uncovered"),
            ("check", "covered"),
            ("check", "not_found"),
            ("check", "check"),
            ("", ""),
        ] {
            assert_eq!(
                invalid_arguments(&problem(command, kind)),
                format!("unknown problem `{command} {kind}`, run `excuse explain` for the list"),
                "{command:?} {kind:?}"
            );
        }
    }
}
