//! Fork (T-950): the page-side program of one per-site user script.
//!
//! WebView2 has no URL matching for scripts it runs as each document is
//! created, so every enabled user script becomes its own small program that
//! checks `location` itself (compiled from the script's `@match`, `@include`
//! and `@exclude`) and then runs the script in the page's main world, at
//! document start or once the document is parsed. A script that does not
//! parse only loses its own program.
//!
//! A user script has no native channel: the only helpers it receives are
//! `GM_addStyle` and `GM_info`, both pure page-side. Every other `GM_*` name
//! stays undefined; `unsupported_grants` lists the ones a script asked for.

use std::fmt::Write as _;

use super::{DeclaredGrant, DeclaredRunAt, Userscript};
use crate::ids::UserscriptId;
use crate::injection::{
    MatchPattern, MatchPatternComponents, MatchPatternHost, MatchPatternPort, MatchPatternScheme,
    MatchSet,
};
use crate::ports::engine::RunAt;

/// The programs of one profile together never exceed this many bytes; scripts
/// past the budget are skipped, in id order.
pub const MAX_USERSCRIPT_PROGRAMS_BYTES: usize = 8 * 1024 * 1024;

/// The page-side helpers a user script gets. Any other `@grant` is reported
/// to the person as unsupported.
const SUPPORTED_GRANTS: [&str; 3] = ["GM_addStyle", "GM_info", "none"];

/// One user script, ready for the engine to run on every matching document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserscriptProgram {
    pub id: UserscriptId,
    pub source: String,
}

/// What `build_userscript_programs` made of a profile's scripts.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserscriptPrograms {
    pub programs: Vec<UserscriptProgram>,
    /// Enabled scripts left out: no web match, or past the size budget.
    pub skipped: usize,
}

/// The `@grant` names of `script` that Zephium does not provide.
pub fn unsupported_grants(script: &Userscript) -> Vec<String> {
    script
        .metadata
        .grants
        .iter()
        .filter_map(|grant| match grant {
            DeclaredGrant::Named(name) if !SUPPORTED_GRANTS.contains(&name.as_ref()) => {
                Some(name.to_string())
            }
            DeclaredGrant::Named(_) | DeclaredGrant::None => None,
        })
        .collect()
}

/// Whether `script` has at least one http(s) match, so it can ever run.
pub fn runs_on_the_web(script: &Userscript) -> bool {
    script
        .metadata
        .matches
        .includes()
        .iter()
        .any(|pattern| pattern.components().includes_http_or_https())
}

/// One program per enabled script of the profile, within the size budget.
pub fn build_userscript_programs(scripts: &[Userscript]) -> UserscriptPrograms {
    let mut out = UserscriptPrograms::default();
    let mut total = 0_usize;
    for script in scripts.iter().filter(|script| script.enabled) {
        let Some(source) = program_source(script) else {
            out.skipped += 1;
            continue;
        };
        if total.saturating_add(source.len()) > MAX_USERSCRIPT_PROGRAMS_BYTES {
            out.skipped += 1;
            continue;
        }
        total += source.len();
        out.programs.push(UserscriptProgram {
            id: script.id,
            source,
        });
    }
    out
}

/// The program of one script; `None` when it matches no web page.
pub fn program_source(script: &Userscript) -> Option<String> {
    if !runs_on_the_web(script) {
        return None;
    }
    let metadata = &script.metadata;
    let matcher = match_expression(&metadata.matches)?;
    let at_start = matches!(
        metadata.run_at,
        Some(DeclaredRunAt::Supported(RunAt::DocumentStart))
    );
    let info = format!(
        "{{script:{{name:{},namespace:{},version:{},description:{}}},scriptHandler:\"Zephium\",version:\"1\"}}",
        js_string(&metadata.name),
        js_optional(metadata.namespace.as_deref()),
        js_optional(metadata.version.as_deref()),
        js_optional(metadata.description.as_deref()),
    );
    let mut out = String::with_capacity(script.source.len() + 1536);
    out.push_str("(function(){\n");
    if !metadata.all_frames {
        out.push_str("if(window.top!==window)return;\n");
    }
    // The matcher reads `location` of the document it runs in, so a frame is
    // matched on its own address.
    let _ = writeln!(out, "if(!({matcher}))return;");
    out.push_str("var GM_info=");
    out.push_str(&info);
    out.push_str(
        ";\nfunction GM_addStyle(css){var s=document.createElement('style');s.textContent=String(css);var t=document.head||document.documentElement;if(t){t.appendChild(s)}else{document.addEventListener('DOMContentLoaded',function(){(document.head||document.documentElement).appendChild(s)},{once:true})}return s}\n",
    );
    out.push_str("function run(){try{(function(GM_addStyle,GM_info){\n");
    out.push_str(&script.source);
    // A script that ends in a line comment must not swallow the closing.
    out.push_str("\n}).call(window,GM_addStyle,GM_info)}catch(e){}}\n");
    if at_start {
        out.push_str("run();\n");
    } else {
        out.push_str(
            "if(document.readyState!=='loading')run();else document.addEventListener('DOMContentLoaded',run,{once:true});\n",
        );
    }
    out.push_str("})();\n");
    Some(out)
}

