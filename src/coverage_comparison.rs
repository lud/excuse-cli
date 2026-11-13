use std::collections::{BTreeMap, BTreeSet};

use crate::coverage_model::{Coverage, LineState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ExcusedRange {
    pub(crate) entry: usize,
    pub(crate) path: String,
    pub(crate) range: (u32, u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CoverageProblem {
    Uncovered { path: String, range: (u32, u32) },
    ExcusedCovered { entry: usize, covered: Vec<u32> },
    NothingToExcuse { entry: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Comparison {
    pub(crate) problems: Vec<CoverageProblem>,
    pub(crate) covered: usize,
    pub(crate) excused: usize,
    pub(crate) unexcused: usize,
}

pub(crate) fn compare(coverage: &Coverage, excused: &[ExcusedRange]) -> Comparison {
    let mut entries_by_path: BTreeMap<&str, Vec<&ExcusedRange>> = BTreeMap::new();
    for range in excused {
        entries_by_path.entry(&range.path).or_default().push(range);
    }
    let paths: BTreeSet<&str> = coverage
        .files()
        .into_iter()
        .chain(entries_by_path.keys().copied())
        .collect();

    let mut comparison = Comparison {
        problems: Vec::new(),
        covered: 0,
        excused: 0,
        unexcused: 0,
    };
    for path in paths {
        let entries = entries_by_path.get(path).map(Vec::as_slice).unwrap_or(&[]);
        compare_file(
            path,
            &coverage.instrumented_lines(path),
            entries,
            &mut comparison,
        );
    }
    comparison
}

fn merge_ranges(entries: &[&ExcusedRange]) -> Vec<(u32, u32)> {
    let mut ranges: Vec<(u32, u32)> = entries.iter().map(|entry| entry.range).collect();
    ranges.sort_unstable();
    let mut merged: Vec<(u32, u32)> = Vec::new();
    for (start, end) in ranges {
        match merged.last_mut() {
            Some(last) if start <= last.1 => last.1 = last.1.max(end),
            _ => merged.push((start, end)),
        }
    }
    merged
}

fn compare_file(
    path: &str,
    instrumented: &[(u32, LineState)],
    entries: &[&ExcusedRange],
    comparison: &mut Comparison,
) {
    let merged = merge_ranges(entries);
    let mut found: Vec<(u32, usize, CoverageProblem)> = Vec::new();
    let mut block: Option<(u32, u32)> = None;

    for &(line, state) in instrumented {
        if state == LineState::Covered {
            comparison.covered += 1;
            if let Some((start, end)) = block.take() {
                found.push((start, 0, uncovered(path, start, end)));
            }
            continue;
        }
        let next = merged.partition_point(|&(_, end)| end < line);
        if next < merged.len() && merged[next].0 <= line {
            comparison.excused += 1;
            if let Some((start, end)) = block.take() {
                found.push((start, 0, uncovered(path, start, end)));
            }
            continue;
        }
        comparison.unexcused += 1;
        block = match block {
            Some((start, end)) if next == 0 || merged[next - 1].1 <= end => Some((start, line)),
            Some((start, end)) => {
                found.push((start, 0, uncovered(path, start, end)));
                Some((line, line))
            }
            None => Some((line, line)),
        };
    }
    if let Some((start, end)) = block {
        found.push((start, 0, uncovered(path, start, end)));
    }

    let lines: Vec<u32> = instrumented.iter().map(|&(line, _)| line).collect();
    let covered_lines: Vec<u32> = instrumented
        .iter()
        .filter(|&&(_, state)| state == LineState::Covered)
        .map(|&(line, _)| line)
        .collect();
    for entry in entries {
        let (start, end) = entry.range;
        let covered = lines_in(&covered_lines, start, end);
        if !covered.is_empty() {
            found.push((
                start,
                1 + entry.entry,
                CoverageProblem::ExcusedCovered {
                    entry: entry.entry,
                    covered: covered.to_vec(),
                },
            ));
        } else if lines_in(&lines, start, end).is_empty() {
            found.push((
                start,
                1 + entry.entry,
                CoverageProblem::NothingToExcuse { entry: entry.entry },
            ));
        }
    }

    found.sort_by_key(|&(line, order, _)| (line, order));
    comparison
        .problems
        .extend(found.into_iter().map(|(_, _, problem)| problem));
}

fn lines_in(sorted: &[u32], start: u32, end: u32) -> &[u32] {
    let from = sorted.partition_point(|&line| line < start);
    let to = sorted.partition_point(|&line| line <= end);
    &sorted[from..to.max(from)]
}

fn uncovered(path: &str, start: u32, end: u32) -> CoverageProblem {
    CoverageProblem::Uncovered {
        path: path.to_string(),
        range: (start, end),
    }
}

#[cfg(test)]
mod tests;
