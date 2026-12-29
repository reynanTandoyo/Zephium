//! The packaged rules, and which of them one document needs.
//!
//! `filter` is a port of the library's `filterCompactRules`: rules and
//! strings are sorted, so an index says which part is for every page, for
//! frames or for named sites. Rules point to strings by position; unused
//! strings become empty instead of moving the others.

use std::collections::{BTreeSet, HashSet};
use std::io::Read;
use std::ops::Range;
use std::sync::OnceLock;

use regex::bytes::{Regex, RegexBuilder, RegexSet, RegexSetBuilder};
use serde::Deserialize;
use serde_json::Value;
use url::Url;

use crate::Frame;

const LIBRARY: &[u8] = include_bytes!("../assets/autoconsent.js.gz");
const COMPACT_RULES: &[u8] = include_bytes!("../assets/compact-rules.json.gz");
const OWN_RULES: &str = include_str!("../assets/own.json");
const RUNNER: &str = include_str!("../assets/run.js");

/// More than either file unpacks to.
const UNPACKED_LIMIT: u64 = 4 * 1024 * 1024;
const PATTERN_SIZE_LIMIT: usize = 64 * 1024 * 1024;

/// Keys of a rule step whose value is a position in the strings.
const STRING_KEYS: [&str; 8] = ["e", "v", "c", "k", "w", "wv", "h", "cc"];
/// Keys of a rule step that hold further steps.
const STEP_KEYS: [&str; 4] = ["if", "then", "else", "any"];

/// The library's rules, unpacked once.
pub(crate) fn package() -> Option<&'static Package> {
    static PACKAGE: OnceLock<Option<Package>> = OnceLock::new();
    PACKAGE.get_or_init(Package::load).as_ref()
}

pub(crate) struct Package {
    library: String,
    version: u64,
    strings: Vec<String>,
    rules: Vec<Rule>,
    index: Index,
    sites: Sites,
    own: Vec<(Regex, String)>,
}

struct Rule {
    json: String,
    /// The library's two digits: main frame, then child frame; 0 is no, 1 is
    /// yes and 2 is not said.
    context: u64,
    strings: Vec<usize>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Index {
    generic_rule_range: Range2,
    frame_rule_range: Range2,
    specific_rule_range: Range2,
    generic_string_end: usize,
    frame_string_end: usize,
}

#[derive(Clone, Copy, Deserialize)]
struct Range2(usize, usize);

impl Range2 {
    fn range(self) -> Range<usize> {
        self.0..self.1
    }
}

#[derive(Deserialize)]
struct CompactRules {
    v: u64,
    s: Vec<String>,
    r: Vec<Value>,
    index: Index,
}

fn unpack(packed: &[u8]) -> Option<String> {
    let mut text = String::new();
    flate2::read::GzDecoder::new(packed)
        .take(UNPACKED_LIMIT)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}

impl Package {
    fn load() -> Option<Self> {
        let compact_text = unpack(COMPACT_RULES)?;
        let compact: CompactRules = serde_json::from_str(&compact_text).ok()?;
        let count = compact.r.len();
        for range in [
            compact.index.generic_rule_range,
            compact.index.frame_rule_range,
            compact.index.specific_rule_range,
        ] {
            if range.0 > range.1 || range.1 > count {
                return None;
            }
        }
        let sites = Sites::new(
            compact
                .r
                .iter()
                .map(|rule| rule.get(3).and_then(Value::as_str).unwrap_or_default()),
        )?;
        let rules = compact.r.iter().map(Rule::new).collect::<Option<_>>()?;
        let own = serde_json::from_str::<Vec<Value>>(OWN_RULES)
            .ok()?
            .iter()
            .map(|rule| {
                let pattern = rule.pointer("/runContext/urlPattern")?.as_str()?;
                Some((site_pattern(pattern)?, rule.to_string()))
            })
            .collect::<Option<_>>()?;
        Some(Self {
            library: without_accept(&unpack(LIBRARY)?, &compact_text),
            version: compact.v,
            strings: compact.s,
            rules,
            index: compact.index,
            sites,
            own,
        })
    }

