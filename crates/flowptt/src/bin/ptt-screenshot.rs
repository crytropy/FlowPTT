use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use bbs_net::{recording::Recording, replay::replay_until};
use bbs_screen::{COLUMNS, Position, ROWS, ScreenModel, Selection};
use flowptt::{
    fake_page::fake_page,
    paint_plan::Visible,
    program_update::{DownloadFailed, NoAnswer, UpdateStatus},
    screenshot::{self, Mouse, Shot, SiteDialog},
    settings::Settings,
    settings_page::FirstShown,
    settings_store::SettingsFile,
};
use gpui::{Pixels, Point, point, px};
use semver::Version;

const USAGE: &str = "\
usage:
  ptt-screenshot [--scale FACTOR] [--size WIDTHxHEIGHT] [--blinked-out]
                 [--select ROW,COLUMN-ROW,COLUMN]
                 [--settings SETTINGS.toml] [--settings-page] [--title-bar]
                 [--pictures-page | --live-mode-page | --shortcuts-page]
                 [--program-update-page | --status-bar [--update STATUS]]
                 [--site-list | --site-form | --site-removal]
                 [--replay RECORDING [--at MILLIS] [--from MILLIS]] [--scroll ROWS]
                 [--live] [--comment-box [--refusal WHY]]
                 [--picture PICTURE] [--hover X,Y | --click X,Y] OUT.png
      Draws a page in the background and saves it as a PNG.
      Without --replay, it is the fake page.
      With --replay, it is the page RECORDING ends on. With --at, the replay stops after the
      packets of that time (the first number on each line of RECORDING).
      With --from, every page from that time on is read in turn, so the pages of an article
      are joined into a long page.
      With --scroll, a long page is then scrolled by ROWS, up when negative. It can be 1.5.
      With --live, the comments on the last page of the article are drawn as in live mode.
      With --live and --scroll, the comments are scrolled on the first last page, and the last
      pages after it are then read as updates.
      With --live and --comment-box, the chat dock (comment input and live action bar) is
      drawn under them.
      With --refusal, the notice that PTT did not take the comment, for the reason WHY, is
      drawn above the box.
      With --picture, every address of a picture in the article shows the file PICTURE.
      Nothing is downloaded. Without it, no picture opens. Posts on X are made up,
      unless SETTINGS.toml turns them off.
      With --hover, the mouse is at that place, in pixels of the window at scale 1. With
      --click, it has also clicked there, so a picture under it is zoomed.
      FACTOR is the display scale: 1 (default), 1.25, 1.5, 2...
      WIDTHxHEIGHT is the size of the picture in pixels. Without --size, it is what the first
      window of flowptt measures at that scale.
      The cursor and blinking text are shown. With --blinked-out, they are hidden.
      With --select, the cells from the first to the last are selected. Rows and columns count
      from 0.
      With --settings, the font, font size and palette are the ones in SETTINGS.toml.
      With --settings-page, the settings page is open. With --pictures-page, --live-mode-page,
      --shortcuts-page or --program-update-page, it is open at that page.
      With --status-bar, the status bar of a site that cannot be reached is drawn under the page.
      With --update, both are the ones of a released build. STATUS is how its check for a new
      version went: unchecked, checking, newest, failed, or once one was found: downloading,
      downloaded, in-place, not-swapped, not-downloaded or not-writable. Nothing is asked for.
      With --site-list, it is open at the sites. With --site-form, the first site is being
      changed there. With --site-removal, it asks whether to remove the first site.
      With --title-bar, the picture is the whole window with its title bar.";

const LARGEST_SIDE: u32 = 8192;

struct Request {
    scale_factor: f32,
    size: Option<(u32, u32)>,
    visible: Visible,
    selection: Option<Selection>,
    settings: Option<PathBuf>,
    settings_page: Option<FirstShown>,
    update: Option<UpdateStatus>,
    site_dialog: Option<SiteDialog>,
    title_bar: bool,
    status_bar: bool,
    recording: Option<PathBuf>,
    until: Option<Duration>,
    from: Option<Duration>,
    rows_to_scroll: f64,
    in_live_mode: bool,
    with_comment_box: bool,
    refusal: Option<String>,
    picture: Option<PathBuf>,
    mouse: Option<Mouse>,
    path: PathBuf,
}

