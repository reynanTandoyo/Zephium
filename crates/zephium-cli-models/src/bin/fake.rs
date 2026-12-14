//! A stand-in for Claude Code and Antigravity that the crate's tests run.
//! It never contacts a model. Probe answers come from a `<exe>.mode` file next
//! to it; model-call answers from a marker in the prompt it reads on stdin.

use std::io::Read;

fn mode() -> String {
    std::env::current_exe()
        .ok()
        .map(|exe| {
            let mut path = exe.into_os_string();
            path.push(".mode");
            std::fs::read_to_string(path).unwrap_or_default()
        })
        .unwrap_or_default()
        .trim()
        .to_owned()
}

fn after(args: &[String], flag: &str) -> Option<String> {
    let index = args.iter().position(|arg| arg == flag)?;
    args.get(index + 1).cloned()
}

/// Claude-style stream-json lines for the answer, before its `result` line.
/// Modes (the `.mode` file next to the program): `stream` prints the answer
/// JSON as two `input_json_delta` lines with a pause between; `stream_garbage`
/// prints unreadable and unrelated partial lines first; `stream_mismatch`
/// streams a draft that is not a prefix of the final answer;
/// `stream_text_envelope` and `stream_text_only` write the answer JSON as a
/// text block (then, for the first, as the tool call too); `stream_thinking`
/// first thinks silently: only thinking frames, a pause between them (T-937).
fn stream_lines(mode: &str, answer: &serde_json::Value) {
    let delta = |partial: &str| {
        serde_json::json!({"type": "stream_event", "event": {
            "type": "content_block_delta", "index": 0,
            "delta": {"type": "input_json_delta", "partial_json": partial},
        }})
        .to_string()
    };
    println!(
        "{}",
        serde_json::json!({"type": "system", "subtype": "init", "session_id": "fake"})
    );
    if mode == "stream_thinking" {
        println!(
            "{}",
            serde_json::json!({"type": "stream_event", "event": {
                "type": "content_block_start", "index": 0,
                "content_block": {"type": "thinking"},
            }})
        );
        for _ in 0..5 {
            println!(
                "{}",
                serde_json::json!({"type": "stream_event", "event": {
                    "type": "content_block_delta", "index": 0,
                    "delta": {"type": "thinking_delta", "thinking": "hmm"},
                }})
            );
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
    }
    if mode == "stream_garbage" {
        println!("this is not json");
        println!("{{\"type\":\"stream_event\",\"event\":");
        println!("{{\"type\":\"stream_event\",\"event\":{{\"type\":\"message_stop\"}}}}");
        println!(
            "{}",
            serde_json::json!({"type": "stream_event", "event": {
                "type": "content_block_delta",
                "delta": {"type": "input_json_delta", "partial_json": 42},
            }})
        );
    }
    // T-766: the model writes the answer JSON itself as a text block, in small
    // pieces, and (`stream_text_envelope`) then gives it again as the
    // structured-output tool call.
    if mode == "stream_text_envelope" || mode == "stream_text_only" {
        // The value's Display is its JSON, quotes and escapes included.
        let written = format!("{{\"text\": {}, \"calls\": []}}", answer["text"]);
        let block = |index: u64, kind: &str| {
            println!(
                "{}",
                serde_json::json!({"type": "stream_event", "event": {
                    "type": "content_block_start", "index": index,
                    "content_block": {"type": kind},
                }})
            );
        };
        block(0, "text");
        let mut at = 0;
        while at < written.len() {
            let mut end = (at + 5).min(written.len());
            while !written.is_char_boundary(end) {
                end += 1;
            }
            println!(
                "{}",
                serde_json::json!({"type": "stream_event", "event": {
                    "type": "content_block_delta", "index": 0,
                    "delta": {"type": "text_delta", "text": &written[at..end]},
                }})
            );
            at = end;
        }
        if mode == "stream_text_only" {
            return;
        }
        block(1, "tool_use");
        println!(
            "{}",
            serde_json::json!({"type": "stream_event", "event": {
                "type": "content_block_delta", "index": 1,
                "delta": {"type": "input_json_delta", "partial_json": answer.to_string()},
            }})
        );
        return;
    }
    let whole = if mode == "stream_mismatch" {
        serde_json::json!({"text": "Draft answer.", "calls": []}).to_string()
    } else {
        answer.to_string()
    };
    // Three quarters in: the first line already holds part of the text value.
    let mut cut = whole.len() * 3 / 4;
    while !whole.is_char_boundary(cut) {
        cut += 1;
    }
    println!("{}", delta(&whole[..cut]));
    if mode == "stream" {
        std::thread::sleep(std::time::Duration::from_millis(1200));
    }
    println!("{}", delta(&whole[cut..]));
}

fn first_tool(schema: &str) -> String {
    serde_json::from_str::<serde_json::Value>(schema)
        .ok()
        .and_then(|schema| {
            schema["properties"]["calls"]["items"]["properties"]["name"]["enum"][0]
                .as_str()
                .map(str::to_owned)
        })
        .unwrap_or_default()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = mode();
    match args.first().map(String::as_str) {
        Some("--version") => {
            if mode == "hang" {
                std::thread::sleep(std::time::Duration::from_secs(30));
            }
            println!("9.8.7 (Fake)");
            return;
        }
        Some("auth") => {
            println!("{{\"loggedIn\": {}}}", mode != "signed_out");
            return;
        }
        Some("models") => {
            if mode == "signed_out" {
                eprintln!("You are not signed in. Run agy to sign in.");
                std::process::exit(1);
            }
            println!("Fetching available models...\nfake-model-high\tFake Model (High)\nfake-model-low\tFake Model (Low)");
            return;
        }
        _ => {}
    }
    let agy = args.iter().any(|arg| arg == "--input-format");
    let mut input = String::new();
    let _ = std::io::stdin().read_to_string(&mut input);
    let prompt = if agy {
        serde_json::from_str::<serde_json::Value>(input.lines().next().unwrap_or_default())
            .ok()
            .and_then(|line| line["message"]["content"].as_str().map(str::to_owned))
            .unwrap_or_default()
    } else {
        input.clone()
    };
    let schema = after(&args, "--json-schema").unwrap_or_default();
    if prompt.contains("FAKE_NATIVE") && !agy {
        // T-935: a model that calls an offered tool as its own. Claude Code
        // answers "No such tool", and the model would only go on from there.
        println!(
            "{}",
            serde_json::json!({"type": "assistant", "message": {"content": [
                {"type": "text", "text": "I'll look first."}]}})
        );
        println!(
            "{}",
            serde_json::json!({"type": "assistant", "message": {
                "content": [{"type": "tool_use", "id": "toolu_1", "name": first_tool(&schema),
                    "input": {"q": "native"}}],
                "usage": {"input_tokens": 3, "cache_read_input_tokens": 20, "output_tokens": 5},
            }})
        );
        println!(
            "{}",
            serde_json::json!({"type": "user", "message": {"content": [{
                "type": "tool_result", "is_error": true, "tool_use_id": "toolu_1",
                "content": "<tool_use_error>Error: No such tool available</tool_use_error>",
            }]}})
        );
        std::thread::sleep(std::time::Duration::from_secs(30));
    }
    let structured = if prompt.contains("FAKE_CALL") {
        serde_json::json!({"text": "Calling.", "calls": [{"name": first_tool(&schema), "arguments": {"q": "fake"}}]})
    } else if prompt.contains("FAKE_BADARGS") {
        serde_json::json!({"text": "", "calls": [{"name": first_tool(&schema), "arguments": "nope"}]})
    } else if prompt.contains("FAKE_ECHO") {
        let system = after(&args, "--system-prompt-file")
            .and_then(|path| std::fs::read_to_string(path).ok())
            .unwrap_or_default();
        let agent = std::fs::read_to_string(".agents/agents/zephium-model.md").unwrap_or_default();
        let env: Vec<String> = std::env::vars().map(|(name, _)| name).collect();
        let cwd = std::env::current_dir().unwrap_or_default();
        serde_json::json!({"text": serde_json::json!({
            "args": args, "system": system, "agent": agent, "env": env,
            "cwd": cwd, "prompt_in_argv": args.iter().any(|arg| arg.contains("FAKE_ECHO")),
        }).to_string()})
    } else if prompt.contains("FAKE_SLEEP") {
        std::thread::sleep(std::time::Duration::from_secs(30));
        serde_json::json!({"text": "late"})
    } else if prompt.contains("FAKE_HUGE") {
        let chunk = "x".repeat(1024 * 1024);
        for _ in 0..10 {
            print!("{chunk}");
        }
        return;
    } else if prompt.contains("FAKE_GARBAGE") {
        println!("this is not json");
        return;
    } else {
        serde_json::json!({"text": "Hello from the fake.", "calls": []})
    };
    let failure = if prompt.contains("FAKE_LIMIT") {
        Some("Claude AI usage limit reached|1760000000 RESOURCE_EXHAUSTED")
    } else if prompt.contains("FAKE_LOGIN") {
        Some("Not logged in. Please run /login")
    } else {
        None
    };
    if agy {
        let result = match failure {
            Some(error) => {
                serde_json::json!({"status": "ERROR", "error": error, "finished_reason": "error"})
            }
            None => serde_json::json!({
                "status": "SUCCESS", "structured_output": structured,
                "usage": {"input_tokens": 50, "output_tokens": 7, "thinking_tokens": 3, "cache_read_tokens": 20},
            }),
        };
        println!(
            "{}",
            serde_json::json!({"event": "init", "init": {"tools": []}})
        );
        println!(
            "{}",
            serde_json::json!({"event": "result", "result": result})
        );
    } else {
        if mode.starts_with("stream") {
            stream_lines(&mode, &structured);
        }
        let result = match failure {
            Some(error) => {
                serde_json::json!({"type": "result", "subtype": "success", "is_error": true, "result": error})
            }
            None => serde_json::json!({
                "type": "result", "subtype": "success", "is_error": false, "result": "",
                "structured_output": structured,
                "usage": {"input_tokens": 10, "cache_creation_input_tokens": 2, "cache_read_input_tokens": 30, "output_tokens": 4},
                "total_cost_usd": 0.01,
            }),
        };
        println!("{result}");
    }
    if failure.is_some() {
        std::process::exit(1);
    }
}
