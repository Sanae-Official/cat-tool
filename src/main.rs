mod mcp;
mod tools;

use serde_json::{json, Value};
use std::env;
use std::fs;
use std::process;

fn print_help() {
    println!(
        "cat-tool {} — Dual-mode Windows CLI + MCP stdio server

MODES:
  cat-tool --mcp
      Run as a standard MCP stdio JSON-RPC 2.0 server (for gemini-pc-agent).

  cat-tool call-json <request.json>
      Execute any tool from a JSON file: {{\"tool\": \"...\", \"arguments\": {{...}}}}

  cat-tool exec [--cwd <dir>] [--timeout <sec>] -- <program> [args...]
      Run a binary directly via CreateProcessW with UTF-8 env.

  cat-tool py [--cwd <dir>] [--timeout <sec>] [--python <exe>] <script.py> [args...]
      Run a Python script with PYTHONUTF8=1 and unbuffered output.

  cat-tool git [--cwd <dir>] <status|diff|log|add|commit|push|branch|raw> [args...]
      Run UTF-8 safe git commands (use -m <msg> for commit).

  cat-tool read <path> [--start <line>] [--end <line>] [--tail <lines>]
      Read a line slice or tail with UTF-8/GBK auto-decoding.

  cat-tool write <path> [--content <text> | --from-file <src>] [--append]
      Write UTF-8 (no BOM) text to a file.

  cat-tool search <path> <pattern> [--regex] [--case-sensitive] [--max-matches <n>]
      Fast recursive text/regex search.

  cat-tool render-pptx <input.pptx> [--out-dir <dir>] [--engine auto|wps|libreoffice] [--pages 1,2,15] [--scale 1.5] [--soffice <exe>] [--python <exe>] [--timeout <sec>]
      Headless PPTX to PNG renderer (WPS COM primary + LibreOffice/pypdfium2 fallback).",
        env!("CARGO_PKG_VERSION")
    );
}

fn emit_and_exit(res: Result<Value, String>) -> ! {
    match res {
        Ok(val) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&val).unwrap_or_else(|_| val.to_string())
            );
            let ok = val.get("ok").and_then(|b| b.as_bool()).unwrap_or(true);
            process::exit(if ok { 0 } else { 1 });
        }
        Err(e) => {
            eprintln!("{}", json!({ "ok": false, "error": e }));
            process::exit(2);
        }
    }
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        print_help();
        return;
    }
    if args[0] == "-V" || args[0] == "--version" {
        println!("cat-tool {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args[0] == "--mcp" {
        mcp::run_stdio_server();
        return;
    }

    match args[0].as_str() {
        "call-json" => {
            if args.len() < 2 {
                emit_and_exit(Err("Usage: cat-tool call-json <request.json>".to_string()));
            }
            let raw = match fs::read_to_string(&args[1]) {
                Ok(s) => s,
                Err(e) => emit_and_exit(Err(format!("Failed to read '{}': {}", args[1], e))),
            };
            let req: Value = match serde_json::from_str(&raw) {
                Ok(v) => v,
                Err(e) => emit_and_exit(Err(format!("Invalid JSON in '{}': {}", args[1], e))),
            };
            let tool = req.get("tool").and_then(|t| t.as_str()).unwrap_or("");
            let tool_args = req
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            emit_and_exit(tools::dispatch(tool, &tool_args));
        }
        "exec" => {
            let mut cwd: Option<String> = None;
            let mut timeout_sec: u64 = 120;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--cwd" if i + 1 < args.len() => {
                        cwd = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--timeout" if i + 1 < args.len() => {
                        timeout_sec = args[i + 1].parse().unwrap_or(120);
                        i += 2;
                    }
                    "--" => {
                        i += 1;
                        break;
                    }
                    _ => break,
                }
            }
            if i >= args.len() {
                emit_and_exit(Err("Usage: cat-tool exec [--cwd <dir>] [--timeout <sec>] -- <program> [args...]".to_string()));
            }
            let program = &args[i];
            let cmd_args: Vec<String> = args[i + 1..].to_vec();
            let payload = json!({
                "program": program,
                "args": cmd_args,
                "cwd": cwd,
                "timeout_sec": timeout_sec
            });
            emit_and_exit(tools::dispatch("exec_process", &payload));
        }
        "py" => {
            let mut cwd: Option<String> = None;
            let mut python: Option<String> = None;
            let mut timeout_sec: u64 = 300;
            let mut i = 1;
            while i < args.len() {
                match args[i].as_str() {
                    "--cwd" if i + 1 < args.len() => {
                        cwd = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--python" if i + 1 < args.len() => {
                        python = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--timeout" if i + 1 < args.len() => {
                        timeout_sec = args[i + 1].parse().unwrap_or(300);
                        i += 2;
                    }
                    _ => break,
                }
            }
            if i >= args.len() {
                emit_and_exit(Err("Usage: cat-tool py [--cwd <dir>] [--timeout <sec>] [--python <exe>] <script.py> [args...]".to_string()));
            }
            let script = &args[i];
            let script_args: Vec<String> = args[i + 1..].to_vec();
            let mut payload = json!({
                "script": script,
                "args": script_args,
                "cwd": cwd,
                "timeout_sec": timeout_sec
            });
            if let Some(py) = python {
                payload["python"] = json!(py);
            }
            emit_and_exit(tools::dispatch("run_python", &payload));
        }
        "git" => {
            let mut cwd = env::current_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_else(|_| ".".to_string());
            let mut i = 1;
            while i < args.len() {
                if args[i] == "--cwd" && i + 1 < args.len() {
                    cwd = args[i + 1].clone();
                    i += 2;
                } else {
                    break;
                }
            }
            if i >= args.len() {
                emit_and_exit(Err("Usage: cat-tool git [--cwd <dir>] <action> [args...]".to_string()));
            }
            let action = args[i].clone();
            let rest = &args[i + 1..];
            let mut message: Option<String> = None;
            let mut extra: Vec<String> = Vec::new();
            let mut j = 0;
            while j < rest.len() {
                if action == "commit" && (rest[j] == "-m" || rest[j] == "--message") && j + 1 < rest.len() {
                    message = Some(rest[j + 1].clone());
                    j += 2;
                } else {
                    extra.push(rest[j].clone());
                    j += 1;
                }
            }
            let payload = json!({
                "action": action,
                "cwd": cwd,
                "message": message,
                "args": extra
            });
            emit_and_exit(tools::dispatch("git_ops", &payload));
        }
        "read" => {
            if args.len() < 2 {
                emit_and_exit(Err("Usage: cat-tool read <path> [--start <n>] [--end <n>] [--tail <n>]".to_string()));
            }
            let path = &args[1];
            let mut payload = json!({ "path": path });
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--start" if i + 1 < args.len() => {
                        if let Ok(n) = args[i + 1].parse::<u64>() {
                            payload["start_line"] = json!(n);
                        }
                        i += 2;
                    }
                    "--end" if i + 1 < args.len() => {
                        if let Ok(n) = args[i + 1].parse::<u64>() {
                            payload["end_line"] = json!(n);
                        }
                        i += 2;
                    }
                    "--tail" if i + 1 < args.len() => {
                        if let Ok(n) = args[i + 1].parse::<u64>() {
                            payload["tail_lines"] = json!(n);
                        }
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            emit_and_exit(tools::dispatch("read_file_slice", &payload));
        }
        "write" => {
            if args.len() < 2 {
                emit_and_exit(Err("Usage: cat-tool write <path> [--content <text> | --from-file <src>] [--append]".to_string()));
            }
            let path = &args[1];
            let mut content: Option<String> = None;
            let mut append = false;
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--content" if i + 1 < args.len() => {
                        content = Some(args[i + 1].clone());
                        i += 2;
                    }
                    "--from-file" if i + 1 < args.len() => {
                        match fs::read(&args[i + 1]) {
                            Ok(b) => content = Some(tools::decode_bytes(&b)),
                            Err(e) => emit_and_exit(Err(format!("Failed to read '{}': {}", args[i + 1], e))),
                        }
                        i += 2;
                    }
                    "--append" => {
                        append = true;
                        i += 1;
                    }
                    _ => i += 1,
                }
            }
            let content = match content {
                Some(c) => c,
                None => emit_and_exit(Err("write requires --content <text> or --from-file <src>".to_string())),
            };
            let payload = json!({
                "path": path,
                "content": content,
                "append": append
            });
            emit_and_exit(tools::dispatch("write_utf8", &payload));
        }
        "search" => {
            if args.len() < 3 {
                emit_and_exit(Err("Usage: cat-tool search <path> <pattern> [--regex] [--case-sensitive] [--max-matches <n>]".to_string()));
            }
            let mut is_regex = false;
            let mut case_insensitive = true;
            let mut max_matches: u64 = 100;
            let mut i = 3;
            while i < args.len() {
                match args[i].as_str() {
                    "--regex" => {
                        is_regex = true;
                        i += 1;
                    }
                    "--case-sensitive" => {
                        case_insensitive = false;
                        i += 1;
                    }
                    "--max-matches" if i + 1 < args.len() => {
                        max_matches = args[i + 1].parse().unwrap_or(100);
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            let payload = json!({
                "path": &args[1],
                "pattern": &args[2],
                "is_regex": is_regex,
                "case_insensitive": case_insensitive,
                "max_matches": max_matches
            });
            emit_and_exit(tools::dispatch("search_text", &payload));
        }
        "render-pptx" => {
            if args.len() < 2 {
                emit_and_exit(Err("Usage: cat-tool render-pptx <input.pptx> [--out-dir <dir>] [--engine auto|wps|libreoffice] [--pages 1,2,15] [--scale 1.5] [--soffice <exe>] [--python <exe>] [--timeout <sec>]".to_string()));
            }
            let mut payload = json!({ "pptx": &args[1] });
            let mut i = 2;
            while i < args.len() {
                match args[i].as_str() {
                    "--out-dir" if i + 1 < args.len() => {
                        payload["out_dir"] = json!(&args[i + 1]);
                        i += 2;
                    }
                    "--engine" if i + 1 < args.len() => {
                        payload["engine"] = json!(&args[i + 1]);
                        i += 2;
                    }
                    "--pages" if i + 1 < args.len() => {
                        let nums: Vec<u64> = args[i + 1]
                            .split(',')
                            .filter_map(|s| s.trim().parse::<u64>().ok())
                            .collect();
                        payload["pages"] = json!(nums);
                        i += 2;
                    }
                    "--scale" if i + 1 < args.len() => {
                        if let Ok(sc) = args[i + 1].parse::<f64>() {
                            payload["scale"] = json!(sc);
                        }
                        i += 2;
                    }
                    "--soffice" if i + 1 < args.len() => {
                        payload["soffice"] = json!(&args[i + 1]);
                        i += 2;
                    }
                    "--python" if i + 1 < args.len() => {
                        payload["python"] = json!(&args[i + 1]);
                        i += 2;
                    }
                    "--timeout" if i + 1 < args.len() => {
                        if let Ok(t) = args[i + 1].parse::<u64>() {
                            payload["timeout_sec"] = json!(t);
                        }
                        i += 2;
                    }
                    _ => i += 1,
                }
            }
            emit_and_exit(tools::dispatch("render_pptx", &payload));
        }
        other => emit_and_exit(Err(format!(
            "Unknown subcommand '{}'. Run 'cat-tool --help' for usage.",
            other
        ))),
    }
}