fn parse(mut arguments: impl Iterator<Item = String>) -> Option<Request> {
    let mut scale_factor = 1.0;
    let mut size = None;
    let mut visible = Visible::EVERYTHING;
    let mut selection = None;
    let mut settings = None;
    let mut settings_page = None;
    let mut update = None;
    let mut site_dialog = None;
    let mut title_bar = false;
    let mut status_bar = false;
    let mut recording = None;
    let mut until = None;
    let mut from = None;
    let mut rows_to_scroll = 0.0;
    let mut in_live_mode = false;
    let mut with_comment_box = false;
    let mut refusal = None;
    let mut picture = None;
    let mut mouse = None;
    let mut path = None;
    while let Some(argument) = arguments.next() {
        match argument.as_str() {
            "--scale" => scale_factor = arguments.next()?.parse().ok()?,
            "--size" => size = Some(parse_size(&arguments.next()?)?),
            "--blinked-out" => {
                visible = Visible {
                    cursor: false,
                    blinking_text: false,
                };
            }
            "--select" => selection = Some(parse_selection(&arguments.next()?)?),
            "--settings" => settings = Some(PathBuf::from(arguments.next()?)),
            "--settings-page" => settings_page = Some(FirstShown::Appearance),
            "--pictures-page" => settings_page = Some(FirstShown::Pictures),
            "--live-mode-page" => settings_page = Some(FirstShown::LiveMode),
            "--shortcuts-page" => settings_page = Some(FirstShown::Shortcuts),
            "--program-update-page" => settings_page = Some(FirstShown::ProgramUpdate),
            "--update" => update = Some(parse_update(&arguments.next()?)?),
            "--site-list" => site_dialog = Some(SiteDialog::List),
            "--site-form" => site_dialog = Some(SiteDialog::Form),
            "--site-removal" => site_dialog = Some(SiteDialog::Removal),
            "--title-bar" => title_bar = true,
            "--status-bar" => status_bar = true,
            "--replay" => recording = Some(PathBuf::from(arguments.next()?)),
            "--at" => until = Some(Duration::from_millis(arguments.next()?.parse().ok()?)),
            "--from" => from = Some(Duration::from_millis(arguments.next()?.parse().ok()?)),
            "--scroll" => rows_to_scroll = arguments.next()?.parse().ok()?,
            "--live" => in_live_mode = true,
            "--comment-box" => with_comment_box = true,
            "--refusal" => refusal = Some(arguments.next()?),
            "--picture" => picture = Some(PathBuf::from(arguments.next()?)),
            "--hover" | "--click" => {
                mouse = Some(Mouse {
                    position: parse_place(&arguments.next()?)?,
                    clicks: argument == "--click",
                });
            }
            flag if flag.starts_with("--") => return None,
            _ if path.is_some() => return None,
            out => path = Some(PathBuf::from(out)),
        }
    }
    let stops_without_a_recording = (until.is_some() || from.is_some()) && recording.is_none();
    let updates_nowhere =
        update.is_some() && !status_bar && settings_page != Some(FirstShown::ProgramUpdate);
    let refuses_without_a_box = refusal.is_some() && !with_comment_box;
    if stops_without_a_recording
        || updates_nowhere
        || refuses_without_a_box
        || !(0.5..=4.0).contains(&scale_factor)
    {
        return None;
    }
    Some(Request {
        scale_factor,
        size,
        visible,
        selection,
        settings,
        settings_page: site_dialog.map(|_| FirstShown::Sites).or(settings_page),
        update,
        site_dialog,
        title_bar,
        status_bar,
        recording,
        until,
        from,
        rows_to_scroll,
        in_live_mode,
        with_comment_box,
        refusal,
        picture,
        mouse,
        path: path?,
    })
}

