// Memory detection module
// System RAM: GlobalMemoryStatusEx on Windows (accurate 64-bit values),
// sysinfo fallback elsewhere. All values are kept in bytes.
use serde::{Deserialize, Serialize};
use sysinfo::{Pid, System};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemMemoryInfo {
    pub total_phys_bytes: u64,
    pub avail_phys_bytes: u64,
    /// Total commit charge (RAM + pagefile). None when the OS doesn't expose it.
    pub total_page_file_bytes: Option<u64>,
    pub avail_page_file_bytes: Option<u64>,
    /// Total virtual address space. None when not exposed.
    pub total_virtual_bytes: Option<u64>,
    pub avail_virtual_bytes: Option<u64>,
    /// Pourcentage de mémoire physique en utilisation (0-100)
    pub memory_load_percent: Option<u32>,
}

#[cfg(windows)]
pub fn system_memory() -> Option<SystemMemoryInfo> {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    unsafe {
        let mut status = MEMORYSTATUSEX::default();
        status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
        if GlobalMemoryStatusEx(&mut status).is_err() {
            return None;
        }
        Some(SystemMemoryInfo {
            total_phys_bytes: status.ullTotalPhys as u64,
            avail_phys_bytes: status.ullAvailPhys as u64,
            total_page_file_bytes: Some(status.ullTotalPageFile as u64),
            avail_page_file_bytes: Some(status.ullAvailPageFile as u64),
            total_virtual_bytes: Some(status.ullTotalVirtual as u64),
            avail_virtual_bytes: Some(status.ullAvailVirtual as u64),
            memory_load_percent: Some(status.dwMemoryLoad),
        })
    }
}

#[cfg(not(windows))]
pub fn system_memory() -> Option<SystemMemoryInfo> {
    let system = System::new_all();
    Some(SystemMemoryInfo {
        total_phys_bytes: system.total_memory(),
        avail_phys_bytes: system.available_memory(),
        total_page_file_bytes: None,
        avail_page_file_bytes: None,
        total_virtual_bytes: None,
        avail_virtual_bytes: None,
        memory_load_percent: None,
    })
}

/// Legacy helper kept for existing callers: (total_ram, available_ram) in bytes.
pub fn get_memory_info() -> (u64, u64) {
    match system_memory() {
        Some(info) => (info.total_phys_bytes, info.avail_phys_bytes),
        None => {
            let system = System::new_all();
            (system.total_memory(), system.available_memory())
        }
    }
}

/// Resident memory (RSS) of a process, in bytes. Returns None if the process
/// doesn't exist or can't be inspected. Uses sysinfo — works for any PID,
/// including the llama-server child process.
pub fn process_memory_bytes(pid: u32) -> Option<u64> {
    if pid == 0 {
        return None;
    }
    let mut system = System::new();
    let pid = Pid::from_u32(pid);
    system.refresh_process(pid);
    system.process(pid).map(|p| p.memory())
}

