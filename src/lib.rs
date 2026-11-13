pub mod coverage_comparison;
pub mod coverage_format;
pub mod coverage_lcov;
pub mod coverage_model;
pub mod entry_checks;
pub mod excuse_document;
pub mod excuse_entry;
pub mod excuse_formatter;
pub mod excuse_frontmatter;
pub mod excuse_hasher;
pub mod excuse_parser;
pub mod paths;

#[cfg(test)]
mod test_support;

// Calls items that no production code uses yet, to silence dead-code warnings.
// Remove each call once production code uses the item, and the function once empty.
pub fn use_unused_functions() {
    if let Ok(document) = excuse_document::parse_document(b"+++\nversion = 1\n+++\n") {
        let _ = excuse_document::format_document(&document);
    }
    let lines = excuse_hasher::from_bytes(b"a");
    let _ = lines.hash_range((1, 1));
    let mut coverage = coverage_model::Coverage::new();
    let _ = coverage.record("a", 1, true);
    let _ = coverage.line_state("a", 1);
    let _ = coverage.is_empty();
    let excused = coverage_comparison::ExcusedRange {
        entry: 0,
        path: String::new(),
        range: (1, 1),
    };
    let comparison = coverage_comparison::compare(&coverage, &[excused]);
    let _ = (comparison.covered, comparison.excused, comparison.unexcused);
    for problem in comparison.problems {
        match problem {
            coverage_comparison::CoverageProblem::Uncovered { path, range } => {
                let _ = (path, range);
            }
            coverage_comparison::CoverageProblem::ExcusedCovered { entry, covered } => {
                let _ = (entry, covered);
            }
            coverage_comparison::CoverageProblem::NothingToExcuse { entry } => {
                let _ = entry;
            }
        }
    }
    if let Ok(files) = coverage_lcov::parse_lcov(b"") {
        for file in files {
            let _ = (file.path, file.lines);
        }
    }
    let resolved = paths::resolve("/", paths::EXCUSE_FILE_NAME);
    let _ = paths::relative("/", &resolved);
    let _ = paths::is_inside("/", &resolved);
    let _ = paths::find_excuse_file(paths::parent_dir(&resolved));
    if let Ok(checks) = entry_checks::check_entries("/", &[]) {
        let _ = (checks.paths, checks.sound);
        for problem in checks.problems {
            match problem {
                entry_checks::EntryProblem::OutsideRoot { entry }
                | entry_checks::EntryProblem::MissingFile { entry }
                | entry_checks::EntryProblem::NotAFile { entry }
                | entry_checks::EntryProblem::Stale { entry } => {
                    let _ = entry;
                }
                entry_checks::EntryProblem::PastEndOfFile { entry, file_lines } => {
                    let _ = (entry, file_lines);
                }
                entry_checks::EntryProblem::Overlap { first, second } => {
                    let _ = (first, second);
                }
            }
        }
    }
}
