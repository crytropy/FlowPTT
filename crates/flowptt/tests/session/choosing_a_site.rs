use std::net::TcpListener;

use flowptt::live_window::SITE_NOT_SAVED_NOTICE;
use flowptt::palette::Palette;
use flowptt::passwords::Passwords;
use flowptt::passwords_in_memory::PasswordsInMemory;
use flowptt::program_update::ProgramUpdate;
use flowptt::settings_store::SettingsStore;
use tempfile::TempDir;

use super::*;

const FIRST: &str = "wss://first.invalid/bbs";

fn listing(addresses: &[&str]) -> String {
    let listed = |address: &&str| format!("[[sites]]\naddress = \"{address}\"\n");
    addresses.iter().map(listed).collect()
}

struct Listed<'a> {
    client: Client<'a>,
    store: Entity<SettingsStore>,
    folder: TempDir,
    second: String,
    _server: FakeServer,
    _nobody_answers: TcpListener,
}

impl<'a> Listed<'a> {
    fn open(cx: &'a mut TestAppContext) -> Self {
        let nobody_answers = TcpListener::bind("127.0.0.1:0").unwrap();
        let second = format!("wss://{}/bbs", nobody_answers.local_addr().unwrap());
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.toml");
        std::fs::write(&path, listing(&[FIRST, &second])).unwrap();
        let store = cx.new(|_| SettingsStore::open(Some(path)));
        let passwords = cx.new(|_| Passwords::kept_in(PasswordsInMemory::default()));
        let update = cx.new(|_| ProgramUpdate::default());
        let server = FakeServer::start(Recording { chunks: vec![] });
        let destination = Destination {
            options: ConnectOptions::new(server.endpoint()),
            site: Site::websocket(FIRST).unwrap(),
        };
        let given = store.clone();
        let prepare = |live: &mut LiveWindow, cx: &mut Context<LiveWindow>| {
            live.give_settings(given, passwords, update, cx);
        };
        Self {
            client: Client::open_prepared(destination, prepare, cx),
            store,
            folder,
            second,
            _server: server,
            _nobody_answers: nobody_answers,
        }
    }

    fn connect_to(&mut self, address: &str) {
        let site = Site::websocket(address).unwrap();
        let live = self.client.live.clone();
        self.client.cx.update(|window, cx| {
            live.update(cx, |live, cx| live.connect_to(&site, window, cx));
        });
    }

    fn keep_the_file_from_being_saved(&self) -> impl FnOnce() + use<> {
        let in_the_way = self.folder.path().join("settings.toml.new");
        std::fs::create_dir(&in_the_way).unwrap();
        move || std::fs::remove_dir(&in_the_way).unwrap()
    }

    fn choose(&mut self, palette: Palette) {
        self.store.update(self.client.cx, |store, cx| {
            store.change(|settings| settings.palette = palette, cx);
        });
    }

    fn reconnect(&mut self) {
        let live = self.client.live.clone();
        self.client.cx.update(|window, cx| {
            live.update(cx, |live, cx| live.reconnect(window, cx));
        });
    }

    fn addresses_in_the_file(&self) -> Vec<String> {
        let file = std::fs::read_to_string(self.folder.path().join("settings.toml")).unwrap();
        let address = |line: &str| {
            Some(
                line.strip_prefix("address = \"")?
                    .trim_end_matches('"')
                    .to_owned(),
            )
        };
        file.lines().filter_map(address).collect()
    }
}

#[gpui::test]
fn a_chosen_site_that_was_saved_is_not_mentioned(cx: &mut TestAppContext) {
    let mut listed = Listed::open(cx);
    let second = listed.second.clone();
    listed.connect_to(&second);
    assert!(!listed.client.shows(SITE_NOT_SAVED_NOTICE));
    assert_eq!(listed.addresses_in_the_file(), [second.as_str(), FIRST]);
}

#[gpui::test]
fn a_chosen_site_that_could_not_be_saved_is_mentioned_until_the_file_has_it(
    cx: &mut TestAppContext,
) {
    let mut listed = Listed::open(cx);
    let second = listed.second.clone();
    let let_it_be_saved = listed.keep_the_file_from_being_saved();
    listed.connect_to(&second);
    assert!(listed.client.shows(SITE_NOT_SAVED_NOTICE));
    assert_eq!(listed.addresses_in_the_file(), [FIRST, second.as_str()]);

    listed.reconnect();
    assert!(listed.client.shows(SITE_NOT_SAVED_NOTICE));

    let_it_be_saved();
    listed.choose(Palette::Vga);
    assert!(!listed.client.shows(SITE_NOT_SAVED_NOTICE));
    assert_eq!(listed.addresses_in_the_file(), [second.as_str(), FIRST]);
}

#[gpui::test]
fn going_back_to_the_site_still_in_the_file_takes_the_mention_away(cx: &mut TestAppContext) {
    let mut listed = Listed::open(cx);
    let second = listed.second.clone();
    let _let_it_be_saved = listed.keep_the_file_from_being_saved();
    listed.connect_to(&second);
    assert!(listed.client.shows(SITE_NOT_SAVED_NOTICE));

    listed.connect_to(FIRST);
    assert!(!listed.client.shows(SITE_NOT_SAVED_NOTICE));

    listed.connect_to(&second);
    assert!(listed.client.shows(SITE_NOT_SAVED_NOTICE));
}
