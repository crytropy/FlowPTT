#![cfg_attr(not(test), windows_subsystem = "windows")]

use std::{
    cell::Cell,
    ops::ControlFlow,
    path::{Path, PathBuf},
    process::ExitCode,
    rc::Rc,
    time::Duration,
};

use async_channel::Receiver;

use flowptt::{
    app_data, automatic_check,
    exe_swap::{ExeSwap, NotSwapped},
    failure_notice::{self, Failure},
    fake_page::fake_page,
    following_settings::{grid_follows, next_connection_follows},
    grid_view::GridView,
    icons::Icons,
    launch::{self, Launch, LaunchMode},
    live_window::LiveWindow,
    log_file, mouse_selection,
    passwords::Passwords,
    program_update::ProgramUpdate,
    session::Session,
    settings_store::SettingsStore,
    single_instance::{self, Claim, Door, Ring},
    start_up, titled_window,
    typing_trial::TypingTrial,
    web_client::WebClient,
};
use gpui::{AnyWindowHandle, App, AppContext, AsyncApp, Context, Entity, Render, Task, Window};

const LONGEST_SWAP: Duration = Duration::from_secs(30);

fn quit_when_last_window_closes(cx: &mut App) {
    cx.on_window_closed(|cx, _window_id| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}

type Opening = Task<gpui::Result<AnyWindowHandle>>;

fn open_window<V: Render>(
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Opening {
    titled_window::open(titled_window::options(cx), cx, build)
}

fn once_open(opening: Opening, act: impl FnOnce(&mut App) + 'static, cx: &mut App) -> Opening {
    cx.spawn(async move |cx| {
        let window = opening.await?;
        cx.update(act);
        Ok(window)
    })
}

fn answer_the_door_once_open(
    opening: Opening,
    rings: Option<Receiver<Ring>>,
    log: Option<PathBuf>,
    cx: &mut App,
) {
    cx.spawn(async move |cx| match opening.await {
        Ok(window) => {
            if let Some(rings) = rings {
                come_forward_at_each_ring(window, rings, cx).await;
            }
        }
        Err(error) => {
            tracing::error!("could not open the window: {error:#}");
            failure_notice::tell_the_person(Failure::WindowDidNotOpen, log.as_deref());
            std::process::exit(1);
        }
    })
    .detach();
}

async fn come_forward_at_each_ring(
    window: AnyWindowHandle,
    rings: Receiver<Ring>,
    cx: &mut AsyncApp,
) {
    while let Ok(ring) = rings.recv().await {
        let came_forward = window
            .update(cx, |_, window, _| window.activate_window())
            .is_ok();
        ring.answer(came_forward);
        if !came_forward {
            return;
        }
        tracing::info!("started again, so this window came forward");
    }
}

type AnsweredDoor = Option<(Door, Receiver<Ring>)>;

fn claim_the_only_window(launch: Launch) -> ControlFlow<(), AnsweredDoor> {
    match single_instance::claim(launch.mode.instance_name()) {
        Ok(Claim::First(doorbell)) => ControlFlow::Continue(
            Door::answered_from_now_on(doorbell)
                .inspect_err(|error| tracing::error!("could not listen for another start: {error}"))
                .ok(),
        ),
        Ok(Claim::AlreadyRunning) => {
            tracing::info!("another start has a window or is about to open one, so this one ends");
            ControlFlow::Break(())
        }
        Err(error) => {
            tracing::error!(
                "could not tell whether it is already running, so it opens anyway: {error}"
            );
            ControlFlow::Continue(None)
        }
    }
}

#[cfg(windows)]
fn reach_the_terminal_it_was_started_from() {
    use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};

    let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
}

#[cfg(not(windows))]
fn reach_the_terminal_it_was_started_from() {}

fn main() -> ExitCode {
    let launch = match launch::parse(std::env::args_os().skip(1)) {
        Ok(launch) => launch,
        Err(usage) => {
            reach_the_terminal_it_was_started_from();
            eprintln!("{usage}");
            return ExitCode::FAILURE;
        }
    };
    let log = log_file::start();
    failure_notice::tell_the_person_about_panics(log.clone());
    let ControlFlow::Continue(answered) = claim_the_only_window(launch) else {
        return ExitCode::SUCCESS;
    };
    let ControlFlow::Continue(start) = swap_before_a_window_opens(launch, answered) else {
        return ExitCode::SUCCESS;
    };
    let Start { door, rings, swap } = start;
    let not_swapped = swap.as_ref().and_then(ExeSwap::not_swapped).cloned();
    let swap = swap.zip(door);
    let to_reopen = swap.is_some().then(Rc::<Cell<bool>>::default);
    run(launch, rings, log.clone(), to_reopen.clone(), not_swapped);
    match swap {
        Some((swap, door)) if to_reopen.is_some_and(|to_reopen| to_reopen.get()) => {
            reopen(swap, door, log.as_deref())
        }
        Some((mut swap, _still_held)) => {
            swap.when_the_program_ends();
            ExitCode::SUCCESS
        }
        None => ExitCode::SUCCESS,
    }
}

struct Start {
    door: Option<Door>,
    rings: Option<Receiver<Ring>>,
    swap: Option<ExeSwap>,
}

fn swap_before_a_window_opens(launch: Launch, answered: AnsweredDoor) -> ControlFlow<(), Start> {
    let (mut door, mut rings) = answered.unzip();
    let mut swap = door
        .as_ref()
        .filter(|_| launch.mode == LaunchMode::Connected)
        .and_then(|_| ExeSwap::of_this_program());
    if let (Some(swap), Some(held)) = (&mut swap, &mut door) {
        held.a_window_comes_within(LONGEST_SWAP);
        swap.before_a_window_opens(|| held.let_go())?;
        held.the_window_answers();
        if held.is_let_go() {
            (door, rings) = claim_the_only_window(launch)?.unzip();
        }
    }
    ControlFlow::Continue(Start { door, rings, swap })
}

fn reopen(mut swap: ExeSwap, mut door: Door, log: Option<&Path>) -> ExitCode {
    door.a_window_comes_within(LONGEST_SWAP);
    if swap.swap_and_start_again(|| door.let_go()) {
        return ExitCode::SUCCESS;
    }
    door.let_go();
    tracing::error!("the update did not happen, so this version opens again");
    failure_notice::tell_the_person(Failure::DidNotUpdate, log);
    match swap.start_this_version_again() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            tracing::error!("could not open this version again: {error}");
            failure_notice::tell_the_person(Failure::DidNotReopen, log);
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(feature = "screenshot"))]
fn program_update(cx: &mut Context<ProgramUpdate>) -> ProgramUpdate {
    ProgramUpdate::of_this_build(cx)
}

