//! Review hints for a port. A newly selected profile may pass every byte
//! check despite dropping part of the old profile, including optional sites.
use crate::audit::Report;
use anyhow::{Context, Result};
use regex::bytes::Regex;
use serde::Serialize;
use std::{collections::BTreeMap, fs, path::Path};

type Targets = BTreeMap<String, &'static str>;
type Counts = BTreeMap<String, usize>;
type Changes = BTreeMap<String, [usize; 2]>;

#[derive(Serialize)]
pub(super) struct Review {
    compared_with: Option<&'static str>,
    pub missing_targets: Option<Targets>,
    added_targets: Option<Targets>,
    pub script_changes: BTreeMap<String, Changes>,
}

// Candidate discovery may find more than one profile. Report their union
// for triage only. Once a bundle is selected compare only that bundle.
fn targets(report: &Report) -> Targets {
    let mut result = Targets::new();
    for target in &report.targets {
        let kind = result.entry(target.name.clone()).or_insert("optional");
        if target.required {
            *kind = "required";
        }
    }
    result
}

fn absent(from: Targets, other: &Targets) -> Targets {
    from.into_iter()
        .filter(|(k, _)| !other.contains_key(k))
        .collect()
}

fn scan(pattern: &Regex, root: &Path, path: &str) -> Result<Counts> {
    let bytes = fs::read(root.join(path)).with_context(|| format!("review script {path}"))?;
    let mut counts = Counts::new();
    // Lexical hints, including examples in comments. Never execute scripts or
    // save source lines, file payloads, or event arguments in the report.
    for hit in pattern.captures_iter(&bytes) {
        let key = if let Some(event) = hit.get(1) {
            format!("subscribe:{}", String::from_utf8_lossy(event.as_bytes()))
        } else {
            String::from_utf8_lossy(&hit[2]).into_owned()
        };
        *counts.entry(key).or_default() += 1;
    }
    Ok(counts)
}

fn delta(before: Counts, mut after: Counts) -> Changes {
    let mut changed = Changes::new();
    for (key, old) in before {
        let new = after.remove(&key).unwrap_or_default();
        if old != new {
            changed.insert(key, [old, new]);
        }
    }
    changed.extend(after.into_iter().map(|(key, n)| (key, [0, n])));
    changed
}

pub(super) fn collect(
    baseline: &Report,
    old: &Path,
    new: &Path,
    selected: Option<&Report>,
    candidate: Option<&Report>,
) -> Result<Review> {
    let comparison = selected
        .map(|r| ("selected", r))
        .or_else(|| candidate.map(|r| ("candidate", r)));
    let previous = targets(baseline);
    let next = comparison.map(|(_, report)| targets(report));
    let added_targets = next.as_ref().map(|n| absent(n.clone(), &previous));
    let missing_targets = next.as_ref().map(|n| absent(previous, n));
    let pattern = Regex::new(
        r#"(?-u)\bsubscribeToEvent\s*\(\s*["']([a-zA-Z0-9_:. -]{1,128})["']|\b(make[A-Za-z0-9_]+Cmd)\s*\("#,
    )?;
    let mut script_changes = BTreeMap::new();
    for (paths, removed, added) in [
        (&baseline.scripts.added, false, true),
        (&baseline.scripts.removed, true, false),
        (&baseline.scripts.changed, false, false),
    ] {
        for path in paths {
            let suffix = path.to_ascii_lowercase();
            if !suffix.ends_with(".tl") && !suffix.ends_with(".lua") {
                continue;
            }
            let before = if added {
                Counts::new()
            } else {
                scan(&pattern, old, path)?
            };
            let after = if removed {
                Counts::new()
            } else {
                scan(&pattern, new, path)?
            };
            let changes = delta(before, after);
            if !changes.is_empty() {
                script_changes.insert(path.clone(), changes);
            }
        }
    }
    Ok(Review {
        compared_with: comparison.map(|(kind, _)| kind),
        missing_targets,
        added_targets,
        script_changes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn report_only_count_changes_in_either_direction() {
        let before = Counts::from([("a".into(), 1), ("b".into(), 3), ("c".into(), 2)]);
        let after = Counts::from([("a".into(), 1), ("b".into(), 2), ("d".into(), 1)]);
        assert_eq!(
            delta(before, after),
            Changes::from([
                ("b".into(), [3, 2]),
                ("c".into(), [2, 0]),
                ("d".into(), [0, 1])
            ])
        );
    }
}
