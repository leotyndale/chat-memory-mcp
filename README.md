<p align="center">
  <img src="assets/banner.svg" alt="chat-memory-mcp banner" width="100%" />
</p>

<p align="center">
  <a href="https://github.com/leotyndale/chat-memory-mcp/actions"><img src="https://img.shields.io/github/actions/workflow/status/leotyndale/chat-memory-mcp/ci.yml?branch=main&style=flat-square" alt="CI"></a>
  <a href="https://glama.ai/mcp/servers/leotyndale/chat-memory-mcp"><img src="https://glama.ai/mcp/servers/leotyndale/chat-memory-mcp/badges/score.svg" alt="chat-memory-mcp MCP server"></a>
  <img src="https://img.shields.io/badge/rust-2021-F97316?style=flat-square" alt="Rust">
  <img src="https://img.shields.io/badge/license-MIT-10B981?style=flat-square" alt="MIT License">
  <a href="README_CN.md"><img src="https://img.shields.io/badge/docs-中文文档-6366F1?style=flat-square" alt="中文文档"></a>
</p>

# chat-memory-mcp

**A local-first Rust CLI & MCP Server that unifies your Cursor, Antigravity, Codex, and ChatGPT history into one fast SQLite FTS5 (Chinese + English) memory layer.**

Your best architectural decisions, bug fixes, and research notes are scattered across four different AI tools. `chat-memory-mcp` indexes them locally into a single zero-cloud SQLite FTS5 database with built-in **Jieba Chinese + English tokenization**, exposing a standard **Model Context Protocol (MCP)** stdio server so any AI assistant can recall what you already solved weeks ago.

> **MIT Open-Source Core vs. Production & Enterprise Sanitization Kit**
> - **MIT Open-Source Core (This Repo)**: Local SQLite FTS5 indexer, CLI (`sync` / `search` / `stats`), and MCP stdio server—free forever.
> - **Production & Enterprise Sanitization Kit**: Need zero-lock hot SQLite snapshot backups across 6 IDEs (`sqlite3.Connection.backup`), 40+ deterministic secret/PII redaction rules (`API keys`, `JWT`, `PEM`, internal IPs/paths), and an OpenSSF SAFE-MCP enterprise audit checklist? Get the ready-to-run [Local-First AI Coding Privacy & Sanitization Kit](https://tools.imuxuan.com/chat-memory/?utm_source=github&utm_medium=readme&utm_campaign=chat-memory-mcp).
> - **B2B 72h Async Architecture & SAFE-MCP Audit**: Need an independent written architecture review covering AI Coding secret-leak gates, on-device inference, or mobile/cross-platform bottlenecks (non-compete teams only)? See [me.imuxuan.com/audit](https://me.imuxuan.com/audit/).

---

## Why `chat-memory-mcp`?

- **4 Sources Out of the Box**: Auto-discovers **Cursor** (`state.vscdb`), **Antigravity** (`~/.gemini/antigravity/brain`), **Codex** (`~/.codex/sessions`), plus **ChatGPT** official export ZIP (`conversations.json`).
- **First-Class Chinese + English Search**: Standard SQLite FTS5 splits Chinese phrases poorly; `chat-memory-mcp` embeds `jieba-rs` + CJK bigram indexing with BM25 ranking (`title` weighted 3x over `body`).
- **100% Local & Read-Only Safe**: Copies Cursor's SQLite DB to a temp file before reading so it never locks your active IDE. Zero telemetry, zero external API calls.
- **Single Static Binary**: Pure Rust with bundled SQLite (`rusqlite` `bundled`)—no Python runtime or vector DB daemon required.

---

## Architecture

```mermaid
flowchart LR
  C["Cursor state.vscdb"] --> Importers
  A["Antigravity transcripts"] --> Importers
  X["Codex JSONL sessions"] --> Importers
  G["ChatGPT export ZIP"] --> Importers
  Importers --> Tok["jieba-rs + CJK Bigram Tokenizer"]
  Tok --> DB[("~/.chat-memory-mcp/memory.db (SQLite FTS5)")]
  DB --> CLI["CLI: sync / search / stats"]
  DB --> MCP["MCP stdio Server (JSON-RPC 2.0)"]
  MCP --> Clients["Cursor / Claude Desktop / Antigravity"]
```

---

## Quickstart

### 1. Install & Sync Local AI Chats

**Homebrew (macOS Apple Silicon & Linux x86_64):**

```bash
brew tap leotyndale/tap
brew install chat-memory-mcp
```

**Or build from source:**

```bash
git clone https://github.com/leotyndale/chat-memory-mcp.git && cd chat-memory-mcp
cargo build --release

# Auto-discover Cursor, Antigravity, and Codex on this machine
./target/release/chat-memory-mcp sync

# Optionally import your ChatGPT export ZIP too
./target/release/chat-memory-mcp sync --chatgpt-zip ~/Downloads/chatgpt-export.zip

# Search instantly from terminal
./target/release/chat-memory-mcp search "visual regression"
./target/release/chat-memory-mcp stats
```

### 2. Connect as an MCP Server (Cursor / Claude Desktop / Antigravity)

Add the following block to your `mcp.json` / `claude_desktop_config.json`:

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

#### Exposed MCP Tools

| Tool | Description |
| :--- | :--- |
| `search_chat_memory` | BM25 full-text search across all indexed sources with optional `source` filter |
| `get_conversation` | Retrieve full conversation turns by ID |
| `list_recent_chats` | Browse latest active conversations across tools |
| `memory_stats` | Return conversation and message counts grouped by source |

---

## Open-Core Roadmap

`chat-memory-mcp` is the open-source MIT core (parsers, FTS5 indexer, CLI, and MCP server). A companion **Local-First Desktop App** (Tauri 2 + React GUI, local Ollama auto-classification, conversation branching, and user-owned encrypted cloud snapshot sync) is in active development. Star or watch this repo to follow updates!

### Self-Hosting & Optional Cloud Sync (Recommended: Neon)

For developers self-hosting `chat-memory-mcp` across multiple workstations who want optional cloud backup or multi-device sync of indexed metadata and encrypted snapshots, we recommend **[Neon](https://neon.tech)** (serverless PostgreSQL with branching and instant scale-to-zero):

- Zero-ops serverless Postgres that pairs cleanly with lightweight CLI/MCP workflows.
- Generous free tier for individual self-hosters; point `DATABASE_URL` in your self-hosted sync worker to a Neon branch.

---

## Ecosystem

Part of [`leotyndale`](https://github.com/leotyndale)’s open-source engineering toolkit:
- [`mobile-agent-skills`](https://github.com/leotyndale/mobile-agent-skills) — Production mobile engineering skills for AI coding agents
- [`parity-patrol`](https://github.com/leotyndale/parity-patrol) — Low-cost AI H5 vs Native cross-platform visual parity patrol engine
- [`pptx-morph`](https://github.com/leotyndale/pptx-morph) — Keynote & QCon-grade native Morph animation engine for `python-pptx`
- [Imuxuan DevTools (`tools.imuxuan.com`)](https://tools.imuxuan.com/) — Free client-side [LLM VRAM Calculator](https://tools.imuxuan.com/vram-calculator/) (for sizing local Ollama/vLLM models) & [AI Token Cost Calculator](https://tools.imuxuan.com/ai-token-calculator/)

## License

MIT © [leotyndale](https://github.com/leotyndale)