    pub(crate) fn script(&self, url: &Url, frame: Frame) -> Option<String> {
        let address = url.as_str();
        let own = match frame {
            Frame::Main => self
                .own
                .iter()
                .filter(|(site, _)| site.is_match(address.as_bytes()))
                .map(|(_, rule)| rule.as_str())
                .collect::<Vec<_>>(),
            Frame::Child => Vec::new(),
        };
        let rules = self.filter(address, frame);
        if frame == Frame::Child
            && !is_sourcepoint(url)
            && !rules.iter().any(|&rule| self.sites.named(rule))
        {
            // Only rules for any frame are left. Every advert would get the
            // whole library for them.
            return None;
        }
        let (before_rules, rest) = RUNNER.trim_end().split_once("/*RULES*/")?;
        let (before_own, rest) = rest.split_once("/*OWN*/")?;
        let (before_library, end) = rest.split_once("/*LIBRARY*/")?;
        let compact = self.encode(&rules, frame)?;
        Some(
            [
                before_rules,
                &compact,
                before_own,
                "[",
                &own.join(","),
                "]",
                before_library,
                &self.library,
                end,
            ]
            .concat(),
        )
    }

    fn filter(&self, address: &str, frame: Frame) -> Vec<usize> {
        let sites = self.sites.matching(address);
        let runs = |rule: &usize| {
            let context = self.rules[*rule].context;
            let in_frame = match frame {
                Frame::Main => context != 1,
                Frame::Child => !matches!(context, 20 | 22 | 10 | 12),
            };
            in_frame && (!self.sites.named(*rule) || sites.contains(rule))
        };
        match frame {
            Frame::Child => self.index.frame_rule_range.range().filter(runs).collect(),
            Frame::Main => {
                let specific = self.index.specific_rule_range.range().filter(runs);
                self.index
                    .generic_rule_range
                    .range()
                    .chain(specific)
                    .collect()
            }
        }
    }

    /// The rules in the library's compact form, with only their strings.
    fn encode(&self, rules: &[usize], frame: Frame) -> Option<String> {
        let used: BTreeSet<usize> = rules
            .iter()
            .flat_map(|&rule| self.rules[rule].strings.iter().copied())
            .collect();
        let shared_end = match frame {
            Frame::Main => self.index.generic_string_end,
            Frame::Child => self.index.frame_string_end,
        };
        let only_shared =
            frame == Frame::Main && rules.len() == self.index.generic_rule_range.range().len();
        let strings: Vec<&str> = if only_shared {
            self.strings
                .iter()
                .take(shared_end)
                .map(String::as_str)
                .collect()
        } else {
            let end = used.last().map_or(0, |last| last + 1);
            self.strings
                .iter()
                .take(end)
                .enumerate()
                .map(|(position, text)| {
                    if used.contains(&position) {
                        text.as_str()
                    } else {
                        ""
                    }
                })
                .collect()
        };
        let strings = serde_json::to_string(&strings).ok()?;
        let rules: Vec<&str> = rules
            .iter()
            .map(|&rule| self.rules[rule].json.as_str())
            .collect();
        Some(format!(
            "{{\"v\":{},\"s\":{strings},\"r\":[{}]}}",
            self.version,
            rules.join(",")
        ))
    }
}

impl Rule {
    fn new(rule: &Value) -> Option<Self> {
        let mut strings = Vec::new();
        for hidden in rule.get(5)?.as_array()? {
            strings.push(usize::try_from(hidden.as_u64()?).ok()?);
        }
        for steps in 6..=9 {
            collect_strings(rule.get(steps)?, &mut strings);
        }
        Some(Self {
            json: rule.to_string(),
            context: rule.get(4)?.as_u64()?,
            strings,
        })
    }
}

fn collect_strings(steps: &Value, strings: &mut Vec<usize>) {
    match steps {
        Value::Array(steps) => {
            for step in steps {
                collect_strings(step, strings);
            }
        }
        Value::Object(step) => {
            let positions = STRING_KEYS
                .iter()
                .filter_map(|key| step.get(*key)?.as_u64());
            strings.extend(positions.filter_map(|position| usize::try_from(position).ok()));
            for nested in STEP_KEYS.iter().filter_map(|key| step.get(*key)) {
                collect_strings(nested, strings);
            }
        }
        _ => {}
    }
}

/// The site patterns of all rules, matched in one pass.
struct Sites {
    patterns: RegexSet,
    /// The rule of each pattern.
    rules: Vec<usize>,
    /// Rules with a pattern.
    named: HashSet<usize>,
    /// Addresses a rule leaves out.
    except: Vec<(usize, Regex)>,
}

impl Sites {
    fn new<'a>(patterns: impl Iterator<Item = &'a str>) -> Option<Self> {
        let mut texts = Vec::new();
        let mut rules = Vec::new();
        let mut except = Vec::new();
        for (rule, pattern) in patterns.enumerate() {
            if pattern.is_empty() {
                continue;
            }
            rules.push(rule);
            if let Some((wanted, unwanted)) = split_lookahead(pattern) {
                texts.push(wanted);
                except.push((rule, site_pattern(&unwanted)?));
            } else {
                texts.push(pattern.to_owned());
            }
        }
        // JavaScript's \w and \d are ASCII, as an address is.
        let patterns = RegexSetBuilder::new(&texts)
            .unicode(false)
            .size_limit(PATTERN_SIZE_LIMIT)
            .build()
            .ok()?;
        Some(Self {
            patterns,
            named: rules.iter().copied().collect(),
            rules,
            except,
        })
    }

