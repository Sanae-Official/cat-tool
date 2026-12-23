use encoding_rs::GBK;
use regex::RegexBuilder;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs::{self, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

const DEFAULT_TIMEOUT_SEC: u64 = 120;
const DEFAULT_MAX_OUTPUT_BYTES: usize = 65_536;
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "__pycache__",
    "target",
    ".venv",
    "venv",
    "dist",
    "build",
    ".mypy_cache",
    ".pytest_cache",
];

pub fn tool_definitions() -> Value {
    json!([
        {
            "name": "exec_process",
            "description": "Execute a Windows executable directly via CreateProcessW without PowerShell/cmd shell parsing. Forces UTF-8 environment variables and enforces timeout and output caps.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "program": { "type": "string", "description": "Executable name or full path (e.g. 'python', 'git', 'rg')." },
                    "args": { "type": "array", "items": { "type": "string" }, "description": "Exact argument list passed verbatim without shell escaping." },
                    "cwd": { "type": "string", "description": "Working directory path." },
                    "env": { "type": "object", "additionalProperties": { "type": "string" }, "description": "Optional extra environment variables." },
                    "timeout_sec": { "type": "integer", "description": "Timeout in seconds (default 120)." },
                    "max_output_bytes": { "type": "integer", "description": "Max bytes kept for stdout and stderr each (default 65536)." }
                },
                "required": ["program"]
            }
        },
        {
            "name": "run_python",
            "description": "Run a Python script directly with PYTHONUTF8=1 and PYTHONIOENCODING=utf-8, bypassing PowerShell.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "script": { "type": "string", "description": "Path to the .py script file." },
                    "args": { "type": "array", "items": { "type": "string" }, "description": "Arguments passed to the Python script." },
                    "cwd": { "type": "string", "description": "Working directory path." },
                    "python": { "type": "string", "description": "Python executable path (default 'python')." },
                    "timeout_sec": { "type": "integer", "description": "Timeout in seconds (default 300)." },
                    "max_output_bytes": { "type": "integer", "description": "Max bytes kept for stdout and stderr each (default 65536)." }
                },
                "required": ["script"]
            }
        },
        {
            "name": "git_ops",
            "description": "Run structured git operations (status, diff, log, add, commit, push, branch) with guaranteed UTF-8 arguments and output.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "action": { "type": "string", "enum": ["status", "diff", "log", "add", "commit", "push", "branch", "raw"], "description": "Git subcommand to run." },
                    "cwd": { "type": "string", "description": "Repository directory path." },
                    "message": { "type": "string", "description": "Commit message (used when action='commit')." },
                    "paths": { "type": "array", "items": { "type": "string" }, "description": "Optional file paths for add/diff/status." },
                    "args": { "type": "array", "items": { "type": "string" }, "description": "Additional raw git arguments." },
                    "timeout_sec": { "type": "integer", "description": "Timeout in seconds (default 120)." }
                },
                "required": ["action", "cwd"]
            }
        },
        {
            "name": "read_file_slice",
            "description": "Read a line range or tail of a text file with automatic UTF-8 / GBK decoding.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Path to the text file." },
                    "start_line": { "type": "integer", "description": "1-based inclusive start line." },
                    "end_line": { "type": "integer", "description": "1-based inclusive end line." },
                    "tail_lines": { "type": "integer", "description": "Read the last N lines (overrides start_line/end_line if set)." },
                    "max_bytes": { "type": "integer", "description": "Maximum bytes returned (default 65536)." }
                },
                "required": ["path"]
            }
        },
        {
            "name": "write_utf8",
            "description": "Write or append UTF-8 (no BOM) text to a file cleanly, creating parent directories if needed.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Target file path." },
                    "content": { "type": "string", "description": "UTF-8 text content to write." },
                    "create_dirs": { "type": "boolean", "description": "Create missing parent directories (default true)." },
                    "append": { "type": "boolean", "description": "Append instead of overwriting (default false)." }
                },
                "required": ["path", "content"]
            }
        },
        {
            "name": "search_text",
            "description": "Fast pure-Rust recursive text or regex search skipping .git, target, node_modules, and __pycache__.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": { "type": "string", "description": "Directory or single file path to search." },
                    "pattern": { "type": "string", "description": "Literal text or regular expression to match." },
                    "is_regex": { "type": "boolean", "description": "Treat pattern as regex (default false)." },
                    "case_insensitive": { "type": "boolean", "description": "Case-insensitive search (default true)." },
                    "max_matches": { "type": "integer", "description": "Maximum matches to return (default 100)." },
                    "max_depth": { "type": "integer", "description": "Maximum directory depth (default 12)." }
                },
                "required": ["path", "pattern"]
            }
        },
        {
            "name": "render_pptx",
            "description": "Headless PPTX to PNG slide renderer with dual engine: native WPS/PowerPoint COM (default in auto mode) and portable LibreOffice + pypdfium2 fallback.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "pptx": { "type": "string", "description": "Path to the input .pptx file." },
                    "out_dir": { "type": "string", "description": "Output directory for slide_XX.png (default: _preview_<stem> beside the PPTX)." },
                    "engine": { "type": "string", "enum": ["auto", "wps", "libreoffice"], "description": "Render engine: 'auto' (try WPS COM first, fallback to LibreOffice), 'wps', or 'libreoffice' (default 'auto')." },
                    "pages": { "type": "array", "items": { "type": "integer" }, "description": "Optional 1-based slide numbers to render (default: all slides)." },
                    "scale": { "type": "number", "description": "Render scale factor (default 1.5; ~1440x810 for 16:9)." },
                    "soffice": { "type": "string", "description": "Optional path to soffice.exe (LibreOffice fallback)." },
                    "python": { "type": "string", "description": "Optional Python executable path for pypdfium2 (default 'python')." },
                    "timeout_sec": { "type": "integer", "description": "Timeout in seconds for render steps (default 180)." }
                },
                "required": ["pptx"]
            }
        }
    ])
}

