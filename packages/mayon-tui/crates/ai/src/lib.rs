//! `mayon-ai`: a local llama.cpp chat TUI.
//!
//! The application only talks to a user-configured local OpenAI-compatible
//! endpoint (default `http://127.0.0.1:8080`): it validates the service with
//! `GET /v1/models`, streams `POST /v1/chat/completions` over SSE, and renders
//! the conversation with the shared `mayon-ui` One Dark design system.
//!
//! Layers:
//! - [`config`]: read-only `~/.config/mayon-ai/config.toml` plus context files.
//! - [`api`]: reqwest client, model listing and streaming chat completions.
//! - [`sse`]: incremental Server-Sent-Events line parser.
//! - [`chat`]: multi-turn message state machine.
//! - [`error`]: Chinese error mapping with concrete startup suggestions.
//! - [`app`]: terminal-independent state, key handling and background events.
//! - [`tui`]: drawing with `mayon-ui`.
//! - [`clipboard`]: `wl-copy` integration for the last answer.
//!
//! No API key is read or sent, there is no telemetry, and no public endpoint is
//! contacted by the program itself.

pub mod api;
pub mod app;
pub mod chat;
pub mod clipboard;
pub mod config;
pub mod error;
pub mod sse;
pub mod tui;

pub const USAGE: &str = "\
mayon-ai — 本地 llama.cpp 聊天 TUI

用法：
  mayon-ai [--config PATH]             打开聊天界面
  mayon-ai --check [--config PATH]     连接 llama-server 并列出模型
  mayon-ai --ask <提示词> [--config PATH]
                                       非交互式流式提问（用于冒烟验证）
  mayon-ai --help | --version

配置（只读，缺省可用）：
  ~/.config/mayon-ai/config.toml
  endpoint = \"http://127.0.0.1:8080\"
  model = \"<llama-server 的模型 id，可省略>\"
  system_prompt = \"...\"
  context_files = [\"/path/to/file\"]   # 可选，启动时读取并注入 system 消息
";

#[cfg(test)]
pub(crate) mod testutil {
    use std::{
        env, fs,
        path::{Path, PathBuf},
        sync::atomic::{AtomicU64, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    /// Minimal temporary directory; the crate has no dev-dependency budget.
    pub struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        pub fn new(label: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or_default();
            let serial = COUNTER.fetch_add(1, Ordering::Relaxed);
            let path = env::temp_dir().join(format!(
                "mayon-ai-test-{}-{label}-{nanos}-{serial}",
                std::process::id()
            ));
            fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }

        pub fn path(&self) -> &Path {
            &self.path
        }

        pub fn write(&self, name: &str, contents: &str) -> PathBuf {
            let path = self.path.join(name);
            fs::write(&path, contents).expect("write temp file");
            path
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }
}
