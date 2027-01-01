use flowptt::program_update::{NoAnswer, ProgramUpdate, Unsupported, UpdateStatus};
use flowptt::updates_without_a_network::{UpdatesWithoutANetwork, made_up_release};
use gpui::{AppContext, Entity, TestAppContext};
use semver::Version;

use super::asking_github::{LATEST, github, release_of};
use super::computer::Computer;

fn check(update: &Entity<ProgramUpdate>, cx: &mut TestAppContext) -> UpdateStatus {
    update.update(cx, |update, cx| update.check(cx));
    cx.run_until_parked();
    status(update, cx)
}

fn status(update: &Entity<ProgramUpdate>, cx: &mut TestAppContext) -> UpdateStatus {
    update.read_with(cx, |update, _| update.status().clone())
}

#[gpui::test]
fn a_check_ends_with_what_was_answered_and_can_be_repeated(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = cx.new(|_| ProgramUpdate::found_through(source.clone()));
    assert_eq!(status(&update, cx), UpdateStatus::NotChecked);
    let newer = Version::new(100, 0, 0);
    for (answer, expected) in [
        (
            Err(NoAnswer::NotReached.into()),
            UpdateStatus::CheckFailed(NoAnswer::NotReached.into()),
        ),
        (Ok(None), UpdateStatus::UpToDate),
        (
            Ok(Some(made_up_release(newer.clone()))),
            UpdateStatus::Downloading {
                version: newer,
                percent: None,
            },
        ),
    ] {
        assert_eq!(check(&update, cx), UpdateStatus::Checking);
        source.answer(answer);
        cx.run_until_parked();
        assert_eq!(status(&update, cx), expected);
    }
    assert_eq!(source.times_asked(), 3);
}

#[gpui::test]
fn a_check_that_is_still_going_on_is_not_started_again(cx: &mut TestAppContext) {
    let source = UpdatesWithoutANetwork::default();
    let update = cx.new(|_| ProgramUpdate::found_through(source.clone()));
    check(&update, cx);
    assert_eq!(check(&update, cx), UpdateStatus::Checking);
    assert_eq!(source.times_asked(), 1);
}

#[gpui::test]
fn only_a_published_build_started_by_a_person_asks_github(cx: &mut TestAppContext) {
    let computer = Computer::of_this_build();
    let here = || Some(computer.swap_of_this_build());
    for (is_published, by_agent_or_ci, place, unsupported) in [
        (true, false, here(), None),
        (true, false, None, Some(Unsupported::NowhereToKeep)),
        (true, true, here(), Some(Unsupported::StartedByAgentOrCi)),
        (false, false, here(), Some(Unsupported::DevelopmentBuild)),
        (false, true, here(), Some(Unsupported::DevelopmentBuild)),
    ] {
        let (client, asked) = github(&[release_of(env!("CARGO_PKG_VERSION"))]);
        let update =
            cx.new(|_| ProgramUpdate::of_a_build(is_published, by_agent_or_ci, client, place));
        let why = update.read_with(cx, |update, _| update.unsupported());
        assert_eq!(why, unsupported);
        let status = check(&update, cx);
        if unsupported.is_none() {
            assert_eq!(status, UpdateStatus::UpToDate);
            assert_eq!(asked.addresses(), [LATEST]);
        } else {
            assert_eq!(status, UpdateStatus::NotChecked);
            assert!(asked.addresses().is_empty());
        }
    }
}
