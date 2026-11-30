//! Multi-turn conversation state machine.
//!
//! A message is appended as `User`, answered by an `Assistant` placeholder that
//! moves `Streaming → Complete | Cancelled | Failed`. Only completed assistant
//! turns are sent back as history, so a cancelled partial answer never poisons
//! the next request. The last finished request keeps its token usage and elapsed
//! time for the footer.

use crate::api::{ApiMessage, Usage};
use std::time::Duration;

/// Who wrote a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    User,
    Assistant,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Self::User => "你",
            Self::Assistant => "助手",
        }
    }

    fn api_role(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

/// Lifecycle of one assistant answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MessageStatus {
    Streaming,
    Complete,
    Cancelled,
    Failed(String),
}

impl MessageStatus {
    pub fn is_streaming(&self) -> bool {
        matches!(self, Self::Streaming)
    }
}

/// One rendered chat message.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub role: Role,
    pub content: String,
    pub status: MessageStatus,
}

/// Token usage plus wall-clock time of the last finished request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stats {
    pub usage: Option<Usage>,
    pub elapsed: Duration,
}

/// Conversation history and the latest request statistics.
#[derive(Debug, Default)]
pub struct Chat {
    messages: Vec<Message>,
    last: Option<Stats>,
}

impl Chat {
    pub fn messages(&self) -> &[Message] {
        &self.messages
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }

    pub fn last_stats(&self) -> Option<&Stats> {
        self.last.as_ref()
    }

    /// Append a user turn and return its index.
    pub fn push_user(&mut self, text: impl Into<String>) -> usize {
        self.messages.push(Message {
            role: Role::User,
            content: text.into(),
            status: MessageStatus::Complete,
        });
        self.messages.len() - 1
    }

    /// Append the assistant placeholder that a stream will fill.
    pub fn push_assistant(&mut self) -> usize {
        self.messages.push(Message {
            role: Role::Assistant,
            content: String::new(),
            status: MessageStatus::Streaming,
        });
        self.messages.len() - 1
    }

    /// Append streamed text. Returns false for a stale index or terminal status.
    pub fn stream_delta(&mut self, index: usize, delta: &str) -> bool {
        let Some(message) = self.messages.get_mut(index) else {
            return false;
        };
        if !message.status.is_streaming() {
            return false;
        }
        message.content.push_str(delta);
        true
    }

    /// Finish a streaming answer and record its footer statistics.
    pub fn finish(&mut self, index: usize, usage: Option<Usage>, elapsed: Duration) -> bool {
        let Some(message) = self.messages.get_mut(index) else {
            return false;
        };
        if !message.status.is_streaming() {
            return false;
        }
        message.status = MessageStatus::Complete;
        self.last = Some(Stats { usage, elapsed });
        true
    }

    /// Mark the current answer cancelled, keeping the partial text visible.
    pub fn cancel(&mut self, index: usize, elapsed: Duration) -> bool {
        let Some(message) = self.messages.get_mut(index) else {
            return false;
        };
        if !message.status.is_streaming() {
            return false;
        }
        message.status = MessageStatus::Cancelled;
        self.last = Some(Stats {
            usage: None,
            elapsed,
        });
        true
    }

    /// Mark the current answer failed; the error text stays on the message.
    pub fn fail(&mut self, index: usize, error: impl Into<String>, elapsed: Duration) -> bool {
        let Some(message) = self.messages.get_mut(index) else {
            return false;
        };
        if !message.status.is_streaming() {
            return false;
        }
        message.status = MessageStatus::Failed(error.into());
        self.last = Some(Stats {
            usage: None,
            elapsed,
        });
        true
    }

    /// Index of the answer currently being streamed.
    pub fn streaming_index(&self) -> Option<usize> {
        self.messages
            .iter()
            .position(|message| message.status.is_streaming())
    }

    /// History for the next request: all user turns plus completed assistant
    /// turns. Cancelled/failed partial answers are not replayed.
    pub fn request_history(&self) -> Vec<ApiMessage> {
        self.messages
            .iter()
            .filter(|message| match message.role {
                Role::User => !message.content.trim().is_empty(),
                Role::Assistant => {
                    message.status == MessageStatus::Complete && !message.content.is_empty()
                }
            })
            .map(|message| ApiMessage {
                role: message.role.api_role(),
                content: message.content.clone(),
            })
            .collect()
    }