pub fn dispatch(name: &str, args: &Value) -> Result<Value, String> {
    match name {
        "exec_process" => tool_exec_process(args),
        "run_python" => tool_run_python(args),
        "git_ops" => tool_git_ops(args),
        "read_file_slice" => tool_read_file_slice(args),
        "write_utf8" => tool_write_utf8(args),
        "search_text" => tool_search_text(args),
        "render_pptx" => tool_render_pptx(args),
        _ => Err(format!("Unknown tool: {}", name)),
    }
}

pub fn decode_bytes(bytes: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    let (cow, _, had_errors) = GBK.decode(bytes);
    if !had_errors {
        cow.into_owned()
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

fn truncate_utf8(s: &str, max_bytes: usize) -> (String, bool) {
    if s.len() <= max_bytes {
        return (s.to_string(), false);
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    (s[..end].to_string(), true)
}

pub fn run_command_core(
    program: &str,
    args: &[String],
    cwd: Option<&str>,
    extra_env: Option<&HashMap<String, String>>,
    timeout_sec: u64,
    max_output_bytes: usize,
) -> Result<Value, String> {
    let start = Instant::now();
    let mut cmd = Command::new(program);
    cmd.args(args)
        .env("PYTHONUTF8", "1")
        .env("PYTHONIOENCODING", "utf-8")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    if let Some(dir) = cwd {
        if !dir.is_empty() {
            cmd.current_dir(dir);
        }
    }
    if let Some(envs) = extra_env {
        for (k, v) in envs {
            cmd.env(k, v);
        }
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn '{}': {}", program, e))?;

    let stdout_pipe = child.stdout.take();
    let stderr_pipe = child.stderr.take();

    let stdout_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = stdout_pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });

    let stderr_handle = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(mut pipe) = stderr_pipe {
            let _ = pipe.read_to_end(&mut buf);
        }
        buf
    });

    let deadline = start + Duration::from_secs(timeout_sec.max(1));
    let mut timed_out = false;
    let exit_code: Option<i32> = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status.code(),
            Ok(None) => {
                if Instant::now() >= deadline {
                    timed_out = true;
                    let _ = child.kill();
                    let _ = child.wait();
                    break None;
                }
                thread::sleep(Duration::from_millis(20));
            }
            Err(e) => {
                let _ = child.kill();
                return Err(format!("Error waiting for '{}': {}", program, e));
            }
        }
    };

    let stdout_bytes = stdout_handle.join().unwrap_or_default();
    let stderr_bytes = stderr_handle.join().unwrap_or_default();

    let stdout_decoded = decode_bytes(&stdout_bytes);
    let stderr_decoded = decode_bytes(&stderr_bytes);

    let (stdout_text, stdout_truncated) = truncate_utf8(&stdout_decoded, max_output_bytes);
    let (stderr_text, stderr_truncated) = truncate_utf8(&stderr_decoded, max_output_bytes);

    let duration_ms = start.elapsed().as_millis() as u64;
    let ok = !timed_out && exit_code == Some(0);

    Ok(json!({
        "ok": ok,
        "exit_code": exit_code,
        "timed_out": timed_out,
        "duration_ms": duration_ms,
        "stdout": stdout_text,
        "stderr": stderr_text,
        "stdout_truncated": stdout_truncated,
        "stderr_truncated": stderr_truncated
    }))
}

