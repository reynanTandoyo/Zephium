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
use serde_json::{json, Value};
use url::Url;

use crate::Frame;

const LIBRARY: &[u8] = include_bytes!("../assets/autoconsent.js.gz");
const COMPACT_RULES: &[u8] = include_bytes!("../assets/compact-rules.json.gz");
const OWN_RULES: &str = include_str!("../assets/own.json");
const RUNNER: &str = include_str!("../assets/run.js");
/// The rules that only agree; they hide the banner instead.
const ACCEPT_ONLY: &str = include_str!("../assets/accept-only.txt");

/// Rules that refuse where they can and press this agreeing button only when
/// they cannot. Only that step hides the banner. The parts of a selector
/// through shadow roots are joined with ` >> `.
const LATER_ACCEPT: [(&str, &str); 16] = [
    (
        "7plus",
        "[class^='cookieContainer'] [class*='closeButton'], [class^='cookieContainer'] [class*='acceptAndCloseButton']",
    ),
    ("Complianz categories", ".cc-dismiss"),
    ("Complianz optin", ".cc-dismiss"),
    ("asus", "#cookie-policy-info .btn-ok"),
    (
        "cookie-consent-li-jp",
        "xpath///*[contains(concat(' ', @class, ' '), ' cookie_consent ')]//*[contains(concat(' ', @class, ' '), ' cookie_agree ') and normalize-space()='閉じる']",
    ),
    ("faphouse", "#cookie-wall-short #cwc-accept"),
    ("fera-cookies", ".cookies-container .accept-hide-message-btn"),
    ("ftmo", "#ftmo-cookie-bar button"),
    ("globes.co.il", "#cookiesConfirmDiv span[onclick]"),
    ("keurig.com", "#cookies-banner > button"),
    ("lovense", ".u-cookie .u-cookie-accept"),
    (
        "meowdb.com",
        "div[role=region][aria-label='Cookie consent'] button",
    ),
    (
        "mq.edu.au",
        "mq-alert-cookies[variant=cookies] >> .alert .button-container button",
    ),
    (
        "rabobank",
        "feature-modular-cookiebanner-variant-one .cookiebanner-default-consent-button",
    ),
    (
        "shopgold",
        "xpath///div[@id='InfoCookie']//span[@id='InfoAkcept'][contains(., 'Nie pokazuj')]",
    ),
    (
        "swisscom-ecare",
        ".js-consent-modal #validate_cookie_foreign_btn",
    ),
];

/// The banner of rules that name only its button, or not the banner this
/// step is about.
const BANNERS: [(&str, &str); 15] = [
    ("alps.museum", "#cookie-warning"),
    ("babylonbee", ".cookie-notice-layout"),
    ("cookie-box-notice", "div[class*='cookie-box__in']"),
    ("cookie-consent-li-jp", ".cookie_consent"),
    ("dlibra", ".cookies:has(> p > button.cookies__button)"),
    (
        "doc24-ch",
        ".c-notice:has(+ .cursor-pointer), .c-notice + .cursor-pointer",
    ),
    ("ecoprivacy", ".ecoPrivacyMain"),
    ("fallco-cookie-policy", "the-cookie-policy"),
    ("fera-cookies", ".cookies-container"),
    ("nperf", "#consent.container-banner-cookie"),
    (
        "rejestr.io",
        "#footer > .container > .d-flex:has(> button.btn-outline-primary)",
    ),
    ("shopgold", "#InfoCookie, #InfoCookieTlo"),
    (
        "txxx-network",
        ".cookie-notify:has(a[href*='cookies_policy']), .cookies-policy-block:has(a[href*='cookies_policy']), .header__cookie:has(a[href*='cookies_policy'])",
    ),
    ("vd-ch", ".alert-cookie"),
    ("walla.co.il", "div:has(> [class*='styles_consentText'])"),
];