    /// Text of the most recent non-empty assistant message, for `wl-copy`.
    pub fn last_answer(&self) -> Option<&str> {
        self.messages
            .iter()
            .rev()
            .find(|message| message.role == Role::Assistant && !message.content.is_empty())
            .map(|message| message.content.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn streaming_lifecycle_moves_through_states() {
        let mut chat = Chat::default();
        let user = chat.push_user("你好");
        let assistant = chat.push_assistant();
        assert_eq!(user, 0);
        assert_eq!(assistant, 1);
        assert_eq!(chat.streaming_index(), Some(1));

        assert!(chat.stream_delta(1, "你"));
        assert!(chat.stream_delta(1, "好"));
        assert_eq!(chat.messages()[1].content, "你好");
        assert!(chat.stream_delta(1, "!"));

        let usage = Usage {
            prompt_tokens: Some(3),
            completion_tokens: Some(2),
            total_tokens: Some(5),
        };
        assert!(chat.finish(1, Some(usage), Duration::from_millis(1200)));
        assert_eq!(chat.messages()[1].status, MessageStatus::Complete);
        assert_eq!(chat.streaming_index(), None);
        assert_eq!(chat.last_stats().unwrap().usage, Some(usage));
        assert_eq!(
            chat.last_stats().unwrap().elapsed,
            Duration::from_millis(1200)
        );

        // Terminal messages reject further deltas and repeated transitions.
        assert!(!chat.stream_delta(1, "late"));
        assert!(!chat.finish(1, None, Duration::ZERO));
        assert_eq!(chat.messages()[1].content, "你好!");
    }

    #[test]
    fn cancelled_partial_answer_is_kept_but_not_replayed() {
        let mut chat = Chat::default();
        chat.push_user("问题一");
        let index = chat.push_assistant();
        chat.stream_delta(index, "部分回答");
        assert!(chat.cancel(index, Duration::from_millis(800)));
        assert_eq!(chat.messages()[index].status, MessageStatus::Cancelled);
        assert_eq!(chat.messages()[index].content, "部分回答");
        assert_eq!(chat.last_answer(), Some("部分回答"));
        assert_eq!(chat.last_stats().unwrap().usage, None);

        let history = chat.request_history();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].role, "user");
        assert_eq!(history[0].content, "问题一");
    }

    #[test]
    fn failed_answer_records_the_error_and_is_not_replayed() {
        let mut chat = Chat::default();
        chat.push_user("q");
        let index = chat.push_assistant();
        chat.stream_delta(index, "partial");
        assert!(chat.fail(index, "连接中断", Duration::from_millis(300)));
        assert_eq!(
            chat.messages()[index].status,
            MessageStatus::Failed("连接中断".to_owned())
        );
        assert_eq!(chat.request_history().len(), 1);
    }

    #[test]
    fn request_history_keeps_multi_turn_user_and_completed_assistant_turns() {
        let mut chat = Chat::default();
        chat.push_user("第一问");
        let first = chat.push_assistant();
        chat.stream_delta(first, "第一答");
        chat.finish(first, None, Duration::from_millis(10));

        chat.push_user("第二问");
        let second = chat.push_assistant();
        chat.stream_delta(second, "第二答");
        chat.finish(second, None, Duration::from_millis(10));

        let history = chat.request_history();
        let roles: Vec<&str> = history.iter().map(|message| message.role).collect();
        assert_eq!(roles, ["user", "assistant", "user", "assistant"]);
        assert_eq!(history[1].content, "第一答");
        assert_eq!(history[3].content, "第二答");
    }

    #[test]
    fn empty_user_turns_are_skipped_in_history() {
        let mut chat = Chat::default();
        chat.push_user("   ");
        chat.push_user("真正的问题");
        let history = chat.request_history();
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].content, "真正的问题");
    }

    #[test]
    fn last_answer_ignores_empty_assistant_placeholders() {
        let mut chat = Chat::default();
        assert_eq!(chat.last_answer(), None);
        chat.push_user("q");
        chat.push_assistant();
        assert_eq!(chat.last_answer(), None);
        chat.push_user("second");
        let index = chat.push_assistant();
        chat.stream_delta(index, "answer");
        assert_eq!(chat.last_answer(), Some("answer"));
    }
}
