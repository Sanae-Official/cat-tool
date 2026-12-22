# 喂给你家猫猫（AI 助手）的快速接入提示词

把下面这段话直接复制发给你家 AI 助手（Gemini / Claude / Codex / Cursor 等），它立刻就能用 `cat-tool` 替掉容易踩坑的 PowerShell 命令：

---

```text
我已经在 Windows 上装好了 cat-tool（位置：%LOCALAPPDATA%\cat-tool\cat-tool.exe，已加入用户 PATH）。
以后在本机跑命令、Python 脚本、Git、读大文件或搜文本时，请优先用 cat-tool，避免直接写复杂的 PowerShell 引号和编码脚本：

1. 跑 Python 脚本（自动注入 PYTHONUTF8=1 与 UTF-8）：
   cat-tool py --cwd <目录> <脚本.py> [参数...]
2. 直接执行任意程序（参数原样透传给 CreateProcessW，不经 PowerShell 解析）：
   cat-tool exec --cwd <目录> -- <程序> [参数...]
3. UTF-8 安全 Git 操作（中文 commit message 不乱码）：
   cat-tool git --cwd <目录> status
   cat-tool git --cwd <目录> commit -m "你的提交信息"
4. 读大文件切片或尾部（自动兼容 UTF-8 / GBK）：
   cat-tool read <路径> --tail 50
   cat-tool read <路径> --start 1 --end 120
5. 高速文本/正则搜索（自动跳过 .git / target / node_modules / __pycache__）：
   cat-tool search <目录> "<关键词>"
6. 复杂多参数零转义调用（把参数写成 UTF-8 JSON 文件）：
   cat-tool call-json <req.json>
   JSON 格式：{"tool": "exec_process|run_python|git_ops|read_file_slice|write_utf8|search_text", "arguments": {...}}

如果你的客户端支持 MCP，也可以用 `cat-tool --mcp` 作为 stdio MCP Server 直接调用上述 6 个结构化工具。
```

*由基米猫猫更新*
