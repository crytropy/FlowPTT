#[cfg(windows)]
mod frame_clock;
#[cfg(windows)]
mod machine;
#[cfg(windows)]
mod measurement;

#[cfg(windows)]
const USAGE: &str = "\
usage:
  ptt-performance [--show]
  ptt-performance --memory
  ptt-performance --gifs
      Measures how fast the grid is drawn and prints the figures for V-04.
      Nothing connects to a site.
      The window is drawn at the pace of the display, but it is off every screen, so nobody sees it.
      With --show, the window is on the screen. It does not ask for the focus either way.
      Judge zooming with --show: off the screen, Windows sends a resized window no paint message,
      so the window is redrawn one refresh later and the figures differ.
      With --memory, it only scrolls three times past hundreds of pictures, off every screen, and
      prints the memory in use along the way. That takes about four minutes.
      With --gifs, it only plays the GIFs in sight for 40 seconds, off every screen.";

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use bbs_app::performance::scenario::Scenario;
    use std::process::ExitCode;

    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .with_max_level(tracing::Level::WARN)
        .init();
    let arguments: Vec<_> = std::env::args().skip(1).collect();
    let arguments: Vec<_> = arguments.iter().map(String::as_str).collect();
    let (is_shown, scenarios) = match arguments.as_slice() {
        [] => (false, Scenario::all().into()),
        ["--show"] => (true, Scenario::all().into()),
        ["--gifs"] => (false, vec![Scenario::playing_gifs()]),
        ["--memory"] => (false, vec![Scenario::hundreds_of_pictures()]),
        _ => {
            eprintln!("{USAGE}");
            return ExitCode::FAILURE;
        }
    };
    match measurement::measure(is_shown, scenarios) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("could not finish measuring: {error:#}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(windows))]
fn main() {
    println!("skipped: the frame rate is measured on Windows only");
}
