// No console window in release builds on Windows
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // A copy of the app named ccdeck-wrap is the wrapper for the VS Code extension
    if ccdeck_lib::wrap::is_wrapper_invocation() {
        ccdeck_lib::wrap::main();
    }
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(String::as_str) {
        Some("--dump") => ccdeck_lib::dump(args.get(2).cloned()),
        Some("--sync-memory") => std::process::exit(ccdeck_lib::sync_memory_cli()),
        Some("--wrap") => {
            // debugging: ccdeck --wrap <claude> <args…>
            ccdeck_lib::wrap::main_from(args[2..].to_vec())
        }
        _ => ccdeck_lib::run(),
    }
}