fn get_str<'a>(v: &'a Value, key: &str) -> Option<&'a str> {
    v.get(key).and_then(|x| x.as_str())
}

fn get_string_vec(v: &Value, key: &str) -> Vec<String> {
    v.get(key)
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|item| item.as_str().map(|s| s.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

fn tool_exec_process(args: &Value) -> Result<Value, String> {
    let program = get_str(args, "program").ok_or("Missing required field: 'program'")?;
    let cmd_args = get_string_vec(args, "args");
    let cwd = get_str(args, "cwd");
    let timeout_sec = args
        .get("timeout_sec")
        .and_then(|x| x.as_u64())
        .unwrap_or(DEFAULT_TIMEOUT_SEC);
    let max_output_bytes = args
        .get("max_output_bytes")
        .and_then(|x| x.as_u64())
        .unwrap_or(DEFAULT_MAX_OUTPUT_BYTES as u64) as usize;

    let extra_env: Option<HashMap<String, String>> = args
        .get("env")
        .and_then(|x| x.as_object())
        .map(|obj| {
            obj.iter()
                .filter_map(|(k, v)| v.as_str().map(|s| (k.clone(), s.to_string())))
                .collect()
        });

    run_command_core(
        program,
        &cmd_args,
        cwd,
        extra_env.as_ref(),
        timeout_sec,
        max_output_bytes,
    )
}

fn tool_run_python(args: &Value) -> Result<Value, String> {
    let script = get_str(args, "script").ok_or("Missing required field: 'script'")?;
    let python = get_str(args, "python").unwrap_or("python");
    let cwd = get_str(args, "cwd");
    let timeout_sec = args
        .get("timeout_sec")
        .and_then(|x| x.as_u64())
        .unwrap_or(300);
    let max_output_bytes = args
        .get("max_output_bytes")
        .and_then(|x| x.as_u64())
        .unwrap_or(DEFAULT_MAX_OUTPUT_BYTES as u64) as usize;

    let mut full_args = vec!["-u".to_string(), script.to_string()];
    full_args.extend(get_string_vec(args, "args"));

    run_command_core(python, &full_args, cwd, None, timeout_sec, max_output_bytes)
}

fn tool_git_ops(args: &Value) -> Result<Value, String> {
    let action = get_str(args, "action").ok_or("Missing required field: 'action'")?;
    let cwd = get_str(args, "cwd").ok_or("Missing required field: 'cwd'")?;
    let timeout_sec = args
        .get("timeout_sec")
        .and_then(|x| x.as_u64())
        .unwrap_or(DEFAULT_TIMEOUT_SEC);
    let extra_args = get_string_vec(args, "args");
    let paths = get_string_vec(args, "paths");

    let mut git_args: Vec<String> = vec![
        "-c".to_string(),
        "core.quotepath=false".to_string(),
        "-c".to_string(),
        "i18n.commitEncoding=utf-8".to_string(),
        "-c".to_string(),
        "i18n.logOutputEncoding=utf-8".to_string(),
    ];

    match action {
        "status" => {
            git_args.push("status".to_string());
            if extra_args.is_empty() {
                git_args.push("-sb".to_string());
            } else {
                git_args.extend(extra_args);
            }
            if !paths.is_empty() {
                git_args.push("--".to_string());
                git_args.extend(paths);
            }
        }
        "diff" => {
            git_args.push("diff".to_string());
            git_args.extend(extra_args);
            if !paths.is_empty() {
                git_args.push("--".to_string());
                git_args.extend(paths);
            }
        }
        "log" => {
            git_args.push("log".to_string());
            if extra_args.is_empty() {
                git_args.extend([
                    "-n".to_string(),
                    "15".to_string(),
                    "--oneline".to_string(),
                ]);
            } else {
                git_args.extend(extra_args);
            }
        }
        "add" => {
            git_args.push("add".to_string());
            git_args.extend(extra_args);
            if paths.is_empty() && git_args.last().map(|s| s.as_str()) == Some("add") {
                return Err("git add requires 'paths' or 'args' (e.g. ['-A'])".to_string());
            }
            if !paths.is_empty() {
                git_args.push("--".to_string());
                git_args.extend(paths);
            }
        }
        "commit" => {
            let msg = get_str(args, "message")
                .ok_or("git commit requires 'message'")?;
            git_args.push("commit".to_string());
            git_args.push("-m".to_string());
            git_args.push(msg.to_string());
            git_args.extend(extra_args);
        }
        "push" => {
            git_args.push("push".to_string());
            git_args.extend(extra_args);
        }
        "branch" => {
            git_args.push("branch".to_string());
            git_args.extend(extra_args);
        }
        "raw" => {
            if extra_args.is_empty() {
                return Err("git raw requires non-empty 'args'".to_string());
            }
            git_args.extend(extra_args);
        }
        other => return Err(format!("Unsupported git action: {}", other)),
    }

    run_command_core(
        "git",
        &git_args,
        Some(cwd),
        None,
        timeout_sec,
        DEFAULT_MAX_OUTPUT_BYTES,
    )
}

fn tool_read_file_slice(args: &Value) -> Result<Value, String> {
    let path = get_str(args, "path").ok_or("Missing required field: 'path'")?;
    let max_bytes = args
        .get("max_bytes")
        .and_then(|x| x.as_u64())
        .unwrap_or(DEFAULT_MAX_OUTPUT_BYTES as u64) as usize;

    let raw = fs::read(path).map_err(|e| format!("Failed to read '{}': {}", path, e))?;
    let text = decode_bytes(&raw);
    let lines: Vec<&str> = text.lines().collect();
    let total_lines = lines.len();

    let (start_idx, end_idx) = if let Some(tail) = args.get("tail_lines").and_then(|x| x.as_u64()) {
        let t = tail as usize;
        let s = total_lines.saturating_sub(t);
        (s, total_lines)
    } else {
        let s = args
            .get("start_line")
            .and_then(|x| x.as_u64())
            .map(|n| n.saturating_sub(1) as usize)
            .unwrap_or(0)
            .min(total_lines);
        let e = args
            .get("end_line")
            .and_then(|x| x.as_u64())
            .map(|n| (n as usize).min(total_lines))
            .unwrap_or(total_lines);
        (s, e.max(s))
    };

    let joined = lines[start_idx..end_idx].join("\n");
    let (content, truncated) = truncate_utf8(&joined, max_bytes);

    Ok(json!({
        "ok": true,
        "path": path,
        "total_lines": total_lines,
        "start_line": if total_lines == 0 { 0 } else { start_idx + 1 },
        "end_line": end_idx,
        "truncated": truncated,
        "content": content
    }))
}

fn tool_write_utf8(args: &Value) -> Result<Value, String> {
    let path_str = get_str(args, "path").ok_or("Missing required field: 'path'")?;
    let content = get_str(args, "content").ok_or("Missing required field: 'content'")?;
    let create_dirs = args
        .get("create_dirs")
        .and_then(|x| x.as_bool())
        .unwrap_or(true);
    let append = args
        .get("append")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);

    let path = Path::new(path_str);
    if create_dirs {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("Failed to create parent dirs for '{}': {}", path_str, e))?;
            }
        }
    }

    let bytes = content.as_bytes();
    if append {
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(|e| format!("Failed to open '{}' for append: {}", path_str, e))?;
        f.write_all(bytes)
            .map_err(|e| format!("Failed to append to '{}': {}", path_str, e))?;
    } else {
        let tmp_name = format!(
            "{}.cat_tmp_{}",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("file"),
            std::process::id()
        );
        let tmp_path = path.with_file_name(tmp_name);
        fs::write(&tmp_path, bytes)
            .map_err(|e| format!("Failed to write temp file for '{}': {}", path_str, e))?;
        if let Err(_) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            fs::write(path, bytes)
                .map_err(|e| format!("Failed to write '{}': {}", path_str, e))?;
        }
    }

    Ok(json!({
        "ok": true,
        "path": path_str,
        "bytes_written": bytes.len(),
        "append": append
    }))
}