/// A JavaScript boolean expression, over `location`, that is true when the
/// document is one the set matches: some include and no exclude. `None`
/// without a web include.
pub fn match_expression(set: &MatchSet) -> Option<String> {
    let includes: Vec<String> = set
        .includes()
        .iter()
        .filter_map(pattern_expression)
        .collect();
    if includes.is_empty() {
        return None;
    }
    let excludes: Vec<String> = set
        .excludes()
        .iter()
        .filter_map(pattern_expression)
        .collect();
    let mut expression = format!("({})", includes.join("||"));
    if !excludes.is_empty() {
        let _ = write!(expression, "&&!({})", excludes.join("||"));
    }
    Some(expression)
}

/// One pattern as a JavaScript expression; `None` for a pattern that can
/// match no web page (`file:`).
fn pattern_expression(pattern: &MatchPattern) -> Option<String> {
    let MatchPatternComponents::Standard {
        scheme,
        host,
        port,
        path,
    } = pattern.components()
    else {
        return Some("(location.protocol==='http:'||location.protocol==='https:')".to_owned());
    };
    let mut parts: Vec<String> = Vec::with_capacity(4);
    match scheme {
        MatchPatternScheme::Http => parts.push("location.protocol==='http:'".to_owned()),
        MatchPatternScheme::Https => parts.push("location.protocol==='https:'".to_owned()),
        MatchPatternScheme::HttpAndHttps => {
            parts.push("(location.protocol==='http:'||location.protocol==='https:')".to_owned())
        }
        MatchPatternScheme::File => return None,
    }
    match host {
        Some(MatchPatternHost::ExactDomain(domain)) => {
            parts.push(format!("location.hostname==={}", js_string(domain)));
        }
        Some(MatchPatternHost::DomainAndSubdomains(domain)) => {
            parts.push(format!(
                "(location.hostname==={0}||location.hostname.endsWith({1}))",
                js_string(domain),
                js_string(&format!(".{domain}")),
            ));
        }
        Some(MatchPatternHost::ExactIpv4(address)) => {
            parts.push(format!(
                "location.hostname==={}",
                js_string(&address.to_string())
            ));
        }
        Some(MatchPatternHost::ExactIpv6(address)) => {
            parts.push(format!(
                "location.hostname==={}",
                js_string(&format!("[{address}]"))
            ));
        }
        Some(MatchPatternHost::Any) | None => {}
    }
    if let MatchPatternPort::Exact(number) = port {
        parts.push(format!(
            "(location.port||(location.protocol==='https:'?'443':'80'))==='{number}'"
        ));
    }
    let path = path.as_str();
    if path != "/*" && path != "*" {
        parts.push(format!(
            "new RegExp({}).test(location.pathname+location.search)",
            js_string(&glob_regex(path))
        ));
    }
    Some(format!("({})", parts.join("&&")))
}

/// A path glob (`*` is the only wildcard) as an anchored regular expression.
fn glob_regex(glob: &str) -> String {
    let mut out = String::with_capacity(glob.len() + 8);
    out.push('^');
    for character in glob.chars() {
        match character {
            '*' => out.push_str(".*"),
            '\\' | '^' | '$' | '.' | '|' | '?' | '+' | '(' | ')' | '[' | ']' | '{' | '}' => {
                out.push('\\');
                out.push(character);
            }
            _ => out.push(character),
        }
    }
    out.push('$');
    out
}

fn js_optional(value: Option<&str>) -> String {
    value.map_or_else(|| "null".to_owned(), js_string)
}

