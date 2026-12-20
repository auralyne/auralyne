//! Connectivity monitor: probes internet reachability at startup and
//! re-checks periodically. `is_online()` gates internet-dependent
//! surfaces — web tools (internet_search, open_webpage, http_request)
//! and remote (http/sse) MCP connectors are withheld from the model
//! while offline; stdio connectors (REA, Blender…) keep working.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// Optimistic default: the first probe runs within milliseconds of
/// startup, and a generation takes far longer than that to assemble —
/// assuming online avoids stripping tools during the first seconds on
/// healthy connections. A failed probe flips this to false.
static ONLINE: AtomicBool = AtomicBool::new(true);

pub fn is_online() -> bool {
    ONLINE.load(Ordering::Relaxed)
}

/// Any HTTP response — even an error status — proves a route to the
/// internet exists (captive portals answer too). Only transport-level
/// failures mean offline. generate_204 endpoints are used because they
/// are tiny, cache-free and answer 204 without a body.
async fn probe() -> bool {
    const URLS: &[&str] = &[
        "https://cp.cloudflare.com/generate_204",
        "https://www.gstatic.com/generate_204",
        "http://connectivitycheck.gstatic.com/generate_204",
    ];
    let client = match reqwest::Client::builder()
        .timeout(Duration::from_secs(5))
        .connect_timeout(Duration::from_secs(4))
        .build()
    {
        Ok(c) => c,
        Err(_) => return ONLINE.load(Ordering::Relaxed),
    };
    for url in URLS {
        if client.get(*url).send().await.is_ok() {
            return true;
        }
    }
    false
}

/// Spawn the background monitor: immediate probe, then every 60s.
/// Logs transitions only — the flag itself is what callers read.
pub fn spawn_monitor() {
    tauri::async_runtime::spawn(async move {
        let mut first = true;
        loop {
            let online = probe().await;
            let prev = ONLINE.swap(online, Ordering::Relaxed);
            if first || online != prev {
                println!(
                    "[NET] Connectivity: {}",
                    if online { "online" } else { "OFFLINE" }
                );
            }
            first = false;
            tokio::time::sleep(Duration::from_secs(60)).await;
        }
    });
}
