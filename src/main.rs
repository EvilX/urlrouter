use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    match args.as_slice() {
        [] => urlrouter::ui::run(),
        [option] if option == "--tray" => urlrouter::tray::run(),
        [option] if option == "--autostart" => urlrouter::tray::run_at_login(),
        _ => urlrouter::route::run(&args),
    }
}