/// Gives page scrolling back. `run.js` knows the step by its id: it reports
/// the banner as hidden, and adds the style only when scrolling is locked.
const SCROLL_ID: &str = "zephium-hidden";
const SCROLL_STYLE: &str = "html { overflow: auto !important; } body { overflow: visible !important; position: static !important; }";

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
    /// It only agrees, and names no banner that can be hidden.
    left_out: bool,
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
        let mut compact: CompactRules = serde_json::from_str(&compact_text).ok()?;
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
        let accept_only: HashSet<&str> = accept_only().collect();
        let rules = compact
            .r
            .iter_mut()
            .map(|rule| {
                let kept = never_agree(rule, &compact.s, &accept_only)?;
                Rule::new(rule, !kept)
            })
            .collect::<Option<_>>()?;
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
            in_frame
                && !self.rules[*rule].left_out
                && (!self.sites.named(*rule) || sites.contains(rule))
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
    fn new(rule: &Value, left_out: bool) -> Option<Self> {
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
            left_out,
        })
    }
}

fn accept_only() -> impl Iterator<Item = &'static str> {
    ACCEPT_ONLY
        .lines()
        .map(str::trim_end)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
}

fn entry(table: &[(&str, &'static str)], name: &str) -> Option<&'static str> {
    table
        .iter()
        .find(|(rule, _)| *rule == name)
        .map(|(_, selector)| *selector)
}

/// Replaces the clicks that agree by hiding the banner. False when the rule
/// names no banner to hide, `None` when it is not a rule.
fn never_agree(rule: &mut Value, strings: &[String], accept_only: &HashSet<&str>) -> Option<bool> {
    let name = rule.get(1)?.as_str()?;
    let later = entry(&LATER_ACCEPT, name);
    let only = accept_only.contains(name);
    if !only && later.is_none() {
        return Some(true);
    }
    let Some(banner) = banner(rule, strings) else {
        return Some(false);
    };
    let hide = [
        json!({ "hide": banner }),
        json!({ "stylesheet": SCROLL_STYLE, "stylesheetId": SCROLL_ID }),
    ];
    if only {
        // A rule that only hides comes after those that can refuse.
        *rule.get_mut(2)? = json!(1);
        *rule.get_mut(8)? = json!(hide);
    } else if let Some(button) = later {
        replace_click(rule.get_mut(8)?, strings, button, &hide);
    }
    Some(true)
}

/// What to hide: the elements the library itself hides while it works, or
/// else the one it looks for, unless that is only the button.
fn banner(rule: &Value, strings: &[String]) -> Option<String> {
    if let Some(known) = entry(&BANNERS, rule.get(1)?.as_str()?) {
        return Some(known.to_owned());
    }
    let named: Vec<&str> = rule
        .get(5)?
        .as_array()?
        .iter()
        .map(|position| text_at(position, strings))
        .collect::<Option<_>>()?;
    if !named.is_empty() {
        return Some(named.join(", "));
    }
    let mut pressed = Vec::new();
    clicks(rule.get(8)?, strings, &mut pressed);
    rule.get(7)?
        .as_array()?
        .iter()
        .filter_map(|step| text_at(step.get("v")?, strings))
        .find(|seen| !seen.starts_with("xpath/") && !pressed.iter().any(|click| click == seen))
        .map(str::to_owned)
}

fn text_at<'a>(position: &Value, strings: &'a [String]) -> Option<&'a str> {
    let position = usize::try_from(position.as_u64()?).ok()?;
    strings.get(position).map(String::as_str)
}

/// The button a step presses.
fn click(step: &Value, strings: &[String]) -> Option<String> {
    if let Some(position) = step.get("k").or_else(|| step.get("c")) {
        return text_at(position, strings).map(str::to_owned);
    }
    match step.get("click").or_else(|| step.get("waitForThenClick"))? {
        Value::Array(parts) => {
            let parts: Vec<&str> = parts.iter().filter_map(Value::as_str).collect();
            Some(parts.join(" >> "))
        }
        selector => selector.as_str().map(str::to_owned),
    }
}

fn clicks(steps: &Value, strings: &[String], pressed: &mut Vec<String>) {
    for step in steps.as_array().into_iter().flatten() {
        pressed.extend(click(step, strings));
        for nested in STEP_KEYS.iter().filter_map(|key| step.get(*key)) {
            clicks(nested, strings, pressed);
        }
    }
}

fn replace_click(steps: &mut Value, strings: &[String], button: &str, hide: &[Value]) {
    let Some(steps) = steps.as_array_mut() else {
        return;
    };
    for mut step in std::mem::take(steps) {
        if click(&step, strings).as_deref() == Some(button) {
            steps.extend_from_slice(hide);
            continue;
        }
        for key in STEP_KEYS {
            if let Some(nested) = step.get_mut(key) {
                replace_click(nested, strings, button, hide);
            }
        }
        steps.push(step);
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

    fn packed() -> CompactRules {
        serde_json::from_str(&unpack(COMPACT_RULES).expect("rules")).expect("json")
    }

    fn name(rule: &Value) -> &str {
        rule[1].as_str().expect("name")
    }

    fn changed(name: &str) -> bool {
        accept_only().any(|listed| listed == name) || entry(&LATER_ACCEPT, name).is_some()
    }

    #[test]
    fn every_listed_name_is_a_packed_rule() {
        let packed = packed();
        let listed: Vec<&str> = accept_only().collect();
        assert!(listed.len() > 100, "{}", listed.len());
        assert!(listed.is_sorted_by(|a, b| a < b));
        let later = LATER_ACCEPT.map(|(name, _)| name);
        assert!(!listed.iter().any(|name| later.contains(name)));
        for known in listed.iter().chain(&later) {
            let found = packed.r.iter().filter(|rule| name(rule) == *known).count();
            assert_eq!(found, 1, "{known}");
        }
        for (known, _) in BANNERS {
            assert!(changed(known), "{known}");
        }
    }

    #[test]
    fn a_rule_that_only_agrees_hides_the_banner() {
        let package = package().expect("package");
        let mut left_out = Vec::new();
        for rule in &package.rules {
            let json: Value = serde_json::from_str(&rule.json).expect("json");
            if !accept_only().any(|listed| listed == name(&json)) {
                assert!(!rule.left_out, "{}", name(&json));
                continue;
            }
            if rule.left_out {
                left_out.push(name(&json).to_owned());
                continue;
            }
            let mut pressed = Vec::new();
            clicks(&json[8], &package.strings, &mut pressed);
            assert!(pressed.is_empty(), "{}", name(&json));
            assert_eq!(json[2], 1, "{}", name(&json));
            assert_eq!(json[8].as_array().map(Vec::len), Some(2));
            let banner = json[8][0]["hide"].as_str().expect("banner");
            assert!(!banner.is_empty() && !banner.contains("xpath/"), "{banner}");
            assert_eq!(json[8][1]["stylesheetId"], SCROLL_ID);
        }
        left_out.sort();
        assert_eq!(left_out, ["airasia", "kaggle"]);
    }

    #[test]
    fn a_later_accept_is_the_only_step_that_goes() {
        let package = package().expect("package");
        for (before, rule) in packed().r.iter().zip(&package.rules) {
            let Some(button) = entry(&LATER_ACCEPT, name(before)) else {
                continue;
            };
            let after: Value = serde_json::from_str(&rule.json).expect("json");
            let mut wanted = Vec::new();
            clicks(&before[8], &package.strings, &mut wanted);
            let all = wanted.len();
            wanted.retain(|click| click != button);
            assert!(wanted.len() < all, "{}", name(before));
            let mut pressed = Vec::new();
            clicks(&after[8], &package.strings, &mut pressed);
            assert_eq!(pressed, wanted, "{}", name(before));
            assert!(rule.json.contains(SCROLL_ID) && !rule.left_out);
        }
    }

    #[test]
    fn a_rule_that_refuses_is_unchanged() {
        let package = package().expect("package");
        let packed = packed();
        assert_eq!(packed.r.len(), package.rules.len());
        let mut same = 0;
        for (before, after) in packed.r.iter().zip(&package.rules) {
            if !changed(name(before)) {
                assert_eq!(before.to_string(), after.json);
                same += 1;
            }
        }
        assert!(same > 1500, "{same}");
    }

    #[test]
    fn a_page_gets_the_rule_that_hides() {
        let package = package().expect("package");
        for (address, rule, there) in [
            ("https://www.menti.com/", "menti.com", true),
            ("https://www.kaggle.com/", "kaggle", false),
        ] {
            let url = Url::parse(address).expect("address");
            let script = package.script(&url, Frame::Main).expect("script");
            assert_eq!(script.contains(&format!("\"{rule}\",1,")), there, "{rule}");
        }
    }
}
