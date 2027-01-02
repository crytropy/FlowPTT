use std::time::Duration;

use bbs_net::recording::{Chunk, Recording};
use bbs_net::test_support::FakeServer;
use bbs_screen::{COLUMNS, ROWS};
use flowptt::grid_view::GridView;
use flowptt::live_window::LiveWindow;
use flowptt::look::Look;
use flowptt::passwords::Passwords;
use flowptt::program_update::ProgramUpdate;
use flowptt::settings::Settings;
use flowptt::settings_page::SettingsAccess;
use flowptt::settings_store::SettingsStore;
use flowptt::site_list::SiteTask;
use flowptt::typing_trial::TypingTrial;
use gpui::{AppContext, AsyncApp, Entity, EntityInputHandler, Focusable};
use gpui_kit::component::WindowExt;
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Input::Ime::{CFS_EXCLUDE, CFS_POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::TextServices::{
    CLSID_TF_InputProcessorProfiles, ITfInputProcessorProfileMgr,
    TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE, TF_IPPMF_FORPROCESS, TF_PROFILETYPE_INPUTPROCESSOR,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetClientRect, SendMessageW, WM_IME_STARTCOMPOSITION,
};
use windows::core::{GUID, w};

use crate::test_window::{
    BURSTS, KeyWithHeld, TestWindow, ToldToTheInputMethod, assert_bursts_keep_their_order,
    connected_session, wait_until,
};

const TRADITIONAL_CHINESE: u16 = 0x0404;
const MICROSOFT_INPUT_METHODS: GUID = GUID::from_u128(0xb115690a_ea02_48d5_a231_e3578d2fdf80);
const MICROSOFT_BOPOMOFO: GUID = GUID::from_u128(0xb2f9c502_1742_11d4_9790_0080c882687e);
const LONG_ENOUGH_FOR_THE_INPUT_METHOD: Duration = Duration::from_millis(300);
const LONG_ENOUGH_FOR_THE_NEXT_FRAMES: Duration = Duration::from_millis(200);
const NI_HAO: [VIRTUAL_KEY; 6] = [VK_S, VK_U, VK_3, VK_C, VK_L, VK_3];
const NI_HAO_SENT: &[u8] = b"\xa7\x41\xa6\x6e";

struct TypingInto {
    site: FakeServer,
    window: TestWindow,
    live: Entity<LiveWindow>,
    grid: Entity<GridView>,
}

impl TypingInto {
    async fn open(page: &[u8], cx: &mut AsyncApp) -> Self {
        let site = FakeServer::start(Recording {
            chunks: vec![Chunk {
                at: Duration::ZERO,
                bytes: page.to_vec(),
            }],
        });
        let session = connected_session(&site, cx).await;
        let opened = cx.new(|_| None);
        let opening = opened.clone();
        let build = move |window: &mut gpui::Window, cx: &mut gpui::App| {
            let built = cx.new(|cx| LiveWindow::new(session, window, cx));
            opening.write(cx, Some(built.clone()));
            built
        };
        let window = TestWindow::open_in_front(cx, build).await;
        let live = opened.read_with(cx, |live, _| live.clone()).unwrap();
        let grid = live.read_with(cx, |live, _| live.grid().clone());
        Self {
            site,
            window,
            live,
            grid,
        }
    }

    fn draw_with_font_size(&self, font_size: Option<u16>, cx: &mut AsyncApp) -> f32 {
        cx.update_window(self.window.gpui, |_, window, cx| {
            let look = Look {
                font_size,
                ..Look::default()
            };
            self.grid.update(cx, |grid, cx| grid.set_look(look, cx));
            window.draw(cx).clear(cx);
            window.scale_factor()
        })
        .unwrap()
    }

    fn compose(&self, text: &str, cx: &mut AsyncApp) {
        cx.update_window(self.window.gpui, |_, window, cx| {
            self.grid.update(cx, |grid, cx| {
                grid.replace_and_mark_text_in_range(None, text, None, window, cx);
            });
        })
        .unwrap();
    }

    fn page(&self, cx: &mut AsyncApp) -> String {
        self.grid
            .read_with(cx, |grid, cx| grid.shown_page(cx).snapshot())
    }

    async fn wait_for_page_with(&self, text: &str, cx: &mut AsyncApp) {
        wait_until(text, cx, |cx| self.page(cx).contains(text)).await;
    }

    async fn press(
        &self,
        key: VIRTUAL_KEY,
        held: Option<VIRTUAL_KEY>,
        cx: &mut AsyncApp,
    ) -> Vec<u8> {
        let already_sent = self.site.upstream().len();
        self.window.type_at_once(&[(key, held)]);
        cx.background_executor()
            .timer(LONG_ENOUGH_FOR_THE_INPUT_METHOD)
            .await;
        self.site.upstream()[already_sent..].to_vec()
    }
}

fn keys(keys: &[VIRTUAL_KEY]) -> Vec<KeyWithHeld> {
    keys.iter().map(|key| (*key, None)).collect()
}

pub async fn candidates_keep_off_the_cell_being_composed(
    font_size: Option<u16>,
    cx: &mut AsyncApp,
) {
    let mut told = Vec::new();
    let mut client = RECT::default();
    let mut scale_factor = 1.0;
    for page in [&b"\x1b[1;1Hx\x1b[1;1H"[..], b"\x1b[24;80Hx\x1b[24;80H"] {
        let typing = TypingInto::open(page, cx).await;
        typing.wait_for_page_with("x|", cx).await;
        unsafe {
            SendMessageW(typing.window.win32, WM_IME_STARTCOMPOSITION, None, None);
            GetClientRect(typing.window.win32, &mut client).unwrap();
        }
        typing.compose("a", cx);
        scale_factor = typing.draw_with_font_size(font_size, cx);
        cx.background_executor()
            .timer(LONG_ENOUGH_FOR_THE_NEXT_FRAMES)
            .await;
        told.push(typing.window.told_to_the_input_method());
    }
    for ToldToTheInputMethod {
        candidates,
        composition,
    } in &told
    {
        let cell = candidates.rcArea;
        assert_eq!(candidates.dwStyle, CFS_EXCLUDE, "candidates keep off");
        assert_eq!(
            (candidates.ptCurrentPos.x, candidates.ptCurrentPos.y),
            (cell.left, cell.bottom),
            "candidates open below the cell"
        );
        assert_eq!(composition.dwStyle, CFS_POINT);
        assert_eq!(
            (composition.ptCurrentPos.x, composition.ptCurrentPos.y),
            (cell.left, cell.top),
            "the composition starts at the top of the cell"
        );
    }
    let [first, last] = [told[0].candidates.rcArea, told[1].candidates.rcArea];
    let (columns, rows) = (COLUMNS as i32, ROWS as i32);
    let (cell_width, line_height) = (first.right - first.left, first.bottom - first.top);
    assert_eq!(
        (last.right - last.left, last.bottom - last.top),
        (cell_width, line_height),
        "every cell is as large"
    );
    assert_eq!(
        last.left - first.left,
        cell_width * (columns - 1),
        "whole cells across"
    );
    assert_eq!(
        last.top - first.top,
        line_height * (rows - 1),
        "whole cells down"
    );
    assert!((21..=24).contains(&(line_height * 10 / cell_width)));
    if let Some(font_size) = font_size {
        let half_an_em = f32::from(font_size) * scale_factor / 2.0;
        assert_eq!(cell_width, half_an_em as i32, "font size {font_size}");
    }
    let right_margin = client.right - last.right;
    assert!(
        (first.left - right_margin).abs() <= 1,
        "the grid is centered"
    );
    println!(
        "candidates keep off {first:?} for the first cell and {last:?} for the last with font size {font_size:?}"
    );
}

pub fn use_the_plain_us_layout() {
    unsafe {
        let us = LoadKeyboardLayoutW(w!("00000409"), KLF_NOTELLSHELL).unwrap();
        ActivateKeyboardLayout(us, KLF_SETFORPROCESS).unwrap();
    }
}

pub async fn use_microsoft_bopomofo(cx: &mut AsyncApp) -> bool {
    let activated = unsafe {
        CoCreateInstance(&CLSID_TF_InputProcessorProfiles, None, CLSCTX_INPROC_SERVER).and_then(
            |profiles: ITfInputProcessorProfileMgr| {
                profiles.ActivateProfile(
                    TF_PROFILETYPE_INPUTPROCESSOR,
                    TRADITIONAL_CHINESE,
                    &MICROSOFT_INPUT_METHODS,
                    &MICROSOFT_BOPOMOFO,
                    HKL::default(),
                    TF_IPPMF_FORPROCESS | TF_IPPMF_DONTCARECURRENTINPUTLANGUAGE,
                )
            },
        )
    };
    if let Err(error) = activated {
        println!("::warning::skipped: Microsoft Bopomofo is not installed here ({error})");
        return false;
    }
    let typing = TypingInto::open(b"", cx).await;
    let opens = typing.window.opens_its_input_method(cx).await;
    if !opens {
        println!(
            "::warning::skipped: Microsoft Bopomofo is registered here but does not open; run scripts/windows-test.sh"
        );
    }
    opens
}

pub async fn bopomofo_writes_chinese_on_the_grid(cx: &mut AsyncApp) {
    let typing = TypingInto::open(b"\x1b[5;11H", cx).await;
    typing.window.write_chinese(cx).await;

    typing.window.type_at_once(&keys(&NI_HAO[..2]));
    typing
        .wait_for_page_with("04 text    |          ㄋㄧ|", cx)
        .await;
    typing.window.type_at_once(&keys(&NI_HAO[2..]));
    typing
        .wait_for_page_with("04 text    |          你好|", cx)
        .await;
    for key in [
        VK_LEFT, VK_HOME, VK_RIGHT, VK_END, VK_PRIOR, VK_NEXT, VK_DOWN, VK_ESCAPE, VK_TAB,
    ] {
        let sent = typing.press(key, None, cx).await;
        assert_eq!(
            sent.escape_ascii().to_string(),
            "",
            "{key:?} while composing"
        );
        assert!(
            typing.page(cx).contains("你"),
            "{key:?} ended the composition"
        );
    }
    typing.window.type_at_once(&keys(&[VK_RETURN]));
    wait_until("confirmed text", cx, |_| !typing.site.upstream().is_empty()).await;
    cx.background_executor()
        .timer(LONG_ENOUGH_FOR_THE_INPUT_METHOD)
        .await;
    assert_eq!(
        typing.site.upstream().escape_ascii().to_string(),
        NI_HAO_SENT.escape_ascii().to_string()
    );
    assert!(typing.page(cx).starts_with("cursor 4,10\n"));

    for (key, held, bytes) in [
        (VK_RETURN, None, &b"\r"[..]),
        (VK_UP, None, b"\x1b[A"),
        (VK_ESCAPE, None, b"\x1b"),
        (VK_BACK, None, b"\x08"),
        (VK_X, Some(VK_CONTROL), b"\x18"),
    ] {
        assert_eq!(
            typing.press(key, held, cx).await,
            bytes,
            "{key:?} with nothing to confirm"
        );
    }

    typing.window.type_at_once(&keys(&NI_HAO));
    typing.wait_for_page_with("你好", cx).await;
    let sent = typing.press(VK_X, Some(VK_CONTROL), cx).await;
    assert_eq!(
        sent,
        [NI_HAO_SENT, b"\x18"].concat(),
        "Ctrl+X while composing"
    );

    assert_eq!(typing.press(VK_SHIFT, None, cx).await, b"");
    assert_eq!(typing.press(VK_A, None, cx).await, b"a", "after Shift");
    println!("Microsoft Bopomofo wrote Chinese on the grid");
}

pub async fn reconnecting_drops_what_bopomofo_is_composing(cx: &mut AsyncApp) {
    let typing = TypingInto::open(b"\x1b[5;11H", cx).await;
    typing.window.write_chinese(cx).await;
    typing.window.type_at_once(&keys(&NI_HAO));
    typing.wait_for_page_with("你好", cx).await;

    let live = typing.live.clone();
    cx.update_window(typing.window.gpui, |_, window, cx| {
        live.update(cx, |live, cx| live.reconnect(window, cx));
    })
    .unwrap();
    wait_until("second visit", cx, |cx| {
        typing.site.connection_count() == 2 && typing.page(cx).starts_with("cursor 4,10\n")
    })
    .await;
    cx.background_executor()
        .timer(LONG_ENOUGH_FOR_THE_INPUT_METHOD)
        .await;
    assert!(!typing.page(cx).contains("你好"));
    assert_eq!(
        typing
            .press(VK_RETURN, None, cx)
            .await
            .escape_ascii()
            .to_string(),
        "\\r",
        "Enter after reconnecting"
    );

    typing.window.write_chinese(cx).await;
    typing.window.type_at_once(&keys(&NI_HAO));
    typing.wait_for_page_with("你好", cx).await;
    let sent = typing.press(VK_RETURN, None, cx).await;
    assert_eq!(sent, NI_HAO_SENT, "composing after reconnecting");
    println!("reconnecting dropped what Microsoft Bopomofo was composing");
}

pub async fn bopomofo_keeps_the_order_of_fast_typing(cx: &mut AsyncApp) {
    let typing = TypingInto::open(b"", cx).await;
    typing.window.write_chinese(cx).await;
    let mut typed = keys(&NI_HAO);
    typed.extend([(VK_RETURN, None), (VK_RETURN, None), (VK_UP, None)]);
    typed.extend([(VK_X, Some(VK_CONTROL))]);
    let expected = [NI_HAO_SENT, b"\r\x1b[A\x18"].concat();
    assert_bursts_keep_their_order(&typing.window, &typing.site, &typed, &expected, cx).await;
    println!("{BURSTS} bursts of Chinese and keys kept their order");
}

struct Trial {
    window: TestWindow,
    trial: Entity<TypingTrial>,
}

impl Trial {
    async fn open(cx: &mut AsyncApp) -> Self {
        let opened = cx.new(|_| None);
        let opening = opened.clone();
        let window = TestWindow::open_in_front(cx, move |window, cx| {
            let built = cx.new(|cx| TypingTrial::new(window, cx));
            opening.write(cx, Some(built.clone()));
            built
        })
        .await;
        let trial = opened.read_with(cx, |trial, _| trial.clone()).unwrap();
        Self { window, trial }
    }

    fn move_to_the_field(&self, cx: &mut AsyncApp) {
        let trial = self.trial.clone();
        cx.update_window(self.window.gpui, |_, window, cx| {
            let field = trial.read(cx).field().focus_handle(cx);
            window.focus(&field, cx);
        })
        .unwrap();
    }

    fn in_the_field(&self, cx: &mut AsyncApp) -> String {
        let field = self.trial.read_with(cx, |trial, _| trial.field().clone());
        field.read_with(cx, |field, _| field.value().to_string())
    }

    fn on_the_grid(&self, cx: &mut AsyncApp) -> String {
        let grid = self.trial.read_with(cx, |trial, _| trial.grid().clone());
        grid.read_with(cx, |grid, cx| grid.shown_page(cx).snapshot())
    }

    fn sent(&self, cx: &mut AsyncApp) -> String {
        self.trial.read_with(cx, |trial, _| trial.sent_in_hex())
    }

    async fn press(&self, pressed: &[VIRTUAL_KEY], cx: &mut AsyncApp) {
        self.window.type_at_once(&keys(pressed));
        cx.background_executor()
            .timer(LONG_ENOUGH_FOR_THE_INPUT_METHOD)
            .await;
    }
}

pub async fn bopomofo_writes_chinese_in_a_component_library_field(cx: &mut AsyncApp) {
    let typing = Trial::open(cx).await;
    typing.move_to_the_field(cx);
    typing.window.write_chinese(cx).await;
    typing.window.type_at_once(&keys(&NI_HAO));
    wait_until("composition in the field", cx, |cx| {
        typing.in_the_field(cx) == "你好"
    })
    .await;
    typing
        .window
        .type_at_once(&keys(&[VK_LEFT, VK_RETURN, VK_LEFT, VK_BACK]));
    wait_until("confirmed text in the field", cx, |cx| {
        typing.in_the_field(cx) == "好"
    })
    .await;
    assert_eq!(typing.sent(cx), "");
    println!("Microsoft Bopomofo wrote Chinese in a gpui-kit field");
}

pub async fn leaving_the_grid_takes_no_composition_along(cx: &mut AsyncApp) {
    let typing = Trial::open(cx).await;
    typing.window.write_chinese(cx).await;
    typing.window.type_at_once(&keys(&NI_HAO));
    wait_until("composition on the grid", cx, |cx| {
        typing.on_the_grid(cx).contains("你好")
    })
    .await;

    typing.move_to_the_field(cx);
    cx.background_executor()
        .timer(LONG_ENOUGH_FOR_THE_INPUT_METHOD)
        .await;
    assert!(!typing.on_the_grid(cx).contains("你好"));
    typing.press(&[VK_RETURN], cx).await;
    assert_eq!(typing.in_the_field(cx), "", "after leaving the grid");
    assert_eq!(typing.sent(cx), "", "after leaving the grid");

    typing.window.write_chinese(cx).await;
    typing.press(&NI_HAO, cx).await;
    typing.press(&[VK_RETURN], cx).await;
    assert_eq!(typing.in_the_field(cx), "你好", "composing in the field");
    assert_eq!(typing.sent(cx), "", "composing in the field");
    println!("leaving the grid took nothing Microsoft Bopomofo was composing along");
}

pub async fn opening_the_site_form_takes_no_composition_along(cx: &mut AsyncApp) {
    let typing = Trial::open(cx).await;
    typing.window.write_chinese(cx).await;
    typing.window.type_at_once(&keys(&NI_HAO));
    wait_until("composition on the grid", cx, |cx| {
        typing.on_the_grid(cx).contains("你好")
    })
    .await;

    let store = cx.new(|_| SettingsStore::unsaved(Settings::default()));
    let passwords = cx.new(|_| Passwords::default());
    let access = SettingsAccess {
        store,
        passwords,
        update: cx.new(|_| ProgramUpdate::default()),
        grid: typing.trial.read_with(cx, |trial, _| trial.grid().clone()),
        connect_to: None,
        reopen: None,
    };
    cx.update_window(typing.window.gpui, |_, window, cx| {
        access.open_at_a_site(SiteTask::Add, window, cx);
    })
    .unwrap();
    cx.background_executor()
        .timer(LONG_ENOUGH_FOR_THE_INPUT_METHOD)
        .await;
    typing.press(&[VK_END], cx).await;
    let address = cx
        .update_window(typing.window.gpui, |_, window, cx| {
            let field = window.focused_input(cx).expect("the form has the keyboard");
            field.as_input().unwrap().read(cx).value().to_string()
        })
        .unwrap();
    assert_eq!(address, "wss://");
    assert_eq!(typing.sent(cx), "");
    println!("opening the site form took nothing Microsoft Bopomofo was composing along");
}
