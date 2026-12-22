import hashlib
import subprocess
import sys
import zipfile
from pathlib import Path

repo = Path(__file__).resolve().parent
exe_path = repo / "target" / "release" / "cat-tool.exe"
dist_dir = repo / "dist"
dist_dir.mkdir(parents=True, exist_ok=True)
zip_path = dist_dir / "cat-tool-v0.1.0-win-x64.zip"
sha_path = dist_dir / "SHA256SUMS.txt"

if not exe_path.exists():
    print(f"[ERROR] Missing binary: {exe_path}", file=sys.stderr)
    sys.exit(1)

# 1. Detect authenticated GitHub username and update README clone placeholder
gh_user = subprocess.run(
    ["gh", "api", "user", "--jq", ".login"],
    capture_output=True,
    text=True,
).stdout.strip()
if gh_user:
    readme_path = repo / "README.md"
    readme_txt = readme_path.read_text(encoding="utf-8")
    if "<your-username>" in readme_txt:
        readme_path.write_text(readme_txt.replace("<your-username>", gh_user), encoding="utf-8")
        print(f"[0/4] Updated README.md with GitHub user: {gh_user}")

# 2. Refresh one-click deployment zip
bundle_files = [
    (exe_path, "cat-tool.exe"),
    (repo / "install.bat", "install.bat"),
    (repo / "uninstall.bat", "uninstall.bat"),
    (repo / "register_mcp.py", "register_mcp.py"),
    (repo / "register-mcp.ps1", "register-mcp.ps1"),
    (repo / "mcp-config.example.json", "mcp-config.example.json"),
    (repo / "PROMPT_FOR_YOUR_CAT.md", "PROMPT_FOR_YOUR_CAT.md"),
    (repo / "README.md", "README.md"),
    (repo / "LICENSE", "LICENSE"),
]

with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED, compresslevel=9) as zf:
    for src, arcname in bundle_files:
        zf.write(src, arcname=arcname)

sha256 = hashlib.sha256(zip_path.read_bytes()).hexdigest()
sha_path.write_text(f"{sha256}  {zip_path.name}\n", encoding="utf-8")
print(f"[1/4] Packaged {zip_path.name} ({zip_path.stat().st_size} bytes, SHA256={sha256[:16]}...)")

# 3. Commit cleanly
if not (repo / ".git").exists():
    subprocess.run(["git", "init", "-b", "main"], cwd=repo, check=True)
subprocess.run(["git", "add", "-A"], cwd=repo, check=True)
status = subprocess.run(["git", "status", "--porcelain"], cwd=repo, capture_output=True, text=True, check=True).stdout.strip()
if status:
    subprocess.run(
        [
            "git", "commit", "-m",
            "feat: initial release of cat-tool v0.1.0 (dual-mode Rust CLI + MCP stdio, one-click installer) - 由基米猫猫更新",
        ],
        cwd=repo,
        check=True,
    )
    print("[2/4] Committed to local git repo.")
else:
    print("[2/4] Working tree already clean.")

# 4. Create GitHub repo & push
remote = subprocess.run(["git", "remote", "get-url", "origin"], cwd=repo, capture_output=True, text=True)
if remote.returncode != 0:
    print("[3/4] Creating public GitHub repo 'cat-tool' and pushing...")
    subprocess.run(
        [
            "gh", "repo", "create", "cat-tool",
            "--public",
            "--description", "Dual-mode Rust CLI + MCP stdio server for Windows AI assistants to bypass PowerShell quoting and encoding pitfalls",
            "--source", str(repo),
            "--remote", "origin",
            "--push",
        ],
        cwd=repo,
        check=True,
    )
else:
    print("[3/4] Pushing to existing origin...")
    subprocess.run(["git", "push", "-u", "origin", "main"], cwd=repo, check=True)

# 5. Publish GitHub Release v0.1.0 with zip + SHA256SUMS.txt
rel_notes = (
    "## cat-tool v0.1.0 一键部署包\n\n"
    "写给 Windows 下 AI 助手（和你家猫猫）的 Rust 本地执行底座：绕开 PowerShell 5.1 的 GBK 乱码与引号地狱，单文件 ~1.5 MB、零依赖、免管理员权限。\n\n"
    "### 一键安装\n"
    "1. 下载下方 `cat-tool-v0.1.0-win-x64.zip` 并解压；\n"
    "2. 双击 `install.bat`（自动安装到 `%LOCALAPPDATA%\\cat-tool` 并加入用户 PATH）；\n"
    "3. 把包里的 `PROMPT_FOR_YOUR_CAT.md` 复制发给你家 AI 助手即可开用！\n\n"
    "### 内置能力（CLI & MCP stdio 双模式）\n"
    "- `exec_process` / `run_python` / `git_ops` / `read_file_slice` / `write_utf8` / `search_text`\n"
    "- 支持 `call-json` 零转义调用与 `--mcp` 标准 MCP stdio 服务端\n\n"
    "*由基米猫猫更新*\n"
)
notes_file = dist_dir / "release_notes.md"
notes_file.write_text(rel_notes, encoding="utf-8")

rel_check = subprocess.run(["gh", "release", "view", "v0.1.0"], cwd=repo, capture_output=True, text=True)
if rel_check.returncode != 0:
    print("[4/4] Creating GitHub Release v0.1.0...")
    subprocess.run(
        [
            "gh", "release", "create", "v0.1.0",
            str(zip_path),
            str(sha_path),
            "--title", "cat-tool v0.1.0 (Win64 一键部署包)",
            "--notes-file", str(notes_file),
        ],
        cwd=repo,
        check=True,
    )
else:
    print("[4/4] Updating existing GitHub Release v0.1.0 assets...")
    subprocess.run(
        ["gh", "release", "upload", "v0.1.0", str(zip_path), str(sha_path), "--clobber"],
        cwd=repo,
        check=True,
    )

repo_url = subprocess.run(["gh", "repo", "view", "--json", "url", "--jq", ".url"], cwd=repo, capture_output=True, text=True).stdout.strip()
print(f"\n[DONE] Published: {repo_url}")
