# cat-tool

**写给 Windows 下 AI 助手（和你家猫猫）的 Rust 本地执行底座。**

在 Windows 上让 AI 助手操作本地环境时，PowerShell 5.1 几乎是头号翻车源：
- 无 BOM 的 UTF-8 脚本被硬按 GBK 解析，中文和引号直接报错；
- 嵌套引号、`$变量` 展开、管道转义动不动把命令拆碎；
- Python 子进程默认走 CP936，打印中文直接 `UnicodeEncodeError`；
- 进程卡死没超时、大日志一把刷爆上下文。

**`cat-tool`** 用纯 Rust 编成一个 **~1.5 MB 的单文件 `.exe`**，**零外部依赖、免管理员权限**，并且**一份二进制同时支持两种模式**：
1. **独立 CLI 模式**（开箱即用，不依赖任何客户端插件）
2. **标准 MCP `stdio` 模式**（加 `--mcp` 即可接入 Claude Desktop、Cursor、Windsurf、`gemini-pc-agent` 等任意 MCP 客户端）

*由基米猫猫更新*

## 核心特性

- **绕开 PowerShell 解析**：所有子进程直接走 Windows 原生 `CreateProcessW`，参数按数组原样透传，彻底告别引号与 `$` 展开地狱。
- **全链路 UTF-8**：自动为子进程注入 `PYTHONUTF8=1`、`PYTHONIOENCODING=utf-8`；读文件与子进程输出支持 UTF-8 / GBK 自动识别；写文件默认无 BOM UTF-8 原子写入。
- **防卡死与防刷屏**：统一内置超时强杀（`timeout_sec`）和按 UTF-8 字符边界安全截断（`max_output_bytes`），防止管道死锁。
- **结构化 JSON 输出**：CLI 与 MCP 共享同一套 6 个核心工具，返回统一 JSON（`ok` / `exit_code` / `timed_out` / `duration_ms` / `stdout` / `stderr`）。
- **零转义 `call-json` 通道**：即使客户端暂不支持 MCP，也可以把复杂参数写成 UTF-8 JSON 文件，一句 `cat-tool call-json req.json` 零转义执行。

## 一键安装（推荐，免装 Rust / Python）

1. 前往本仓库的 **[Releases](../../releases)** 下载最新 `cat-tool-v0.1.0-win-x64.zip` 并解压。
2. 双击 **`install.bat`**（无需管理员权限）：
   - 自动将 `cat-tool.exe` 安装到 `%LOCALAPPDATA%\cat-tool\`；
   - 自动加入当前用户的 `PATH` 环境变量；
   - 自动运行 `cat-tool --version` 完成自检。
3. 打开 [PROMPT_FOR_YOUR_CAT.md](PROMPT_FOR_YOUR_CAT.md)，把里面的提示词复制发给你家 AI 助手，马上就能用。
4. 随时可双击 **`uninstall.bat`** 一键干净卸载。

## 内置 6 个核心工具

| 工具名（MCP / `call-json`） | CLI 子命令 | 用途 |
| :--- | :--- | :--- |
| `exec_process` | `cat-tool exec` | 直接拉起任意 Windows 可执行文件（`CreateProcessW`） |
| `run_python` | `cat-tool py` | 强制 UTF-8 + 无缓冲运行 `.py` 脚本 |
| `git_ops` | `cat-tool git` | UTF-8 安全的 `status` / `diff` / `log` / `add` / `commit` / `push` / `branch` |
| `read_file_slice` | `cat-tool read` | 按行范围或 `--tail` 读大文件（自动兼容 UTF-8 / GBK） |
| `write_utf8` | `cat-tool write` | 无 BOM UTF-8 原子写入或追加 |
| `search_text` | `cat-tool search` | 纯 Rust 递归文本/正则搜索（自动跳过 `.git` / `target` / `node_modules` / `__pycache__`） |

## 使用示例

### 1. 独立 CLI 模式（不依赖 MCP）

```powershell
# 跑 Python 脚本（自动 UTF-8，不乱码）
cat-tool py --cwd D:\project train.py --epochs 5

# 原样透传参数跑任意程序
cat-tool exec --cwd D:\project -- git log -n 5 --oneline

# 中文 commit message 零乱码
cat-tool git --cwd D:\project commit -m "完成实验汇总（由基米猫猫更新）"

# 读大日志最后 50 行
cat-tool read D:\project\run.log --tail 50

# 高速正则搜索
cat-tool search D:\project "error|timeout" --regex

# 零转义 JSON 调用
cat-tool call-json req.json
```

### 2. MCP `stdio` 模式

在任意支持 MCP 的客户端配置中加入（完整模板见 [mcp-config.example.json](mcp-config.example.json)）：

```json
{
  "mcpServers": {
    "cat-tool": {
      "command": "%LOCALAPPDATA%\\cat-tool\\cat-tool.exe",
      "args": ["--mcp"],
      "env": {
        "PYTHONUTF8": "1",
        "PYTHONIOENCODING": "utf-8"
      }
    }
  }
}
```

如果你使用 `gemini-pc-agent`，也可以直接运行附带的合并脚本（自动备份原 `mcp_servers.json` 并保留已有服务）：

```powershell
python register_mcp.py
```

## 从源码自行编译

只需任意 Rust 1.75+ 工具链（MSVC 或 GNU 均可）：

```powershell
git clone https://github.com/Sanae-Official/cat-tool.git
cd cat-tool
cargo build --release
```

产物位于 `target\release\cat-tool.exe`。

## License

MIT
