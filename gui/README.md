# Claw Code GUI (`claw-code/gui`)

基于独立提取的纯 Rust 原生桌面壳（`eframe/egui 0.38` + `wgpu`）接入 `claw-code` 的 `claw acp --stdio`（ACP v1 JSON-RPC 2.0）后端，零 Electron、零 HTTP 回环。

## 架构

```text
claw-code/
├── rust/crates/rusty-claude-cli/src/acp_server.rs   # ACP v1 stdio JSON-RPC 2.0 服务端 (`claw acp --stdio`)
└── gui/
    ├── bins/agy-lite-native/                        # 原生桌面 UI，默认驱动 sibling/workspace `claw`
    ├── crates/agy-wkview/                           # macOS WKWebView 侧栏 + NSPasteboard 桥接
    ├── crates/codex-shell/                          # 壳运行时原语与 shell_parity 校验
    ├── scripts/bundle-macos.sh                      # 一键编译 release `claw` + GUI 并签名打包 `ClawCode.app`
    └── dist/ClawCode.app                            # 可双击运行的 macOS 应用包（内置 `claw` 与 `claw-code-gui`）
```

## 已接入能力

- `claw acp --stdio` 完整生命周期：`initialize`、`session/new`、`session/list`、`session/load`（历史回放）、`session/resume`、`session/prompt`、`session/cancel`、`session/set_config_option`、`session/set_mode`
- 实时流式输出（`agent_message_chunk` / `agent_thought_chunk`）
- 工具调用实时上报（`tool_call` / `tool_call_update`）及 `edit_file` / `write_file` 内联 Diff 元数据
- 权限分级与审批弹窗：`default`（请求审查：只读自动放行，写入/命令触发 `session/request_permission` 弹窗）、`auto`（工作区可写）、`unrestricted`（`danger-full-access`）
- 内置斜杠命令快通（`/help`、`/status`、`/cost`、`/usage`、`/model <alias>`、`/clear`）及 142 条命令发现
- 独立数据目录（不污染原 `AgyLite` 配置）：`~/.claw/gui-prefs.json`、`~/.claw/gui-sessions.json`、`<cwd>/.claw/sessions/`
- 原 `claw acp` / `claw acp serve`（不带 `--stdio`）状态查询契约保持不变

## 使用与打包

确保环境中已配置模型凭证（如 `ANTHROPIC_API_KEY`、`OPENAI_API_KEY`、`OLLAMA_HOST` 等）：

```bash
# 一键编译打包 ClawCode.app（内置 release claw + claw-code-gui）
cd gui && bash scripts/bundle-macos.sh

# 启动应用
open gui/dist/ClawCode.app

# 或终端带自定义 claw 路径启动
./gui/dist/ClawCode.app/Contents/MacOS/claw-code-gui --claw-bin /path/to/claw
# 仅预览 UI（不启动后端）
./gui/dist/ClawCode.app/Contents/MacOS/claw-code-gui --no-backend
```

## 校验命令

```bash
# ACP 服务端单测 + 原契约测试
cd rust && cargo test -p rusty-claude-cli acp

# GUI 静态检查 + 全量单测（含 codex-shell::shell_parity 10/10）
cd gui && cargo clippy --workspace --all-targets --offline -- -D warnings && cargo test --workspace --offline
```