/// `value` as a double-quoted JavaScript string literal. Control characters,
/// quotes, backslashes, the line and paragraph separators and `<` are all
/// escaped, so the text can neither end the literal nor start a tag.
fn js_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for character in value.chars() {
        match character {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '<' => out.push_str("\\u003c"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            character if character.is_control() => {
                let _ = write!(out, "\\u{:04x}", u32::from(character));
            }
            character => out.push(character),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::userscripts::UserscriptRevision;

    fn script(header: &str, body: &str, enabled: bool) -> Userscript {
        let source = format!("// ==UserScript==\n// @name T\n{header}// ==/UserScript==\n{body}");
        Userscript::from_source(
            UserscriptId::from(1),
            UserscriptRevision::INITIAL,
            enabled,
            Arc::from(source),
        )
        .expect("script parses")
    }

    #[test]
    fn a_match_compiles_to_scheme_host_and_path_tests() {
        let script = script("// @match https://*.example.com/a/*\n", "1;", true);
        let expression = match_expression(&script.metadata.matches).unwrap();
        assert!(expression.contains("location.protocol==='https:'"));
        assert!(expression.contains("location.hostname==="));
        assert!(expression.contains("endsWith(\".example.com\")"));
        assert!(expression.contains("^/a/.*$"), "{expression}");
    }

    #[test]
    fn excludes_and_includes_join_into_one_expression() {
        let script = script(
            "// @include https://example.com/*\n// @exclude https://example.com/private/*\n",
            "1;",
            true,
        );
        let expression = match_expression(&script.metadata.matches).unwrap();
        assert!(expression.contains("&&!("), "{expression}");
        assert!(expression.contains("private"), "{expression}");
    }

    #[test]
    fn an_exact_port_is_compared_with_the_default_of_the_scheme() {
        let script = script("// @match http://localhost:8080/*\n", "1;", true);
        let expression = match_expression(&script.metadata.matches).unwrap();
        assert!(expression.contains("==='8080'"), "{expression}");
        assert!(
            !expression.contains("RegExp"),
            "an all-paths glob needs no regex"
        );
    }

    #[test]
    fn a_file_only_script_has_no_program() {
        let script = script("// @match file:///*\n", "1;", true);
        assert!(program_source(&script).is_none());
        let programs = build_userscript_programs(&[script]);
        assert!(programs.programs.is_empty());
        assert_eq!(programs.skipped, 1);
    }

    #[test]
    fn disabled_scripts_get_no_program_and_are_not_counted_skipped() {
        let programs =
            build_userscript_programs(&[script("// @match https://example.com/*\n", "1;", false)]);
        assert!(programs.programs.is_empty());
        assert_eq!(programs.skipped, 0);
    }

    #[test]
    fn run_at_selects_immediate_or_parsed_document_run() {
        let start = script(
            "// @match https://example.com/*\n// @run-at document-start\n",
            "1;",
            true,
        );
        let end = script("// @match https://example.com/*\n", "1;", true);
        let start = program_source(&start).unwrap();
        let end = program_source(&end).unwrap();
        assert!(start.contains("\nrun();\n"));
        assert!(!start.contains("DOMContentLoaded',run"));
        assert!(end.contains("DOMContentLoaded',run"));
    }

    #[test]
    fn noframes_stays_in_the_top_frame() {
        let framed = script("// @match https://example.com/*\n", "1;", true);
        let top = script(
            "// @match https://example.com/*\n// @noframes\n",
            "1;",
            true,
        );
        assert!(!program_source(&framed)
            .unwrap()
            .contains("window.top!==window"));
        assert!(program_source(&top)
            .unwrap()
            .contains("window.top!==window"));
    }

    #[test]
    fn a_trailing_line_comment_cannot_swallow_the_closing_of_the_wrapper() {
        let script = script("// @match https://example.com/*\n", "var a=1; // end", true);
        let program = program_source(&script).unwrap();
        assert!(program.contains("// end\n}).call(window"));
    }

    #[test]
    fn metadata_is_escaped_in_the_info_object() {
        let script = script(
            "// @match https://example.com/*\n// @description a\"b\\c</script>\u{2028}\n",
            "1;",
            true,
        );
        let program = program_source(&script).unwrap();
        assert!(program.contains("a\\\"b\\\\c\\u003c/script>"), "{program}");
        // The header comment inside the script itself is the person's own text.
        let info = &program[..program.find("scriptHandler").unwrap()];
        assert!(!info.contains('\u{2028}'));
    }

    #[test]
    fn js_strings_escape_quotes_controls_and_separators() {
        assert_eq!(js_string("a\"b"), "\"a\\\"b\"");
        assert_eq!(js_string("a\nb\u{1}"), "\"a\\nb\\u0001\"");
        assert_eq!(js_string("<!--"), "\"\\u003c!--\"");
        assert_eq!(js_string("\u{2029}"), "\"\\u2029\"");
    }

    #[test]
    fn the_total_of_the_programs_stays_inside_the_budget() {
        let body = "x".repeat(1_500_000);
        let scripts: Vec<Userscript> = (0_u128..8)
            .map(|index| {
                let mut script = script(
                    "// @match https://example.com/*\n",
                    &format!("//{body}"),
                    true,
                );
                script.id = UserscriptId::from(index + 1);
                script
            })
            .collect();
        let programs = build_userscript_programs(&scripts);
        let total: usize = programs.programs.iter().map(|p| p.source.len()).sum();
        assert!(total <= MAX_USERSCRIPT_PROGRAMS_BYTES);
        assert_eq!(programs.programs.len() + programs.skipped, 8);
        assert!(programs.skipped > 0);
    }

    #[test]
    fn only_the_page_side_helpers_count_as_supported_grants() {
        let script = script(
            "// @match https://example.com/*\n// @grant GM_addStyle\n// @grant GM_xmlhttpRequest\n",
            "1;",
            true,
        );
        assert_eq!(
            unsupported_grants(&script),
            vec!["GM_xmlhttpRequest".to_owned()]
        );
    }
}
