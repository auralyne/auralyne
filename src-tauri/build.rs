fn main() {
    // Tauri v1 dispatches IPC invokes on the main thread: the command
    // future (send_message & friends) is constructed synchronously there.
    // Its state machine exceeds the default 1 MiB Windows main-thread
    // stack reserve and overflows before the body ever runs. Reserve
    // 32 MiB — committed pages grow on demand, so idle cost is nil.
    #[cfg(windows)]
    println!("cargo:rustc-link-arg=/STACK:33554432");
    tauri_build::build()
}