fn tool_search_text(args: &Value) -> Result<Value, String> {
    let root_str = get_str(args, "path").ok_or("Missing required field: 'path'")?;
    let pattern = get_str(args, "pattern").ok_or("Missing required field: 'pattern'")?;
    let is_regex = args
        .get("is_regex")
        .and_then(|x| x.as_bool())
        .unwrap_or(false);
    let case_insensitive = args
        .get("case_insensitive")
        .and_then(|x| x.as_bool())
        .unwrap_or(true);
    let max_matches = args
        .get("max_matches")
        .and_then(|x| x.as_u64())
        .unwrap_or(100) as usize;
    let max_depth = args
        .get("max_depth")
        .and_then(|x| x.as_u64())
        .unwrap_or(12) as usize;

    let regex_pat = if is_regex {
        Some(
            RegexBuilder::new(pattern)
                .case_insensitive(case_insensitive)
                .build()
                .map_err(|e| format!("Invalid regex '{}': {}", pattern, e))?,
        )
    } else {
        None
    };
    let needle_lower = if !is_regex && case_insensitive {
        pattern.to_lowercase()
    } else {
        String::new()
    };

    let mut matches: Vec<Value> = Vec::new();
    let mut files_scanned: usize = 0;
    let mut stack: Vec<(PathBuf, usize)> = vec![(PathBuf::from(root_str), 0)];

    while let Some((curr, depth)) = stack.pop() {
        if matches.len() >= max_matches {
            break;
        }
        let meta = match fs::metadata(&curr) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.is_dir() {
            if depth >= max_depth {
                continue;
            }
            if let Ok(entries) = fs::read_dir(&curr) {
                for entry in entries.flatten() {
                    let p = entry.path();
                    if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                        if SKIP_DIRS.contains(&name) {
                            continue;
                        }
                    }
                    stack.push((p, depth + 1));
                }
            }
        } else if meta.is_file() {
            if meta.len() > 4 * 1024 * 1024 {
                continue;
            }
            let bytes = match fs::read(&curr) {
                Ok(b) => b,
                Err(_) => continue,
            };
            if bytes.iter().take(4096).any(|&b| b == 0) {
                continue;
            }
            files_scanned += 1;
            let text = decode_bytes(&bytes);
            let file_str = curr.to_string_lossy().to_string();
            for (idx, line) in text.lines().enumerate() {
                let hit = if let Some(ref re) = regex_pat {
                    re.is_match(line)
                } else if case_insensitive {
                    line.to_lowercase().contains(&needle_lower)
                } else {
                    line.contains(pattern)
                };
                if hit {
                    let (snippet, _) = truncate_utf8(line, 400);
                    matches.push(json!({
                        "file": file_str,
                        "line": idx + 1,
                        "text": snippet
                    }));
                    if matches.len() >= max_matches {
                        break;
                    }
                }
            }
        }
    }

    let capped = matches.len() >= max_matches;
    Ok(json!({
        "ok": true,
        "files_scanned": files_scanned,
        "match_count": matches.len(),
        "capped": capped,
        "matches": matches
    }))
}

