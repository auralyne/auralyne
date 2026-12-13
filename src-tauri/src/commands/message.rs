// Message commands - Tauri command handlers for message operations
use crate::context_budget::{message_grouping, ContextBudget, ContextBudgetConfig};
use crate::conversation_cycles;
use crate::conversation_summary;
use crate::core::AppState;
use crate::core::{GenerationEndReason, OperationMode, TaskStatus};
use tauri::State;

/// Estimate token count for a string (rough approximation: ~4 chars per token)

mod tokens;
mod context;
mod tool_args;
mod ask_user;
mod dispatch;
mod web_prefetch;
mod continuation;
mod handlers;
mod send_message;
mod regenerate;

pub(crate) use tokens::*;
pub(crate) use context::*;
pub(crate) use tool_args::*;
pub(crate) use ask_user::*;
pub(crate) use dispatch::*;
pub(crate) use web_prefetch::*;
pub(crate) use continuation::*;
pub use handlers::*;
pub use send_message::*;
pub use regenerate::*;
