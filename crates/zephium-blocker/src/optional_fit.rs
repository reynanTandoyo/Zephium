//! Fork (T-1235): adds the user's optional lists to the base lists without
//! ever putting the base protection at risk. The compiler refuses a catalog
//! that is too large as a whole, which left a person with no protection at
//! all. Here a line several lists share counts once, and an optional list that
//! still does not fit is left out and named.

use std::collections::HashSet;
use std::hash::{DefaultHasher, Hash, Hasher};

use crate::compiler::looks_like_cosmetic_rule;
use crate::cosmetics::{MAX_POLICY_BYTES, MAX_RULES, MAX_SCOPE_PREDICATES};
use crate::worker::{PolicySource, StaticPolicyCatalog};

/// Kept free below each limit: the counts here are close estimates.
const HEADROOM_PERCENT: usize = 5;
/// Bytes one element-hiding rule takes in the stored policy beside its text.
const STORED_RULE_OVERHEAD: usize = 80;

/// The combined catalog and the optional lists that are not in it.
pub struct OptionalFit {
    /// The base lists and every optional list that fits beside them.
    pub catalog: StaticPolicyCatalog,
    /// Identifiers of the optional lists that did not fit.
    pub left_out: Vec<String>,
}

#[derive(Clone, Copy, Default)]
struct Load {
    rules: usize,
    lines: usize,
    hides: usize,
    domains: usize,
    stored: usize,
}

impl Load {
    fn add(&mut self, line: &str) {
        self.lines += 1;
        let rule = line.trim();
        if rule.is_empty() || rule.starts_with(['!', '[']) {
            return;
        }
        self.rules += 1;
        if looks_like_cosmetic_rule(rule) {
            self.stored += rule.len() + STORED_RULE_OVERHEAD;
            if !rule.contains("+js(") {
                self.hides += 1;
                self.domains += rule
                    .split('#')
                    .next()
                    .filter(|scope| !scope.is_empty())
                    .map_or(0, |scope| scope.split(',').count());
            }
        }
    }

    fn plus(self, other: Self) -> Self {
        Self {
            rules: self.rules + other.rules,
            lines: self.lines + other.lines,
            hides: self.hides + other.hides,
            domains: self.domains + other.domains,
            stored: self.stored + other.stored,
        }
    }

    fn fits(self) -> bool {
        let limits = crate::CompileLimits::default();
        let below = |value: usize, limit: usize| value <= limit / 100 * (100 - HEADROOM_PERCENT);
        below(self.rules, limits.max_rules())
            && below(self.lines, limits.max_physical_lines())
            && below(self.hides, MAX_RULES)
            && below(self.domains, MAX_SCOPE_PREDICATES)
            && below(self.stored, MAX_POLICY_BYTES)
    }
}

fn fingerprint(line: &str) -> u64 {
    let mut hasher = DefaultHasher::new();
    line.hash(&mut hasher);
    hasher.finish()
}

/// Walks a list, telling which lines may be compared with other lists. A line
/// under a condition (`!#if`) may not apply here, and one that continues on
/// the next line is only a part of a rule; both always stay.
fn walk<'a>(text: &'a str, mut each: impl FnMut(&'a str, bool)) {
    let mut depth = 0_usize;
    let mut continued = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("!#if") {
            depth += 1;
        } else if trimmed.starts_with("!#endif") {
            depth = depth.saturating_sub(1);
        }
        let continues = trimmed.ends_with('\\');
        let alone = depth == 0 && !continued && !continues;
        each(
            line,
            alone && !trimmed.is_empty() && !trimmed.starts_with(['!', '[']),
        );
        continued = continues;
    }
}

