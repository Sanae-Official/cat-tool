import argparse
import json
import shutil
import sys
from datetime import datetime
from pathlib import Path


def main() -> int:
    parser = argparse.ArgumentParser(
        description="Safely merge cat-tool MCP entry into gemini-pc-agent mcp_servers.json."
    )
    parser.add_argument(
        "--agent-dir",
        default=r"F:\AI模型\工具\gemini-pc-agent",
        help="Path to gemini-pc-agent directory",
    )
    parser.add_argument(
        "--exe-path",
        default=r"D:\GIT\cat-tool\target\release\cat-tool.exe",
        help="Path to cat-tool.exe",
    )
    args = parser.parse_args()

    exe_path = Path(args.exe_path)
    if not exe_path.exists():
        print(f"ERROR: executable not found: {exe_path}", file=sys.stderr)
        return 1

    agent_dir = Path(args.agent_dir)
    if not agent_dir.exists():
        print(f"ERROR: agent directory not found: {agent_dir}", file=sys.stderr)
        return 1

    config_path = agent_dir / "mcp_servers.json"
    servers = []

    if config_path.exists():
        ts = datetime.now().strftime("%Y%m%d_%H%M%S")
        backup_path = config_path.with_name(f"{config_path.name}.bak.{ts}")
        shutil.copy2(config_path, backup_path)
        print(f"[Backup] Saved original config to: {backup_path}")

        raw = config_path.read_text(encoding="utf-8-sig").strip()
        if raw:
            parsed = json.loads(raw)
            existing = parsed.get("servers", [])
            if isinstance(existing, list):
                servers = [s for s in existing if s.get("id") != "cat-tool"]

    cat_entry = {
        "id": "cat-tool",
        "name": "Cat Local Rust Tool",
        "transport": "stdio",
        "command": str(exe_path),
        "args": ["--mcp"],
        "url": "",
        "headers": {},
        "env": {
            "PYTHONUTF8": "1",
            "PYTHONIOENCODING": "utf-8",
        },
        "enabled": True,
    }

    servers.append(cat_entry)
    output_text = json.dumps({"servers": servers}, ensure_ascii=False, indent=2) + "\n"
    config_path.write_text(output_text, encoding="utf-8")

    ids = [s.get("id") for s in servers]
    print(f"[OK] Updated {config_path} (UTF-8 without BOM). Active servers: {ids}")
    print("[Next] Restart gemini-pc-agent to load cat-tool.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