fn parse_update(text: &str) -> Option<UpdateStatus> {
    let version = Version::new(1, 23, 0);
    Some(match text {
        "unchecked" => UpdateStatus::NotChecked,
        "checking" => UpdateStatus::Checking,
        "newest" => UpdateStatus::UpToDate,
        "failed" => UpdateStatus::CheckFailed(NoAnswer::Redirected.into()),
        "downloading" => UpdateStatus::Downloading {
            version,
            percent: Some(42),
        },
        "downloaded" => UpdateStatus::Downloaded(version),
        "in-place" => UpdateStatus::AlreadyInPlace(version),
        "not-swapped" => UpdateStatus::CannotSwapIn(version),
        "not-downloaded" => UpdateStatus::DownloadFailed(version, DownloadFailed::Different),
        "not-writable" => UpdateStatus::DownloadFailed(version, DownloadFailed::FolderNotWritable),
        _ => return None,
    })
}

fn parse_size(text: &str) -> Option<(u32, u32)> {
    let side = |text: &str| {
        let side = text.parse().ok()?;
        (1..=LARGEST_SIDE).contains(&side).then_some(side)
    };
    let (width, height) = text.split_once('x')?;
    Some((side(width)?, side(height)?))
}

fn parse_place(text: &str) -> Option<Point<Pixels>> {
    let (x, y) = text.split_once(',')?;
    Some(point(px(x.parse().ok()?), px(y.parse().ok()?)))
}

fn parse_selection(text: &str) -> Option<Selection> {
    let position = |text: &str| {
        let (row, column) = text.split_once(',')?;
        let (row, column) = (row.parse().ok()?, column.parse().ok()?);
        (row < ROWS && column < COLUMNS).then_some(Position { row, column })
    };
    let (one, other) = text.split_once('-')?;
    Some(Selection::between(position(one)?, position(other)?))
}

fn replayed_pages(
    path: &Path,
    from: Option<Duration>,
    until: Duration,
) -> Result<Vec<ScreenModel>> {
    let in_recording = || path.display().to_string();
    let text = std::fs::read_to_string(path).with_context(in_recording)?;
    let recording = Recording::parse(&text).with_context(in_recording)?;
    let from = from.unwrap_or(until);
    let last = recording.chunks_until(until).count();
    Ok(recording
        .chunks_until(until)
        .enumerate()
        .filter(|(index, chunk)| chunk.at >= from || index + 1 == last)
        .map(|(_, chunk)| replay_until(&recording, chunk.at).model)
        .collect())
}

fn settings_in(path: &Path) -> Result<Settings> {
    let (settings, problem) = SettingsFile::at(path.to_owned()).load();
    match problem {
        None => Ok(settings),
        Some(problem) => bail!("{}: {problem:?}", path.display()),
    }
}

fn run(request: &Request) -> Result<()> {
    let mut pages = match &request.recording {
        Some(path) => replayed_pages(path, request.from, request.until.unwrap_or(Duration::MAX))?,
        None => vec![fake_page()],
    };
    let shot = Shot {
        model: pages.pop().unwrap_or_default(),
        pages_before: pages,
        rows_to_scroll: request.rows_to_scroll,
        in_live_mode: request.in_live_mode,
        with_comment_box: request.with_comment_box,
        refusal: request.refusal.clone(),
        picture: match &request.picture {
            Some(path) => Some(std::fs::read(path).with_context(|| path.display().to_string())?),
            None => None,
        },
        mouse: request.mouse,
        visible: request.visible,
        selection: request.selection,
        settings: match &request.settings {
            Some(path) => settings_in(path)?,
            None => Settings::default(),
        },
        settings_page: request.settings_page,
        update: request.update.clone(),
        site_dialog: request.site_dialog,
        title_bar: request.title_bar,
        status_bar: request.status_bar,
        scale_factor: request.scale_factor,
        size: request.size.unwrap_or_else(|| {
            screenshot::first_window_size(request.scale_factor, request.title_bar)
        }),
    };
    screenshot::capture(shot)?.save(&request.path)?;
    Ok(())
}

fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let Some(request) = parse(std::env::args().skip(1)) else {
        eprintln!("{USAGE}");
        return ExitCode::FAILURE;
    };
    match run(&request) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("could not take the screenshot: {error:#}");
            ExitCode::FAILURE
        }
    }
}
