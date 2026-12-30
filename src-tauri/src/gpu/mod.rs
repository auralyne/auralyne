// GPU Manager — hardware detection, monitoring, compatibility,
// allocation and per-model placement for Auralyne.
//
// The frontend never touches hardware directly: everything goes through
// the commands in commands/gpu.rs backed by these services.
pub mod allocation;
pub mod compatibility;
pub mod detection;
pub mod fit;
pub mod monitor;
pub mod perf_cache;
pub mod planner;
pub mod store;
pub mod types;

pub use types::{
    GpuPlacement,
    LlamaDevice, PlacementMode,
};
