// Backend Rust Simplifié et Optimisé
// Architecture directe: Tauri Commands + SQLite + llama.cpp HTTP + MCP

use crate::downloads;
use crate::notifications;
use anyhow::Result;
use chrono::{DateTime, Utc};
use futures_util::StreamExt;
use reqwest::Client;
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::{self, Write};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use tauri::State;
use tokio::sync::{watch, Mutex as TokioMutex};

// Model download manager

mod capabilities;
pub(crate) mod client;
mod commands;
mod config;
pub(crate) mod database;
mod discovery;
mod downloader;
mod engine;
mod executor;
mod managers;
mod state;
pub(crate) mod toolkit;
pub(crate) mod shell;
pub(crate) mod tool_filter;
mod types;

pub use capabilities::*;
pub use client::*;
pub use commands::*;
pub use config::*;
pub use database::*;
pub use discovery::*;
pub use downloader::*;
pub use engine::*;
pub use executor::*;
pub use managers::*;
pub use state::*;
pub use toolkit::*;
pub use shell::*;
pub use types::*;
