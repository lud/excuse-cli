pub const OK: i32 = 0;
pub const PROBLEMS_FOUND: i32 = 1;
pub const CANNOT_RUN: i32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Ok,
    ProblemsFound,
}

impl Status {
    pub fn exit_code(self) -> i32 {
        match self {
            Status::Ok => OK,
            Status::ProblemsFound => PROBLEMS_FOUND,
        }
    }
}

#[cfg(test)]
mod tests;