fn find_soffice(explicit: Option<&str>) -> Result<PathBuf, String> {
    if let Some(p) = explicit {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Ok(pb);
        }
        return Err(format!("Specified soffice not found: {}", p));
    }
    if let Ok(env_p) = std::env::var("CAT_TOOL_SOFFICE") {
        let pb = PathBuf::from(&env_p);
        if pb.exists() {
            return Ok(pb);
        }
    }
    let candidates = [
        r"F:\AI模型\工具\LibreOffice\program\soffice.exe",
        r"C:\Program Files\LibreOffice\program\soffice.exe",
        r"C:\Program Files (x86)\LibreOffice\program\soffice.exe",
    ];
    for c in candidates {
        let pb = PathBuf::from(c);
        if pb.exists() {
            return Ok(pb);
        }
    }
    Err("LibreOffice soffice.exe not found. Pass --soffice or set CAT_TOOL_SOFFICE.".to_string())
}

fn path_to_file_uri(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    if s.starts_with('/') {
        format!("file://{}", s)
    } else {
        format!("file:///{}", s)
    }
}

fn clean_abs_path(p: &Path) -> String {
    let abs = fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let s = abs.to_string_lossy().to_string();
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_string()
}

fn render_pptx_via_wps(
    pptx_path: &Path,
    out_dir: &Path,
    pages: &[u64],
    scale: f64,
    timeout_sec: u64,
) -> Result<Value, String> {
    if !cfg!(windows) {
        return Err("WPS COM engine is only supported on Windows.".to_string());
    }
    let abs_pptx = clean_abs_path(pptx_path);
    let abs_out = clean_abs_path(out_dir);
    let pages_csv = pages
        .iter()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join(",");

    let ps_script = r#"$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$OutputEncoding = [System.Text.Encoding]::UTF8
$pptx = $env:CAT_WPS_PPTX
$outDir = $env:CAT_WPS_OUT_DIR
$pagesCsv = $env:CAT_WPS_PAGES
$scale = [double]$env:CAT_WPS_SCALE
$app = $null
$progUsed = $null
$lastErr = ''
foreach ($prog in @('Kwpp.Application', 'KWPP.Application', 'PowerPoint.Application')) {
    try {
        $app = New-Object -ComObject $prog
        $progUsed = $prog
        break
    } catch {
        $lastErr = "$prog : $($_.Exception.Message)"
    }
}
if ($null -eq $app) {
    throw "No WPS/PowerPoint COM server available ($lastErr)"
}
$pres = $null
try {
    $pres = $app.Presentations.Open($pptx, -1, 0, 0)
    $total = [int]$pres.Slides.Count
    $sw = [double]$pres.PageSetup.SlideWidth
    $sh = [double]$pres.PageSetup.SlideHeight
    if ($sw -le 0 -or $sh -le 0) { $sw = 960.0; $sh = 540.0 }
    $w = [int][Math]::Max(320, [Math]::Round($sw * $scale))
    $h = [int][Math]::Max(180, [Math]::Round($sh * $scale))
    if ($pagesCsv -and $pagesCsv.Trim().Length -gt 0) {
        $target = @($pagesCsv.Split(',') | ForEach-Object { $_.Trim() } | Where-Object { $_ -match '^\d+$' } | ForEach-Object { [int]$_ } | Sort-Object -Unique)
    } else {
        $target = @(1..$total)
    }
    $slides = New-Object System.Collections.ArrayList
    foreach ($pno in $target) {
        if ($pno -ge 1 -and $pno -le $total) {
            $name = ('slide_{0:D2}.png' -f $pno)
            $outPng = Join-Path $outDir $name
            $pres.Slides.Item($pno).Export($outPng, 'PNG', $w, $h)
            $fi = Get-Item -LiteralPath $outPng
            [void]$slides.Add([ordered]@{
                page = $pno
                path = $outPng
                width = $w
                height = $h
                bytes = [int64]$fi.Length
            })
        }
    }
    $res = [ordered]@{
        prog_id = $progUsed
        total_pages = $total
        slides = $slides
    }
    Write-Output ($res | ConvertTo-Json -Compress -Depth 5)
} finally {
    if ($null -ne $pres) { try { $pres.Close() } catch {} }
    if ($null -ne $app) {
        try { $app.Quit() } catch {}
        try { [System.Runtime.InteropServices.Marshal]::ReleaseComObject($app) | Out-Null } catch {}
    }
}"#;

    let mut env = HashMap::new();
    env.insert("CAT_WPS_PPTX".to_string(), abs_pptx);
    env.insert("CAT_WPS_OUT_DIR".to_string(), abs_out);
    env.insert("CAT_WPS_PAGES".to_string(), pages_csv);
    env.insert("CAT_WPS_SCALE".to_string(), format!("{}", scale));

    let ps_args = vec![
        "-NoProfile".to_string(),
        "-NonInteractive".to_string(),
        "-ExecutionPolicy".to_string(),
        "Bypass".to_string(),
        "-Command".to_string(),
        ps_script.to_string(),
    ];

    let ps_val = run_command_core(
        "powershell.exe",
        &ps_args,
        None,
        Some(&env),
        timeout_sec,
        DEFAULT_MAX_OUTPUT_BYTES,
    )?;

    if !ps_val.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
        return Err(format!(
            "WPS COM render failed: {}",
            ps_val.get("stderr").and_then(|s| s.as_str()).unwrap_or("").trim()
        ));
    }

    let stdout_str = ps_val.get("stdout").and_then(|s| s.as_str()).unwrap_or("").trim();
    let json_line = stdout_str
        .lines()
        .rev()
        .find(|l| l.trim_start().starts_with('{'))
        .unwrap_or(stdout_str);
    let parsed: Value = serde_json::from_str(json_line)
        .map_err(|e| format!("Failed to parse WPS renderer JSON ({}): {}", e, stdout_str))?;

    let slides = match parsed.get("slides") {
        Some(v) if v.is_array() => v.clone(),
        Some(v) if v.is_object() => json!([v.clone()]),
        _ => json!([]),
    };
    let rendered_count = slides.as_array().map(|a| a.len()).unwrap_or(0);

    Ok(json!({
        "engine": "wps",
        "prog_id": parsed.get("prog_id").and_then(|v| v.as_str()).unwrap_or("Kwpp.Application"),
        "total_pages": parsed.get("total_pages").and_then(|v| v.as_u64()).unwrap_or(0),
        "rendered_count": rendered_count,
        "slides": slides
    }))
}

