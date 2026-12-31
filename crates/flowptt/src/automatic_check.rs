use std::time::Duration;

use gpui::{App, AsyncApp, Context, Entity, Task};

use crate::{launch::LaunchMode, program_update::ProgramUpdate, settings_store::SettingsStore};

const BETWEEN_CHECKS: Duration = Duration::from_hours(24);
const LONGEST_WITHOUT_A_LOOK_AT_THE_CLOCK: Duration = Duration::from_hours(1);

pub fn follows_the_switch(
    update: &Entity<ProgramUpdate>,
    store: &Entity<SettingsStore>,
    mode: LaunchMode,
    cx: &mut App,
) {
    if mode != LaunchMode::Connected || update.read(cx).unsupported().is_some() {
        return;
    }
    let is_on =
        |store: &Entity<SettingsStore>, cx: &App| store.read(cx).settings().app_update.automatic;
    update.update(cx, |_, cx| {
        let mut checking = is_on(store, cx).then(|| check_now_and_every_day(cx));
        cx.observe(store, move |update, store, cx| {
            let is_on = is_on(&store, cx);
            if is_on && checking.is_none() {
                checking = Some(check_now_and_every_day(cx));
            } else if !is_on && checking.take().is_some() {
                update.stop();
            }
        })
        .detach();
    });
}

fn check_now_and_every_day(cx: &mut Context<ProgramUpdate>) -> Task<()> {
    cx.spawn(async move |update, cx| {
        while update.update(cx, |update, cx| update.check(cx)).is_ok() {
            a_day_even_if_the_computer_sleeps(cx).await;
        }
    })
}

async fn a_day_even_if_the_computer_sleeps(cx: &AsyncApp) {
    let clock = cx.background_executor();
    let end = clock.now() + BETWEEN_CHECKS;
    while let left = end.saturating_duration_since(clock.now())
        && !left.is_zero()
    {
        clock
            .timer(left.min(LONGEST_WITHOUT_A_LOOK_AT_THE_CLOCK))
            .await;
    }
}
