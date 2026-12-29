//! Changes in the bundled lists' scriptlet use require an explicit coverage review.
//!
//! Fork: counts scriptlet rules only. Upstream also counts the cosmetic rules
//! it refuses and the calls per lab site, which need its procedural cosmetics
//! and its `scripts/blocker-lab/sites.txt`; this version has neither.
use crate::scriptlets::{classify, Kind};
use std::collections::BTreeMap;
use std::io::Read;

#[test]
fn seed_coverage() {
    let mut counts = BTreeMap::<String, usize>::new();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/blocker-seed/v1");
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|ext| ext != "gz") {
            continue;
        }
        let mut source = String::new();
        flate2::read::GzDecoder::new(std::fs::File::open(path).unwrap())
            .read_to_string(&mut source)
            .unwrap();
        for line in source
            .lines()
            .map(str::trim)
            .filter(|s| !s.starts_with(['!', '[']))
        {
            if !crate::compiler::looks_like_cosmetic_rule(line) {
                continue;
            }
            let Some((_, tail)) = line.split_once('#') else {
                continue;
            };
            let Some((_, body)) = tail.split_once('#') else {
                continue;
            };
            let status = match classify(line) {
                Kind::None => continue,
                Kind::Unsupported => "unsupported",
                Kind::Rule { unknown: true, .. } => "unknown",
                Kind::Rule {
                    substituted: true, ..
                } => "substituted",
                Kind::Rule { .. } => "admitted",
            };
            let name = body
                .strip_prefix("+js(")
                .unwrap_or("")
                .split([',', ')'])
                .next()
                .unwrap()
                .trim();
            *counts.entry(format!("{status} {name}")).or_default() += 1;
        }
    }
    let mut report = String::new();
    for (name, count) in counts {
        report += &format!("{count} {name}\n");
    }
    assert_eq!(
        report,
        include_str!("coverage.txt"),
        "Review changes against the seed before updating coverage.txt.\n{report}"
    );
}