fn tool_render_pptx(args: &Value) -> Result<Value, String> {
    let start = Instant::now();
    let pptx_str = get_str(args, "pptx").ok_or("Missing required field: 'pptx'")?;
    let pptx_path = PathBuf::from(pptx_str);
    if !pptx_path.exists() {
        return Err(format!("PPTX not found: {}", pptx_str));
    }
    let engine = get_str(args, "engine").unwrap_or("auto").to_lowercase();
    let scale = args.get("scale").and_then(|x| x.as_f64()).unwrap_or(1.5);
    let timeout_sec = args.get("timeout_sec").and_then(|x| x.as_u64()).unwrap_or(180);

    let stem = pptx_path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("slides");
    let out_dir = match get_str(args, "out_dir") {
        Some(d) if !d.is_empty() => PathBuf::from(d),
        _ => pptx_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join(format!("_preview_{}", stem)),
    };
    fs::create_dir_all(&out_dir)
        .map_err(|e| format!("Failed to create out_dir '{}': {}", out_dir.display(), e))?;

    let pages: Vec<u64> = args
        .get("pages")
        .and_then(|x| x.as_array())
        .map(|arr| arr.iter().filter_map(|v| v.as_u64()).collect())
        .unwrap_or_default();

    let mut wps_fallback_reason: Option<String> = None;
    if engine == "wps" || engine == "auto" {
        match render_pptx_via_wps(&pptx_path, &out_dir, &pages, scale, timeout_sec) {
            Ok(mut wps_res) => {
                if let Some(obj) = wps_res.as_object_mut() {
                    obj.insert("ok".to_string(), json!(true));
                    obj.insert("pptx".to_string(), json!(pptx_str));
                    obj.insert("out_dir".to_string(), json!(out_dir.to_string_lossy()));
                    obj.insert("duration_ms".to_string(), json!(start.elapsed().as_millis() as u64));
                }
                return Ok(wps_res);
            }
            Err(e) => {
                if engine == "wps" {
                    return Err(e);
                }
                wps_fallback_reason = Some(e);
            }
        }
    } else if engine != "libreoffice" {
        return Err(format!("Unsupported engine '{}'. Expected 'auto', 'wps', or 'libreoffice'.", engine));
    }

    let soffice = find_soffice(get_str(args, "soffice"))?;
    let python = get_str(args, "python").unwrap_or("python");

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp_root = std::env::temp_dir().join(format!("cat_lo_{}_{}", std::process::id(), stamp));
    let prof_dir = tmp_root.join("profile");
    let pdf_dir = tmp_root.join("pdf");
    fs::create_dir_all(&pdf_dir)
        .map_err(|e| format!("Failed to create temp pdf dir: {}", e))?;

    let prof_arg = format!("-env:UserInstallation={}", path_to_file_uri(&prof_dir));
    let lo_args = vec![
        prof_arg,
        "--headless".to_string(),
        "--nologo".to_string(),
        "--nodefault".to_string(),
        "--nofirststartwizard".to_string(),
        "--convert-to".to_string(),
        "pdf".to_string(),
        "--outdir".to_string(),
        pdf_dir.to_string_lossy().to_string(),
        pptx_path.to_string_lossy().to_string(),
    ];

    let lo_res = run_command_core(
        &soffice.to_string_lossy(),
        &lo_args,
        None,
        None,
        timeout_sec,
        DEFAULT_MAX_OUTPUT_BYTES,
    );

    let lo_val = match lo_res {
        Ok(v) => v,
        Err(e) => {
            let _ = fs::remove_dir_all(&tmp_root);
            return Err(e);
        }
    };
    if !lo_val.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
        let _ = fs::remove_dir_all(&tmp_root);
        return Err(format!(
            "LibreOffice conversion failed: {}",
            lo_val.get("stderr").and_then(|s| s.as_str()).unwrap_or("")
        ));
    }

    let mut pdf_path = pdf_dir.join(format!("{}.pdf", stem));
    if !pdf_path.exists() {
        if let Ok(entries) = fs::read_dir(&pdf_dir) {
            for entry in entries.flatten() {
                let p = entry.path();
                if p.extension().and_then(|e| e.to_str()) == Some("pdf") {
                    pdf_path = p;
                    break;
                }
            }
        }
    }
    if !pdf_path.exists() {
        let _ = fs::remove_dir_all(&tmp_root);
        return Err("No PDF generated by LibreOffice.".to_string());
    }

    let pages_csv = pages
        .iter()
        .map(|p| p.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let py_code = r#"import json, sys
from pathlib import Path
import pypdfium2 as pdfium
pdf_path, out_dir, scale, pages_csv = Path(sys.argv[1]), Path(sys.argv[2]), float(sys.argv[3]), sys.argv[4]
doc = pdfium.PdfDocument(str(pdf_path))
total = len(doc)
target = sorted(set(int(x) for x in pages_csv.split(',') if x.strip())) if pages_csv.strip() else list(range(1, total + 1))
slides = []
for pno in target:
    if 1 <= pno <= total:
        img = doc[pno - 1].render(scale=scale).to_pil()
        out_png = out_dir / f'slide_{pno:02d}.png'
        img.save(str(out_png))
        slides.append({'page': pno, 'path': str(out_png), 'width': img.width, 'height': img.height, 'bytes': out_png.stat().st_size})
doc.close()
print(json.dumps({'total_pages': total, 'slides': slides}, ensure_ascii=False))"#;

    let py_args = vec![
        "-u".to_string(),
        "-c".to_string(),
        py_code.to_string(),
        pdf_path.to_string_lossy().to_string(),
        out_dir.to_string_lossy().to_string(),
        format!("{}", scale),
        pages_csv,
    ];

    let py_res = run_command_core(
        python,
        &py_args,
        None,
        None,
        timeout_sec,
        DEFAULT_MAX_OUTPUT_BYTES,
    );
    let _ = fs::remove_dir_all(&tmp_root);

    let py_val = py_res?;
    if !py_val.get("ok").and_then(|b| b.as_bool()).unwrap_or(false) {
        return Err(format!(
            "pypdfium2 render failed: {}",
            py_val.get("stderr").and_then(|s| s.as_str()).unwrap_or("")
        ));
    }
    let stdout_str = py_val.get("stdout").and_then(|s| s.as_str()).unwrap_or("").trim();
    let parsed: Value = serde_json::from_str(stdout_str)
        .map_err(|e| format!("Failed to parse renderer JSON ({}): {}", e, stdout_str))?;
    let slides = parsed.get("slides").cloned().unwrap_or_else(|| json!([]));
    let rendered_count = slides.as_array().map(|a| a.len()).unwrap_or(0);

    let mut out = json!({
        "ok": true,
        "engine": "libreoffice",
        "pptx": pptx_str,
        "out_dir": out_dir.to_string_lossy(),
        "soffice": soffice.to_string_lossy(),
        "total_pages": parsed.get("total_pages").and_then(|v| v.as_u64()).unwrap_or(0),
        "rendered_count": rendered_count,
        "slides": slides,
        "duration_ms": start.elapsed().as_millis() as u64
    });
    if let Some(reason) = wps_fallback_reason {
        if let Some(obj) = out.as_object_mut() {
            obj.insert("wps_fallback_reason".to_string(), json!(reason));
        }
    }
    Ok(out)
}