    fn named(&self, rule: usize) -> bool {
        self.named.contains(&rule)
    }

    fn matching(&self, address: &str) -> HashSet<usize> {
        let address = address.as_bytes();
        let mut matching: HashSet<usize> = self
            .patterns
            .matches(address)
            .iter()
            .map(|pattern| self.rules[pattern])
            .collect();
        for (rule, unwanted) in &self.except {
            if matching.contains(rule) && unwanted.is_match(address) {
                matching.remove(rule);
            }
        }
        matching
    }
}

fn site_pattern(pattern: &str) -> Option<Regex> {
    RegexBuilder::new(pattern).unicode(false).build().ok()
}

/// The regex crate has no lookahead. `^start(?!not)rest` is `^startrest`
/// without `^startnot`, which holds as long as `start` is plain text.
fn split_lookahead(pattern: &str) -> Option<(String, String)> {
    let (start, rest) = pattern.split_once("(?!")?;
    let (unwanted, rest) = rest.split_once(')')?;
    Some((format!("{start}{rest}"), format!("{start}{unwanted}")))
}

/// Sourcepoint's frames, which the library finds by address alone, without a
/// rule (`detectCmp` in its `sourcepoint-frame.ts`).
fn is_sourcepoint(url: &Url) -> bool {
    let has = |name: &str| url.query_pairs().any(|(key, _)| key == name);
    match url.host_str() {
        Some("ccpa-pm.sp-prod.net") => return true,
        Some("ccpa-notice.sp-prod.net") if has("message_id") => return true,
        _ => {}
    }
    matches!(
        url.path(),
        "/index.html" | "/privacy-manager/index.html" | "/ccpa_pm/index.html" | "/us_pm/index.html"
    ) && ["message_id", "requestUUID", "consentUUID"]
        .into_iter()
        .any(has)
}

