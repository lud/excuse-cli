use super::*;

#[test]
fn exit_code_values() {
    assert_eq!(OK, 0);
    assert_eq!(PROBLEMS_FOUND, 1);
    assert_eq!(CANNOT_RUN, 2);
}

#[test]
fn status_gives_its_exit_code() {
    assert_eq!(Status::Ok.exit_code(), OK);
    assert_eq!(Status::ProblemsFound.exit_code(), PROBLEMS_FOUND);
}
