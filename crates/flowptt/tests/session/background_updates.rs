use flowptt::automatic_check::follows_the_switch;
use flowptt::launch::LaunchMode;
use flowptt::passwords::Passwords;
use flowptt::passwords_in_memory::PasswordsInMemory;
use flowptt::program_update::{DownloadFailed, NoAnswer, ProgramUpdate, UpdateStatus};
use flowptt::settings::Settings;
use flowptt::settings_store::SettingsStore;
use flowptt::updates_without_a_network::{UpdatesWithoutANetwork, made_up_release};
use gpui_kit::component::WindowExt;
use semver::Version;

use crate::live_mode::{live, long_thread};
use crate::long_page;

use super::*;

const VERSION: Version = Version::new(100, 0, 0);

#[derive(Clone, Copy, Debug)]
enum Ending {
    CheckFails,
    DownloadFails,
    Downloads,
}

impl Ending {
    const ALL: [Self; 3] = [Self::CheckFails, Self::DownloadFails, Self::Downloads];

    fn status(self) -> UpdateStatus {
        match self {
            Self::CheckFails => UpdateStatus::CheckFailed(NoAnswer::NotReached.into()),
            Self::DownloadFails => {
                UpdateStatus::DownloadFailed(VERSION, DownloadFailed::FolderNotWritable)
            }
            Self::Downloads => UpdateStatus::Downloaded(VERSION),
        }
    }
}

struct Updating {
    source: UpdatesWithoutANetwork,
    update: Entity<ProgramUpdate>,
    store: Entity<SettingsStore>,
}

impl Updating {
    fn beside(client: &mut Client) -> Self {
        let source = UpdatesWithoutANetwork::default();
        let settings = Settings::default();
        let store = client.cx.new(|_| SettingsStore::unsaved(settings));
        let update = client
            .cx
            .new(|_| ProgramUpdate::found_through(source.clone()));
        let passwords = Passwords::kept_in(PasswordsInMemory::default());
        let passwords = client.cx.new(|_| passwords);
        client.live.update(client.cx, |live, cx| {
            live.give_settings(store.clone(), passwords, update.clone(), cx);
        });
        client
            .cx
            .update(|_, cx| follows_the_switch(&update, &store, LaunchMode::Connected, cx));
        Self {
            source,
            update,
            store,
        }
    }

    fn check_again(&self, client: &mut Client) {
        for automatic in [false, true] {
            self.store.update(client.cx, |store, cx| {
                store.change(|settings| settings.app_update.automatic = automatic, cx);
            });
            client.cx.run_until_parked();
        }
    }

    fn assert_goes_unnoticed(
        &self,
        ending: Ending,
        client: &mut Client,
        is_undisturbed: impl Fn(&mut Client) -> bool,
    ) {
        let assert_undisturbed = |client: &mut Client| {
            client.next_frame();
            assert!(is_undisturbed(client), "{ending:?}");
            let has_dialog = client.cx.update(|window, cx| window.has_active_dialog(cx));
            assert!(!has_dialog, "{ending:?}");
        };
        assert_undisturbed(client);
        assert_eq!(self.status(client), UpdateStatus::Checking);
        match ending {
            Ending::CheckFails => self.source.answer(Err(NoAnswer::NotReached.into())),
            Ending::DownloadFails | Ending::Downloads => {
                self.source.answer(Ok(Some(made_up_release(VERSION))));
                self.source.download_reaches(50, Some(100));
                assert_undisturbed(client);
                let downloading = UpdateStatus::Downloading {
                    version: VERSION,
                    percent: Some(50),
                };
                assert_eq!(self.status(client), downloading);
                self.source.download_ends(match ending {
                    Ending::Downloads => Ok(()),
                    _ => Err(DownloadFailed::FolderNotWritable),
                });
            }
        }
        assert_undisturbed(client);
        assert_eq!(self.status(client), ending.status());
    }

    fn status(&self, client: &Client) -> UpdateStatus {
        self.update
            .read_with(client.cx, |update, _| update.status().clone())
    }
}

#[gpui::test]
fn the_grid_keeps_the_keyboard_and_what_is_being_composed(cx: &mut TestAppContext) {
    let site = site_sending(&[(0, b"a page")]);
    let mut client = Client::open(ConnectOptions::new(site.endpoint()), cx);
    client.wait_for_page_with("a page");
    client.compose("ㄓㄨㄥ");
    let updating = Updating::beside(&mut client);
    for ending in Ending::ALL {
        updating.assert_goes_unnoticed(ending, &mut client, |client| {
            client.grid_has_the_keyboard() && client.with_grid(|grid, _, _| grid.is_composing())
        });
        updating.check_again(&mut client);
    }
    client.confirm("中");
    client.cx.simulate_keystrokes("enter");
    let upstream = site.wait_for_upstream(|bytes| bytes.ends_with(b"\r"), TIMEOUT);
    assert_eq!(upstream, b"\xa4\xa4\r");
}

#[gpui::test]
fn live_mode_goes_on_and_keeps_the_comment_that_is_being_composed(cx: &mut TestAppContext) {
    let site = long_page::Site::with(long_thread());
    let mut client = live(&site, cx);
    client.cx.simulate_input("a");
    client.compose_in_the_comment_box("ㄏㄠ");
    let updating = Updating::beside(&mut client);
    for ending in Ending::ALL {
        updating.assert_goes_unnoticed(ending, &mut client, |client| {
            client.is_live() && client.is_composing_a_comment()
        });
        updating.check_again(&mut client);
    }
    client.confirm_in_the_comment_box("好");
    assert_eq!(client.typed(), "a好");
}
