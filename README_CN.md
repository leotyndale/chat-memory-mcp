<p align="center">
  <img src="assets/banner.svg" alt="chat-memory-mcp banner" width="100%" />
</p>

<p align="center">
  <a href="README.md"><img src="https://img.shields.io/badge/docs-English-38BDF8?style=flat-square" alt="English README"></a>
  <img src="https://img.shields.io/badge/rust-2021-F97316?style=flat-square" alt="Rust">
  <img src="https://img.shields.io/badge/license-MIT-10B981?style=flat-square" alt="MIT License">
</p>

# chat-memory-mcp

**本地优先的 Rust CLI & MCP Server：把分散在 Cursor、Antigravity、Codex 与 ChatGPT 的历史对话统一收编为一个极速 SQLite FTS5（中英双语）个人 AI 记忆层。**

我们在不同 AI 工具里沉淀过大量架构决策、排错经验与调研结论，但彼此割裂、无法互相检索。`chat-memory-mcp` 在完全不上传云端的前提下，将本机多源对话一键归并至单一 SQLite FTS5 数据库，内置 **Jieba 中文分词 + 二元切片**与 BM25 排序，并通过标准 **MCP（Model Context Protocol）** stdio 协议直接回喂给 Cursor、Antigravity 或 Claude Desktop。

> **团队级 AI Coding 安全门控与 72h 异步架构审计**：如需面向研发团队落地 SAFE-MCP 防密钥/PII 泄密门控、端侧 AI 推理优化或移动端性能诊断（仅限非竞业团队，脱敏交付），详见 [me.imuxuan.com/audit](https://me.imuxuan.com/audit/)。

---

## 核心特性

- **开箱即用四端覆盖**：自动发现本机 **Cursor**（`state.vscdb`）、**Antigravity**（`~/.gemini/antigravity/brain`）、**Codex**（`~/.codex/sessions`），并支持导入 **ChatGPT** 官方导出 ZIP（`conversations.json`）。
- **真·中文全文检索**：内置 `jieba-rs` 中文分词 + CJK 二元切片，解决原生 SQLite FTS5 中文查不全的痛点（标题权重 3 倍于正文）。
- **只读安全不锁库**：读取 Cursor 数据库时先复制到临时文件再只读解析，绝不影响 IDE 正常运行；零外部请求、零遥测。
- **单文件极速编译**：纯 Rust 静态链接 SQLite，无需安装 Python 环境或向量数据库服务。

---

## 快速上手

```bash
git clone https://github.com/leotyndale/chat-memory-mcp.git && cd chat-memory-mcp
cargo build --release

# 1. 自动扫描并索引本机 Cursor / Antigravity / Codex 对话
./target/release/chat-memory-mcp sync

# 2. 也可附带导入 ChatGPT 导出包
./target/release/chat-memory-mcp sync --chatgpt-zip ~/Downloads/chatgpt-export.zip

# 3. 命令行极速检索
./target/release/chat-memory-mcp search "跨端巡检"
./target/release/chat-memory-mcp stats
```

### 接入 Cursor / Antigravity / Claude Desktop（MCP 配置）

```json
{
  "mcpServers": {
    "chat-memory": {
      "command": "/path/to/chat-memory-mcp",
      "args": ["serve"]
    }
  }
}
```

---

## Open-Core 路线图

`chat-memory-mcp` 作为 MIT 开源内核，提供多源解析、中文 FTS5 索引与 MCP 服务；配套的 **Tauri 2 本地优先桌面端**（可视化收件箱、本地 Ollama 一键项目分类、对话分叉与自有云盘加密同步）正在持续完善中，欢迎 Star 关注后续进展。

---

## 生态工具与在线辅助

- [Imuxuan DevTools（tools.imuxuan.com）](https://tools.imuxuan.com/) — 纯本地零上传开发者工具站，含 [大模型显存 (VRAM) 计算器](https://tools.imuxuan.com/vram-calculator/)（辅助本地 Ollama / vLLM 硬件选型）与 [AI Token 成本计算器](https://tools.imuxuan.com/ai-token-calculator/)。

---

## 开源协议

MIT © [leotyndale](https://github.com/leotyndale)