#[cfg(feature = "screenshot")]
fn program_update(cx: &mut Context<ProgramUpdate>) -> ProgramUpdate {
    flowptt::updates_without_a_network::downloaded_for_a_test(cx)
        .unwrap_or_else(|| ProgramUpdate::of_this_build(cx))
}

fn run(
    launch: Launch,
    rings: Option<Receiver<Ring>>,
    log: Option<PathBuf>,
    to_reopen: Option<Rc<Cell<bool>>>,
    not_swapped: Option<NotSwapped>,
) {
    gpui_kit::application().with_assets(Icons).run(move |cx| {
        start_up::set_up(cx).expect("the bundled font loads");
        mouse_selection::bind_keys(cx);
        match WebClient::start() {
            Ok(client) => cx.set_http_client(client),
            Err(error) => {
                tracing::error!("pictures and new versions cannot be downloaded: {error}")
            }
        }
        quit_when_last_window_closes(cx);
        let settings = cx.new(|_| SettingsStore::open(app_data::file("settings.toml")));
        let passwords = cx.new(|_| Passwords::of_this_computer());
        let update = cx.new(|cx| program_update(cx).after_not_swapping(not_swapped));
        let (checked, switched) = (update.clone(), settings.clone());
        let opening = match launch.mode {
            LaunchMode::FakePage => open_window(cx, move |_, cx| {
                let model = cx.new(|_| fake_page());
                let grid = cx.new(|cx| GridView::new(model, cx));
                grid_follows(&grid, &settings, launch.cursor_blinks, cx);
                grid
            }),
            LaunchMode::TypingTrial => open_window(cx, move |window, cx| {
                let trial = cx.new(|cx| {
                    TypingTrial::new(window, cx).with_settings(settings.clone(), passwords, update)
                });
                let grid = trial.read(cx).grid().clone();
                grid_follows(&grid, &settings, launch.cursor_blinks, cx);
                trial
            }),
            LaunchMode::Connected => open_window(cx, move |window, cx| {
                let site = settings.read(cx).settings().site();
                let session = cx.new(|cx| Session::start(&site, cx));
                next_connection_follows(&session, &settings, cx);
                let live = cx.new(|cx| {
                    let mut live = LiveWindow::new(session, window, cx);
                    live.give_settings(settings.clone(), passwords, update, cx);
                    if let Some(to_reopen) = to_reopen {
                        live.reopen_through(move || to_reopen.set(true), cx);
                    }
                    live.log_in_once(cx);
                    live
                });
                let grid = live.read(cx).grid().clone();
                grid_follows(&grid, &settings, launch.cursor_blinks, cx);
                live
            }),
        };
        let check = move |cx: &mut App| {
            automatic_check::follows_the_switch(&checked, &switched, launch.mode, cx);
        };
        let opening = once_open(opening, check, cx);
        answer_the_door_once_open(opening, rings, log, cx);
    });
}

#[cfg(test)]
mod action_macros_resolve_with_both_gpui_and_gpui_kit {
    use gpui::Action;

    gpui_kit::actions!(flowptt, [ThroughActionsMacro]);

    #[derive(Clone, Default, PartialEq, gpui::Action)]
    #[action(namespace = flowptt)]
    struct DerivedThroughGpui;

    #[derive(Clone, Default, PartialEq, gpui_kit::Action)]
    #[action(namespace = flowptt)]
    struct DerivedThroughGpuiKit;

    #[test]
    fn gpui_derive_uses_the_given_namespace() {
        assert_eq!(
            DerivedThroughGpui::name_for_type(),
            "flowptt::DerivedThroughGpui"
        );
    }

    #[test]
    fn gpui_kit_derive_uses_the_given_namespace() {
        assert_eq!(
            DerivedThroughGpuiKit::name_for_type(),
            "flowptt::DerivedThroughGpuiKit"
        );
    }

    #[test]
    fn gpui_kit_actions_macro_uses_the_given_namespace() {
        assert_eq!(
            ThroughActionsMacro::name_for_type(),
            "flowptt::ThroughActionsMacro"
        );
    }

    #[test]
    fn actions_from_both_macros_are_the_same_gpui_action_trait() {
        let actions: [Box<dyn Action>; 3] = [
            Box::new(DerivedThroughGpui),
            Box::new(DerivedThroughGpuiKit),
            Box::new(ThroughActionsMacro),
        ];
        let names: Vec<_> = actions.iter().map(|action| action.name()).collect();
        assert_eq!(
            names,
            [
                DerivedThroughGpui::name_for_type(),
                DerivedThroughGpuiKit::name_for_type(),
                ThroughActionsMacro::name_for_type(),
            ]
        );
    }
}