/// Combines `base` with as many of `extra` as fit, the smaller lists first, so
/// one very large list never costs the others their place.
pub fn fit_optional_sources(base: &StaticPolicyCatalog, extra: Vec<PolicySource>) -> OptionalFit {
    let mut seen = HashSet::new();
    let mut load = Load::default();
    for source in base.sources() {
        walk(source.text(), |line, comparable| {
            load.add(line);
            if comparable {
                seen.insert(fingerprint(line.trim()));
            }
        });
    }
    let mut extra: Vec<_> = extra.into_iter().enumerate().collect();
    extra.sort_by_key(|(_, source)| source.byte_len());
    let mut taken = Vec::new();
    let mut left_out = Vec::new();
    for (place, source) in extra {
        let mut text = String::with_capacity(source.byte_len());
        let mut own = Load::default();
        let mut fresh = HashSet::new();
        walk(source.text(), |line, comparable| {
            if comparable {
                let mark = fingerprint(line.trim());
                if seen.contains(&mark) || !fresh.insert(mark) {
                    return;
                }
            }
            own.add(line);
            text.push_str(line);
            text.push('\n');
        });
        let id = source.id().to_owned();
        if own.rules == 0 {
            // Every rule is already in another list: nothing is missing.
            continue;
        }
        let together = load.plus(own);
        if together.fits() {
            load = together;
            seen.extend(fresh);
            taken.push((place, source.with_text(text)));
        } else {
            left_out.push(id);
        }
    }
    taken.sort_by_key(|(place, _)| *place);
    let taken: Vec<_> = taken.into_iter().map(|(_, source)| source).collect();
    let names: Vec<_> = taken.iter().map(|source| source.id().to_owned()).collect();
    match base.with_extra_sources(taken) {
        Ok(catalog) => OptionalFit { catalog, left_out },
        Err(_) => {
            left_out.extend(names);
            OptionalFit {
                catalog: base.clone(),
                left_out,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{SourceFormat, SourceId};

    fn source(id: &str, text: String) -> PolicySource {
        PolicySource::new(
            SourceId::new(id).unwrap(),
            SourceFormat::Standard,
            text.into(),
        )
    }

    fn base(text: &str) -> StaticPolicyCatalog {
        StaticPolicyCatalog::new(vec![source("base", text.to_owned())]).unwrap()
    }

    fn texts(catalog: &StaticPolicyCatalog) -> Vec<String> {
        catalog
            .sources()
            .iter()
            .map(|source| source.text().to_owned())
            .collect()
    }

    #[test]
    fn a_rule_of_several_lists_counts_once() {
        let fit = fit_optional_sources(
            &base("||ads.example^\n##.ad\n"),
            vec![
                source(
                    "large",
                    "! note\n##.ad\n##.cookie\n##.social\n##.more\n".into(),
                ),
                source("small", "##.cookie\n##.cookie\n".into()),
                source("same", "##.ad".into()),
            ],
        );
        assert!(fit.left_out.is_empty());
        assert_eq!(
            texts(&fit.catalog)[1..],
            ["! note\n##.social\n##.more\n", "##.cookie\n"]
        );
    }

    #[test]
    fn conditions_and_continued_rules_stay_whole() {
        let text = "!#if env_mobile\n##.ad\n!#else\n##.wide\n!#endif\na.example,\\\n##.ad\n";
        let fit = fit_optional_sources(
            &base("##.ad\n##.wide\n"),
            vec![source("extra", text.into())],
        );
        assert_eq!(texts(&fit.catalog)[1], text);
        // What stands under a condition does not make another list's rule redundant.
        let fit = fit_optional_sources(
            &base("!#if env_mobile\n##.ad\n!#endif\n"),
            vec![source("extra", "##.ad\n".into())],
        );
        assert_eq!(texts(&fit.catalog)[1], "##.ad\n");
    }

    #[test]
    fn a_list_that_is_too_large_is_left_out_and_the_rest_stays() {
        let many = |prefix: &str, count: usize| {
            (0..count)
                .map(|n| format!("##.{prefix}{n}\n"))
                .collect::<String>()
        };
        let fit = fit_optional_sources(
            &base("||ads.example^\n"),
            vec![
                source("huge", many("h", MAX_RULES)),
                source("good", many("g", 100)),
            ],
        );
        assert_eq!(fit.left_out, ["huge"]);
        assert_eq!(fit.catalog.sources().len(), 2);
        let all: Vec<_> = texts(&fit.catalog);
        assert!(crate::CosmeticPolicy::compile(all.iter().map(String::as_str)).is_ok());
    }

    #[test]
    fn nothing_optional_keeps_the_base() {
        let base = base("||ads.example^\n");
        let fit = fit_optional_sources(&base, Vec::new());
        assert_eq!(texts(&fit.catalog), texts(&base));
        assert!(fit.left_out.is_empty());
    }
}
