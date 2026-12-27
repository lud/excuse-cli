use crate::explain::ExplainResponse;

pub fn render_explain(response: &ExplainResponse) -> String {
    match response {
        ExplainResponse::Error(explanation) => format!("{}\n", explanation.explanation),
        ExplainResponse::Problem(explanation) => format!("{}\n", explanation.explanation),
        ExplainResponse::Kinds(list) => list
            .kinds
            .iter()
            .map(|kind| format!("{} {kind}\n", list.command))
            .collect(),
        ExplainResponse::All(all) => {
            let mut text: String = all.errors.iter().map(|code| format!("{code}\n")).collect();
            let commands = [
                ("check", &all.problems.check),
                ("add", &all.problems.add),
                ("rm", &all.problems.rm),
                ("relocate", &all.problems.relocate),
                ("move", &all.problems.r#move),
                ("rehash", &all.problems.rehash),
            ];
            for (command, kinds) in commands {
                for kind in kinds {
                    text.push_str(&format!("{command} {kind}\n"));
                }
            }
            text
        }
    }
}

#[cfg(test)]
mod tests;