/// The library without the code that accepts: its opt-in methods, and the
/// page snippets that no rule and no code of it uses.
fn without_accept(library: &str, rules: &str) -> String {
    let unused_snippet = |line: &str| {
        line.strip_prefix("  EVAL_")
            .and_then(|rest| rest.split_once(':'))
            .is_some_and(|(name, _)| {
                !rules.contains(&format!("\"EVAL_{name}\""))
                    && !library.contains(&format!("mainWorldEval(\"EVAL_{name}\")"))
            })
    };
    let mut kept = String::with_capacity(library.len());
    let mut lines = library.lines().peekable();
    while let Some(line) = lines.next() {
        let opt_in = matches!(
            line,
            "  optIn() {" | "  async optIn() {" | "  async doOptIn() {"
        );
        if opt_in || unused_snippet(line) {
            // The block is everything indented deeper, and its closing line.
            while lines
                .next_if(|next| next.starts_with("   ") || next.is_empty())
                .is_some()
            {}
            lines.next_if(|next| next.starts_with("  }"));
            continue;
        }
        kept.push_str(line);
        kept.push('\n');
    }
    kept.replace("await this.doOptIn()", "false")
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    fn sha256(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// The files are the ones `UPSTREAM.md` names.
    #[test]
    fn the_files_are_the_reviewed_ones() {
        let upstream = include_str!("../assets/UPSTREAM.md");
        let license = include_str!("../assets/LICENSE").replace("\r\n", "\n");
        for hash in [
            sha256(LIBRARY),
            sha256(unpack(LIBRARY).expect("library").as_bytes()),
            sha256(COMPACT_RULES),
            sha256(unpack(COMPACT_RULES).expect("rules").as_bytes()),
            sha256(license.as_bytes()),
        ] {
            assert!(upstream.contains(&hash), "{hash}");
        }
    }

    #[test]
    fn a_lookahead_leaves_its_addresses_out() {
        let sites = Sites::new([r"^https://(?!www\.)[\w-]+\.shop\.[a-z.]+/", ""].into_iter())
            .expect("sites");
        assert!(sites.matching("https://click.shop.com/").contains(&0));
        assert!(!sites.matching("https://www.shop.com/").contains(&0));
        assert!(sites.named(0) && !sites.named(1));
    }

    /// `split_lookahead` is only right for plain text before the lookahead.
    #[test]
    fn every_packaged_lookahead_can_be_split() {
        let text = unpack(COMPACT_RULES).expect("rules");
        let compact: CompactRules = serde_json::from_str(&text).expect("json");
        for rule in &compact.r {
            let pattern = rule[3].as_str().expect("pattern");
            assert!(
                !pattern.contains("(?=") && !pattern.contains("(?<"),
                "{pattern}"
            );
            if let Some((start, rest)) = pattern.split_once("(?!") {
                assert_eq!(start, "^https://", "{pattern}");
                assert!(!rest.contains("(?!") && !rest.starts_with('('), "{pattern}");
            }
        }
    }

    #[test]
    fn a_page_gets_the_shared_rules_and_its_own() {
        let package = package().expect("package");
        let shared = package.index.generic_rule_range.range().len();
        let plain = package.filter("https://www.example.org/", Frame::Main);
        assert_eq!(plain.len(), shared);
        let named = package.filter("https://www.zr.ru/", Frame::Main);
        assert_eq!(named.len(), shared + 1);
        assert!(named.len() < package.rules.len());
    }

    #[test]
    fn strings_keep_their_place() {
        let package = package().expect("package");
        let rules = package.filter("https://www.zr.ru/", Frame::Main);
        let encoded: Value =
            serde_json::from_str(&package.encode(&rules, Frame::Main).expect("rules"))
                .expect("json");
        let strings = encoded["s"].as_array().expect("strings");
        for &rule in &rules {
            for &position in &package.rules[rule].strings {
                assert_eq!(strings[position], package.strings[position].as_str());
            }
        }
        let unused = strings.iter().filter(|text| *text == "").count();
        assert!(unused > 1000, "{unused}");
    }

    #[test]
    fn accepting_code_is_cut_out() {
        let library = "var snippets = {\n  EVAL_KEEP: () => 1,\n  EVAL_GONE: () => {\n    accept();\n  },\n  EVAL_GONE_2: () => accept()\n};\nclass A {\n  async optIn() {\n    if (x) {\n    }\n  }\n  async optOut() {\n    return await this.doOptIn();\n  }\n}";
        let kept = without_accept(library, "[\"EVAL_KEEP\"]");
        assert_eq!(
            kept,
            "var snippets = {\n  EVAL_KEEP: () => 1,\n};\nclass A {\n  async optOut() {\n    return false;\n  }\n}\n"
        );
    }
}
