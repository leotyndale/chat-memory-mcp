use chat_memory_mcp::importers::sync_all_local;
use chat_memory_mcp::mcp::serve_stdio;
use chat_memory_mcp::{MemoryStore, Result};
use clap::{Parser, Subcommand};
use std::io;
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    name = "chat-memory-mcp",
    version,
    about = "Local-first Rust CLI & MCP Server for Cursor, Antigravity, Codex, and ChatGPT history"
)]
struct Cli {
    /// Path to SQLite memory database (defaults to ~/.chat-memory-mcp/memory.db)
    #[arg(long, global = true)]
    db: Option<PathBuf>,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Auto-discover and index local Cursor, Antigravity, Codex, and optional ChatGPT export ZIP
    Sync {
        /// Optional path to ChatGPT export ZIP or conversations.json
        #[arg(long)]
        chatgpt_zip: Option<PathBuf>,
    },
    /// Full-text search across indexed AI conversations (Chinese + English BM25)
    Search {
        query: String,
        #[arg(long)]
        source: Option<String>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
    },
    /// Show conversation and message counts by AI source
    Stats,
    /// Start an MCP JSON-RPC 2.0 stdio server (optionally auto-syncing local chats first)
    Serve {
        /// Skip automatic local sync on startup
        #[arg(long)]
        no_sync: bool,
    },
}

fn default_db_path() -> PathBuf {
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".chat-memory-mcp/memory.db")
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let db_path = cli.db.unwrap_or_else(default_db_path);
    let mut store = MemoryStore::open(&db_path)?;

    match cli.command {
        Commands::Sync { chatgpt_zip } => {
            let report = sync_all_local(&mut store, chatgpt_zip.as_deref())?;
            println!(
                "Synced [{}] -> seen={}, inserted={}, updated={} (db: {})",
                report.sources_scanned.join(", "),
                report.conversations_seen,
                report.inserted,
                report.updated,
                db_path.display()
            );
        }
        Commands::Search {
            query,
            source,
            limit,
        } => {
            let hits = store.search(&query, source.as_deref(), limit)?;
            if hits.is_empty() {
                println!("No matches for \"{query}\".");
            } else {
                for hit in hits {
                    println!(
                        "#{} [{}] {} ({})\n   {}\n",
                        hit.id, hit.source, hit.title, hit.activity_at, hit.snippet
                    );
                }
            }
        }
        Commands::Stats => {
            let stats = store.stats()?;
            if stats.is_empty() {
                println!("Index is empty. Run `chat-memory-mcp sync` first.");
            } else {
                for row in stats {
                    println!(
                        "{:<12} conversations={:<5} messages={}",
                        row.source, row.conversations, row.messages
                    );
                }
            }
        }
        Commands::Serve { no_sync } => {
            if !no_sync {
                let _ = sync_all_local(&mut store, None);
            }
            let stdin = io::stdin();
            let stdout = io::stdout();
            serve_stdio(&store, stdin.lock(), stdout.lock())?;
        }
    }
    Ok(())
}
