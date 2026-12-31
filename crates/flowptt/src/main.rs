#![cfg_attr(not(test), windows_subsystem = "windows")]

use std::{
    cell::Cell,
    io,
    ops::ControlFlow,
    path::{Path, PathBuf},
    process::ExitCode,
    rc::Rc,
    sync::mpsc,
};

use flowptt::{
    app_data, automatic_check,
    exe_swap::ExeSwap,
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
    single_instance::{self, Claim, Doorbell},
    start_up, titled_window,
    typing_trial::TypingTrial,
    web_client::WebClient,
};
use gpui::{AnyWindowHandle, App, AppContext, AsyncApp, Context, Entity, Render, Task, Window};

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

fn answer_the_doorbell_once_open(
    opening: Opening,
    doorbell: Option<Doorbell>,
    log: Option<PathBuf>,
    cx: &mut App,
) {
    cx.spawn(async move |cx| match opening.await {
        Ok(window) => {
            if let Some(doorbell) = doorbell {
                come_forward_at_each_ring(window, doorbell, cx).await;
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

async fn come_forward_at_each_ring(window: AnyWindowHandle, doorbell: Doorbell, cx: &mut AsyncApp) {
    let (rang, rings) = async_channel::bounded(1);
    let listening = std::thread::Builder::new()
        .name("doorbell".to_owned())
        .spawn(move || answer_each_ring(&doorbell, &rang));
    if let Err(error) = listening {
        tracing::error!("could not listen for another start: {error}");
        return;
    }
    while let Ok(answer) = rings.recv().await {
        let came_forward = window
            .update(cx, |_, window, _| window.activate_window())
            .is_ok();
        let _ = answer.send(came_forward);
        if !came_forward {
            return;
        }
        tracing::info!("started again, so this window came forward");
    }
}

fn answer_each_ring(doorbell: &Doorbell, rang: &async_channel::Sender<mpsc::Sender<bool>>) {
    loop {
        let heard = doorbell.wait_for_ring(|| {
            let (answer, answered) = mpsc::channel();
            rang.send_blocking(answer).is_ok() && answered.recv().unwrap_or(false)
        });
        match heard {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::Unsupported => return,
            Err(error) => {
                tracing::error!("stopped listening for another start: {error}");
                return;
            }
        }
    }
}

fn claim_the_only_window(launch: Launch) -> ControlFlow<(), Option<Doorbell>> {
    match single_instance::claim(launch.mode.instance_name()) {
        Ok(Claim::First(doorbell)) => ControlFlow::Continue(Some(doorbell)),
        Ok(Claim::AlreadyRunning) => {
            tracing::info!("already running, so its window was brought forward instead");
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
    let ControlFlow::Continue(doorbell) = claim_the_only_window(launch) else {
        return ExitCode::SUCCESS;
    };
    let mut swap = swap_of_the_only_connected_window(launch, doorbell.as_ref());
    if let Some(swap) = &mut swap
        && swap.before_a_window_opens(|| ()).is_break()
    {
        return ExitCode::SUCCESS;
    }
    let to_reopen = swap.is_some().then(Rc::<Cell<bool>>::default);
    run(launch, doorbell, log.clone(), to_reopen.clone());
    match swap {
        Some(swap) if to_reopen.is_some_and(|to_reopen| to_reopen.get()) => {
            reopen(swap, log.as_deref())
        }
        Some(mut swap) => {
            swap.when_the_program_ends();
            ExitCode::SUCCESS
        }
        None => ExitCode::SUCCESS,
    }
}

fn reopen(mut swap: ExeSwap, log: Option<&Path>) -> ExitCode {
    if swap.swap_and_start_again(|| ()) {
        return ExitCode::SUCCESS;
    }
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

fn swap_of_the_only_connected_window(
    launch: Launch,
    doorbell: Option<&Doorbell>,
) -> Option<ExeSwap> {
    doorbell.filter(|_| launch.mode == LaunchMode::Connected)?;
    ExeSwap::of_this_program()
}

fn run(
    launch: Launch,
    doorbell: Option<Doorbell>,
    log: Option<PathBuf>,
    to_reopen: Option<Rc<Cell<bool>>>,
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
        let update = cx.new(program_update);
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
        answer_the_doorbell_once_open(opening, doorbell, log, cx);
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
