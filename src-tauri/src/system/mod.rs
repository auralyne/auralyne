// System detection module
#[cfg(test)]
pub mod compatibility;
pub mod gpu;
pub mod hardware;
pub mod llama_monitor;
pub mod memory;
#[cfg(test)]
mod tests;

pub use gpu::{detect_gpus, GpuInfo};
pub use hardware::{collect_hardware_report, HardwareReport};
pub use llama_monitor::{parse_llama_log_line, LlamaRuntimeStats};
pub use memory::{system_memory, SystemMemoryInfo};

