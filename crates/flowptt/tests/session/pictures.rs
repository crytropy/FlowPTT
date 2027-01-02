use std::collections::HashMap;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, LazyLock, Mutex};
use std::task;
use std::time::Duration;

use bbs_screen::Position;
use flowptt::download::Progress;
use flowptt::grid_view::GRID;
use flowptt::link_mark::LinkMark;
use flowptt::long_page::LongPage;
use flowptt::picture_address::{PictureAddress, Preview};
use flowptt::picture_element::{COPY_ADDRESS, OPEN_IN_BROWSER, PICTURE};
use flowptt::picture_notice::{FAR_TOO_LARGE, LOAD_ANYWAY, NOTICE, TRY_AGAIN};
use flowptt::picture_size::PictureSize;
use flowptt::picture_store::{LARGEST_WITHOUT_ASKING, MOST_BYTES_KEPT, Seen};
use flowptt::settings::PictureSettings;
use flowptt::titled_window::TITLE_BAR_HEIGHT;
use flowptt::zoomed_picture::{
    COPY_ZOOMED_ADDRESS, DECODING, OPEN_ZOOMED_IN_BROWSER, STOP_ZOOMING, ZOOMED_BAR, ZOOMED_IMAGE,
    ZOOMED_PICTURE,
};
use futures::{AsyncRead, AsyncReadExt, io::Cursor};
use gpui::http_client::{AsyncBody, FakeHttpClient, Response};
use gpui::{
    EntityInputHandler, Modifiers, MouseDownEvent, MouseUpEvent, PlatformInput, TestAppContext,
    point, px, size,
};
use image::codecs::png::{CompressionType, FilterType, PngEncoder};
use image::{ExtendedColorType, Frame, ImageEncoder, Rgba, RgbaImage, codecs::gif::GifEncoder};

use crate::Client;
use crate::long_page::{Pager, Site};

pub(crate) const PICTURE_ROW: usize = 5;
const NARROWEST: f32 = 240.0;
const ROWS_OF_A_NOTICE: usize = 2;

#[derive(Clone)]
pub(crate) enum Answer {
    File(Vec<u8>),
    Redirect(&'static str),
    Announced(u64),
    Refused,
    NeverEnds,
    Stalls { sent: usize, whole: u64 },
}

#[derive(Clone, Default)]
pub(crate) struct Host {
    answers: Arc<Mutex<HashMap<String, Answer>>>,
    asked: Arc<Mutex<Vec<String>>>,
    pub(crate) headers: Arc<Mutex<Vec<String>>>,
}

impl Host {
    pub(crate) fn serving(answers: &[(&str, Answer)], cx: &mut TestAppContext) -> Self {
        let host = Self::default();
        for (address, answer) in answers {
            host.answer(address, answer.clone());
        }
        let serving = host.clone();
        let client = FakeHttpClient::create(move |request| {
            let address = request.uri().to_string();
            serving.asked.lock().unwrap().push(address.clone());
            let names = request.headers().keys().map(|name| name.to_string());
            serving.headers.lock().unwrap().extend(names);
            let answer = serving.answers.lock().unwrap().get(&address).cloned();
            async move {
                if matches!(answer, Some(Answer::NeverEnds)) {
                    std::future::pending::<()>().await;
                }
                let head = Response::builder();
                Ok(match answer.unwrap_or(Answer::Refused) {
                    Answer::File(file) => head.body(AsyncBody::from(file)),
                    Answer::Redirect(to) => head
                        .status(302)
                        .header("location", to)
                        .body(AsyncBody::empty()),
                    Answer::Announced(length) => head
                        .header("content-length", length)
                        .body(AsyncBody::empty()),
                    Answer::Stalls { sent, whole } => {
                        head.header("content-length", whole)
                            .body(AsyncBody::from_reader(
                                Cursor::new(vec![0; sent]).chain(NeverArrives),
                            ))
                    }
                    Answer::NeverEnds | Answer::Refused => {
                        head.status(404).body(AsyncBody::empty())
                    }
                }?)
            }
        });
        cx.update(|cx| cx.set_http_client(client));
        host
    }

    pub(crate) fn answer(&self, address: &str, answer: Answer) {
        self.answers
            .lock()
            .unwrap()
            .insert(address.to_owned(), answer);
    }

    pub(crate) fn asked(&self) -> Vec<String> {
        self.asked.lock().unwrap().clone()
    }
}

struct NeverArrives;

impl AsyncRead for NeverArrives {
    fn poll_read(
        self: Pin<&mut Self>,
        _: &mut task::Context<'_>,
        _: &mut [u8],
    ) -> task::Poll<io::Result<usize>> {
        task::Poll::Pending
    }
}

fn address_of_the_first(long: &LongPage) -> PictureAddress {
    match long.links().remove(0).preview {
        Preview::Picture(picture) => picture.address,
        Preview::Post(post) => panic!("{post:?} is not a picture"),
    }
}

pub(crate) fn png(width: u32, height: u32) -> Answer {
    type PngCache = HashMap<(u32, u32), Vec<u8>>;
    static PNGS: LazyLock<Mutex<PngCache>> = LazyLock::new(|| Mutex::new(HashMap::new()));
    if let Some(bytes) = PNGS.lock().unwrap().get(&(width, height)).cloned() {
        return Answer::File(bytes);
    }
    let pixels = vec![128u8; (width as usize) * (height as usize)];
    let mut file = Vec::new();
    PngEncoder::new_with_quality(&mut file, CompressionType::Fast, FilterType::NoFilter)
        .write_image(&pixels, width, height, ExtendedColorType::L8)
        .unwrap();
    PNGS.lock().unwrap().insert((width, height), file.clone());
    Answer::File(file)
}

fn padded_png(bytes: usize) -> Answer {
    let Answer::File(mut file) = png(100, 100) else {
        unreachable!()
    };
    file.resize(bytes, 0);
    Answer::File(file)
}

const SMALL_FRAME: [u8; 15] = [b',', 0, 0, 0, 0, 1, 0, 1, 0, 0, 2, 2, 0x44, 0x01, 0];

fn gif_of_dots(width: u16, height: u16, frames: usize) -> Answer {
    let mut file = b"GIF89a".to_vec();
    file.extend(width.to_le_bytes());
    file.extend(height.to_le_bytes());
    file.extend([0x80, 0, 0, 0, 0, 0, 255, 255, 255]);
    for _ in 0..frames {
        file.extend(SMALL_FRAME);
    }
    file.push(b';');
    Answer::File(file)
}

fn gif(frames: usize) -> Answer {
    let mut file = Vec::new();
    let pictures = (0..frames).map(|frame| {
        Frame::new(RgbaImage::from_pixel(
            60,
            40,
            Rgba([frame as u8 * 90, 0, 0, 255]),
        ))
    });
    GifEncoder::new(&mut file).encode_frames(pictures).unwrap();
    Answer::File(file)
}

pub(crate) fn article(rows: &[(usize, &str)], count: usize) -> Site {
    Site::with(Pager::new((1..=count).map(|number| {
        let text = rows.iter().find(|(row, _)| *row == number);
        vec![text.map_or(format!("line {number}"), |(_, text)| (*text).to_owned())]
    })))
}

impl Client<'_> {
    pub(crate) fn row_of(&mut self, text: &str) -> Option<usize> {
        self.text().iter().position(|line| line == text)
    }

    pub(crate) fn set_pictures(&mut self, settings: PictureSettings) {
        self.with_grid(|grid, _, cx| grid.set_picture_settings(settings, cx));
    }

    pub(crate) fn marks(&mut self) -> Vec<LinkMark> {
        self.with_grid(|grid, _, cx| {
            let links = grid.web_links(cx);
            links.iter().map(|link| grid.link_mark(link, cx)).collect()
        })
    }

    pub(crate) fn line_height(&mut self) -> f32 {
        let one = self.middle_of(Position { row: 1, column: 0 });
        let other = self.middle_of(Position { row: 2, column: 0 });
        f32::from(other.y - one.y)
    }

    fn drawn(&mut self) -> Option<Vec<u8>> {
        self.with_grid(|grid, _, cx| {
            let (long, _) = grid.long_page(cx).unwrap();
            let address = address_of_the_first(long);
            match grid.pictures().read(cx).see(&address) {
                Seen::Picture { image, .. } => image.as_bytes(0).map(|bytes| bytes[..4].to_vec()),
                _ => None,
            }
        })
    }

    fn colors_seen_in(&mut self, steps: usize) -> Vec<Vec<u8>> {
        let mut seen = Vec::new();
        for _ in 0..steps {
            self.cx.update(|window, cx| window.draw(cx).clear(cx));
            self.pass(FRAME);
            self.keep_running_for(Duration::from_millis(10));
            let drawn = self.drawn().expect("the picture is there");
            if seen.last() != Some(&drawn) {
                seen.push(drawn);
            }
        }
        seen
    }
}

const FRAME: Duration = Duration::from_millis(100);

const ONE: &str = "https://i.imgur.com/aaaaaaa.png";
const TWO: &str = "https://i.meee.com.tw/bbb.png";

#[gpui::test]
fn a_picture_opens_under_its_address(cx: &mut TestAppContext) {
    let host = Host::serving(&[(ONE, png(4000, 1000))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    assert_eq!(host.asked(), [ONE]);
    let bounds = client.cx.debug_bounds(PICTURE).unwrap();
    let grid = client.cx.debug_bounds(GRID).unwrap();
    assert!((bounds.center().x - grid.center().x).abs() < px(1.5));
    let row = client.middle_of(Position {
        row: PICTURE_ROW,
        column: 0,
    });
    assert!(bounds.top() < row.y && bounds.top() > row.y - px(client.line_height()));
    assert!((bounds.size.width / bounds.size.height - 4.0).abs() < 0.1);
    let rows = (f32::from(bounds.size.height) / client.line_height()).ceil() as usize;
    assert_eq!(client.row_of("line 6"), Some(PICTURE_ROW + rows));
    assert_eq!(client.row_of("line 4"), Some(3));
    assert!(host.headers.lock().unwrap().is_empty());
    assert_eq!(site.server.upstream(), b"");
}

#[gpui::test]
fn a_small_picture_is_not_enlarged(cx: &mut TestAppContext) {
    Host::serving(&[(ONE, png(30, 20))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    let scale = client.cx.update(|window, _| window.scale_factor());
    let bounds = client.cx.debug_bounds(PICTURE).unwrap();
    assert_eq!(f32::from(bounds.size.width) * scale, 30.0);
}

#[gpui::test]
fn only_listed_hosts_are_ever_asked(cx: &mut TestAppContext) {
    let host = Host::serving(
        &[
            (ONE, Answer::Redirect("https://example.com/a.png")),
            (TWO, Answer::Redirect("https://pbs.twimg.com/media/c.png")),
            ("https://pbs.twimg.com/media/c.png", png(20, 20)),
        ],
        cx,
    );
    let site = article(
        &[
            (3, ONE),
            (4, TWO),
            (5, "https://i.imgur.com.example/ddddddd.png"),
            (6, "https://imgur.com/a/eeeeeee"),
            (7, "https://meee.com.tw/fffffff"),
        ],
        100,
    );
    let mut client = site.reader(cx);
    client.settle();
    let mut asked = host.asked();
    asked.sort();
    assert_eq!(asked, [ONE, TWO, "https://pbs.twimg.com/media/c.png"]);
    assert!(client.shows(PICTURE) && client.shows(TRY_AGAIN));
}

#[gpui::test]
fn each_part_of_an_article_has_its_own_size_and_a_change_shows_at_once(cx: &mut TestAppContext) {
    let [body, signature, comment] =
        ["a", "b", "c"].map(|name| format!("https://i.imgur.com/{}.png", name.repeat(7)));
    let picture = || png(1600, 1600);
    let host = Host::serving(
        &[
            (&body, picture()),
            (&signature, picture()),
            (&comment, picture()),
        ],
        cx,
    );
    let site = article(
        &[
            (2, "-----"),
            (3, &body),
            (4, "--"),
            (5, &signature),
            (6, "※ 發信站: 批踢踢實業坊(ptt.cc)"),
            (7, &format!("推 somebody: {comment}")),
        ],
        20,
    );
    let mut client = site.reader(cx);
    client.settle();
    let mut asked = host.asked();
    asked.sort();
    assert_eq!(asked, [body.clone(), comment.clone()]);
    let rows_of_pictures = |client: &mut Client| -> Vec<usize> {
        client.with_grid(|grid, _, cx| {
            let (long, _) = grid.long_page(cx).unwrap();
            long.rows_of_pictures().values().copied().collect()
        })
    };
    let [normal, small] = rows_of_pictures(&mut client)[..] else {
        panic!("two pictures are open");
    };
    assert!(normal > small, "{normal} {small}");

    client.set_pictures(PictureSettings {
        body: PictureSize::Off,
        signature: PictureSize::Normal,
        comments: PictureSize::Normal,
        ..PictureSettings::default()
    });
    client.settle();
    assert_eq!(rows_of_pictures(&mut client), [normal, normal]);
    assert!(host.asked().contains(&signature));
}

#[gpui::test]
fn the_line_being_read_stays_when_a_picture_above_it_opens(cx: &mut TestAppContext) {
    let host = Host::serving(&[], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    client.press_until("space", "line 30");
    client.settle();
    let before = client.text();
    assert_eq!(client.row_of("line 6"), None);
    host.answer(ONE, png(500, 500));
    let address = client.with_grid(|grid, _, cx| {
        let (long, _) = grid.long_page(cx).unwrap();
        address_of_the_first(long)
    });
    client.with_grid(|grid, _, cx| {
        grid.pictures()
            .clone()
            .update(cx, |store, cx| store.try_again(&address, cx));
    });
    client.settle();
    assert_eq!(client.text(), before);
    client.press_until("up", ONE);
    assert!(client.shows(PICTURE));
}

#[gpui::test]
fn a_picture_that_does_not_open_can_be_tried_again(cx: &mut TestAppContext) {
    let host = Host::serving(&[], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    assert_eq!(
        client.row_of("line 6"),
        Some(PICTURE_ROW + ROWS_OF_A_NOTICE)
    );
    host.answer(ONE, png(100, 100));
    client.click(TRY_AGAIN);
    client.settle();
    assert!(client.shows(PICTURE) && !client.shows(TRY_AGAIN));
    assert_eq!(host.asked(), [ONE, ONE]);
    assert_eq!(site.server.upstream(), b"");
}

#[gpui::test]
fn a_file_that_is_not_a_picture_does_not_open(cx: &mut TestAppContext) {
    Host::serving(&[(ONE, Answer::File(b"<html>".to_vec()))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    assert!(client.shows(TRY_AGAIN));
}

#[gpui::test]
fn a_large_picture_is_loaded_only_after_a_click(cx: &mut TestAppContext) {
    let too_many = LARGEST_WITHOUT_ASKING.bytes + 1;
    let host = Host::serving(&[(ONE, Answer::Announced(too_many))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    assert_eq!(
        client.row_of("line 6"),
        Some(PICTURE_ROW + ROWS_OF_A_NOTICE)
    );
    host.answer(ONE, padded_png(too_many as usize));
    client.click(LOAD_ANYWAY);
    client.settle();
    assert!(client.shows(PICTURE) && !client.shows(LOAD_ANYWAY));
    assert_eq!(host.asked(), [ONE, ONE]);
    assert_eq!(site.server.upstream(), b"");
}

#[gpui::test]
fn a_picture_over_every_limit_says_so_and_a_click_does_nothing(cx: &mut TestAppContext) {
    let host = Host::serving(&[(ONE, Answer::Announced(1024 * 1024 * 1024))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    client.click(LOAD_ANYWAY);
    client.settle();
    assert!(client.shows(FAR_TOO_LARGE) && !client.shows(LOAD_ANYWAY));
    assert_eq!(
        client.row_of("line 6"),
        Some(PICTURE_ROW + ROWS_OF_A_NOTICE)
    );
    client.click(FAR_TOO_LARGE);
    client.settle();
    assert!(client.shows(FAR_TOO_LARGE) && !client.shows(ZOOMED_PICTURE));
    assert_eq!(host.asked(), [ONE, ONE]);
    assert_eq!(client.cx.opened_url(), None);
    assert_eq!(site.server.upstream(), b"");
}

#[gpui::test]
fn a_notice_stands_in_the_middle_of_its_rows_and_is_not_copied(cx: &mut TestAppContext) {
    Host::serving(&[], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    let notice = client.cx.debug_bounds(NOTICE).unwrap();
    let grid = client.cx.debug_bounds(GRID).unwrap();
    let edge_above = |row, client: &mut Client| {
        let middle = client.middle_of(Position { row, column: 0 });
        middle.y - px(client.line_height() / 2.0)
    };
    let top = edge_above(PICTURE_ROW, &mut client);
    let bottom = edge_above(PICTURE_ROW + ROWS_OF_A_NOTICE, &mut client);
    assert!(top <= notice.top() && notice.bottom() <= bottom);
    assert!(((notice.top() - top) - (bottom - notice.bottom())).abs() < px(1.5));
    assert!((notice.center().x - grid.center().x).abs() < px(1.5));
    let last = client.row_of("line 6").unwrap();
    client.drag(
        Position { row: 3, column: 0 },
        Position {
            row: last,
            column: 5,
        },
    );
    assert_eq!(
        client.copied().as_deref(),
        Some(format!("line 4\n{ONE}\nline 6").as_str())
    );
}

#[gpui::test]
fn a_picture_that_never_said_how_large_it_is_stops_at_the_limit(cx: &mut TestAppContext) {
    let too_many = LARGEST_WITHOUT_ASKING.bytes + 1;
    Host::serving(&[(ONE, padded_png(too_many as usize))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    assert!(client.shows(LOAD_ANYWAY) && !client.shows(PICTURE));
}

#[gpui::test]
fn a_picture_with_too_many_pixels_is_not_opened(cx: &mut TestAppContext) {
    Host::serving(&[(ONE, gif_of_dots(60_000, 1_000, 1))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    assert!(client.shows(LOAD_ANYWAY));
}

#[gpui::test]
fn a_gif_with_a_huge_canvas_shows_only_its_first_frame(cx: &mut TestAppContext) {
    Host::serving(&[(ONE, gif_of_dots(4_100, 1_000, 3))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    assert_eq!(client.colors_seen_in(5).len(), 1);
}

#[gpui::test]
fn a_gif_stops_before_a_frame_larger_than_its_canvas(cx: &mut TestAppContext) {
    let Answer::File(mut file) = gif(2) else {
        unreachable!()
    };
    file.pop();
    let mut oversized = SMALL_FRAME;
    oversized[5..9].copy_from_slice(&[0, 0x40, 0, 0x40]);
    file.extend(oversized);
    file.push(b';');
    Host::serving(&[(ONE, Answer::File(file))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    let mut seen = client.colors_seen_in(8);
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 2);
}

#[gpui::test]
fn turning_pictures_off_stops_the_ones_still_waiting(cx: &mut TestAppContext) {
    let addresses: Vec<String> = (0..10)
        .map(|number| format!("https://i.imgur.com/wait{number:03}.png"))
        .collect();
    let answers: Vec<(&str, Answer)> = addresses
        .iter()
        .map(|address| (address.as_str(), Answer::NeverEnds))
        .collect();
    let host = Host::serving(&answers, cx);
    let rows: Vec<(usize, &str)> = addresses
        .iter()
        .enumerate()
        .map(|(index, address)| (3 + index, address.as_str()))
        .collect();
    let site = article(&rows, 100);
    let mut client = site.reader(cx);
    client.settle();
    let asked = host.asked().len();
    assert_eq!(asked, 4);
    client.set_pictures(PictureSettings {
        body: PictureSize::Off,
        ..PictureSettings::default()
    });
    client.settle();
    assert_eq!(host.asked().len(), asked);
}

#[gpui::test]
fn end_stays_at_the_end_while_pictures_open(cx: &mut TestAppContext) {
    let host = Host::serving(&[(ONE, png(1000, 1000))], cx);
    let site = article(&[(195, ONE)], 200);
    let mut client = site.reader(cx);
    client.key("end");
    client.wait_for_page_with("line 200");
    client.settle();
    assert_eq!(host.asked(), [ONE]);
    assert_eq!(client.text()[22], "line 200");
}

#[gpui::test]
fn a_gif_plays_until_it_is_turned_off_and_then_shows_its_first_frame(cx: &mut TestAppContext) {
    let host = Host::serving(&[(ONE, gif(3))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    let first = client.drawn();
    let mut seen = client.colors_seen_in(8);
    assert!(seen.len() >= 5, "{seen:?}");
    seen.sort();
    seen.dedup();
    assert_eq!(seen.len(), 3);
    client.set_pictures(PictureSettings {
        animate: false,
        ..PictureSettings::default()
    });
    client.settle();
    assert_eq!(client.drawn(), first);
    assert_eq!(client.colors_seen_in(5).len(), 1);
    client.set_pictures(PictureSettings::default());
    client.settle();
    assert!(client.colors_seen_in(5).len() > 1);
    assert_eq!(host.asked(), [ONE]);
}

#[gpui::test]
fn a_gif_too_long_to_keep_every_frame_still_plays(cx: &mut TestAppContext) {
    const FRAMES: usize = 3_000;
    Host::serving(&[(ONE, gif_of_dots(200, 200, FRAMES))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    let every_frame = (200 * 200 * 4 * FRAMES) as u64;
    assert!(every_frame > MOST_BYTES_KEPT);
    let shown = |client: &mut Client| {
        client.with_grid(|grid, _, cx| {
            let (long, _) = grid.long_page(cx).unwrap();
            let address = address_of_the_first(long);
            match grid.pictures().read(cx).see(&address) {
                Seen::Picture { image, .. } => image.id,
                _ => panic!("the picture is there"),
            }
        })
    };
    let before = shown(&mut client);
    client.pass(FRAME);
    client.settle();
    assert_ne!(shown(&mut client), before);
    let kept = client.with_grid(|grid, _, cx| grid.pictures().read(cx).bytes_kept());
    assert!(kept < 1024 * 1024, "{kept}");
}

#[gpui::test]
fn a_gif_out_of_sight_stands_still(cx: &mut TestAppContext) {
    Host::serving(&[(ONE, gif(3))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    assert!(client.colors_seen_in(5).len() > 1);
    client.press_until("space", "line 60");
    client.settle();
    assert!(!client.shows(PICTURE));
    assert_eq!(client.colors_seen_in(5).len(), 1);
}

#[gpui::test]
fn copying_across_a_picture_copies_only_text(cx: &mut TestAppContext) {
    Host::serving(&[(ONE, png(100, 100))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    let last = client.row_of("line 6").unwrap();
    client.drag(
        Position { row: 3, column: 0 },
        Position {
            row: last,
            column: 5,
        },
    );
    assert_eq!(
        client.copied().as_deref(),
        Some(format!("line 4\n{ONE}\nline 6").as_str())
    );
}

#[gpui::test]
fn a_zoomed_picture_takes_every_key_until_it_is_closed(cx: &mut TestAppContext) {
    Host::serving(&[(ONE, png(3000, 2000))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    client.click(PICTURE);
    client.settle();
    let cover = client.cx.debug_bounds(ZOOMED_PICTURE).unwrap();
    let window = client.cx.update(|window, _| window.viewport_size());
    assert_eq!(cover.origin, point(px(0.0), px(TITLE_BAR_HEIGHT)));
    assert_eq!(cover.bottom_right(), point(window.width, window.height));
    for key in ["space", "x", "end", "enter", "ctrl-x", "down"] {
        client.key(key);
    }
    client.with_grid(|grid, window, cx| grid.replace_text_in_range(None, "推", window, cx));
    assert!(client.shows(ZOOMED_PICTURE));
    client.key("escape");
    assert!(!client.shows(ZOOMED_PICTURE));
    client.click(PICTURE);
    client.settle();
    client.cx.simulate_click(
        point(px(5.0), px(TITLE_BAR_HEIGHT + 5.0)),
        Modifiers::none(),
    );
    assert!(!client.shows(ZOOMED_PICTURE));
    client.settle();
    assert_eq!(client.first_line(), "line 1");
    assert_eq!(site.server.upstream(), b"");
}

#[gpui::test]
fn a_zoomed_picture_leaves_room_for_its_bar_and_says_how_large_it_is(cx: &mut TestAppContext) {
    for (width, height, told) in [
        (3000, 2000, "3000 × 2000"),
        (300, 4000, "300 × 4000"),
        (6000, 300, "6000 × 300"),
        (120, 80, "120 × 80"),
    ] {
        Host::serving(&[(ONE, png(width, height))], cx);
        let site = article(&[(PICTURE_ROW, ONE)], 100);
        let mut client = site.reader(cx);
        client.settle();
        client.click(PICTURE);
        client.settle();
        assert!(client.shows(told) && !client.shows(DECODING));
        let [cover, image, bar] = [ZOOMED_PICTURE, ZOOMED_IMAGE, ZOOMED_BAR]
            .map(|name| client.cx.debug_bounds(name).unwrap());
        let least = px(16.0);
        assert!(image.left() - cover.left() >= least && cover.right() - image.right() >= least);
        assert!(image.top() - cover.top() >= least && bar.top() - image.bottom() >= least);
        assert!(cover.bottom() - bar.bottom() >= least);
        let ratio = image.size.width / image.size.height;
        assert!((ratio / (width as f32 / height as f32) - 1.0).abs() < 0.05);
        let scale = client.cx.update(|window, _| window.scale_factor());
        assert!(f32::from(image.size.width) * scale <= width as f32 + 0.5);
    }
}

#[gpui::test]
fn the_bar_of_a_zoomed_picture_fits_the_narrowest_window(cx: &mut TestAppContext) {
    Host::serving(&[(ONE, png(6000, 3000))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    client.click(PICTURE);
    client.settle();
    for width in [460.0, 440.0, 300.0, NARROWEST] {
        client.cx.simulate_resize(size(px(width), px(400.0)));
        client.settle();
        let cover = client.cx.debug_bounds(ZOOMED_PICTURE).unwrap();
        for part in [ZOOMED_BAR, "6000 × 3000", STOP_ZOOMING] {
            let part = client.cx.debug_bounds(part).unwrap();
            assert!(
                cover.left() <= part.left() && part.right() <= cover.right(),
                "{width}"
            );
        }
    }
    client.click(STOP_ZOOMING);
    assert!(!client.shows(ZOOMED_PICTURE));
}

#[gpui::test]
fn the_button_of_a_notice_fits_a_small_window(cx: &mut TestAppContext) {
    let host = Host::serving(&[], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    for width in [480.0, 300.0, NARROWEST] {
        client.cx.simulate_resize(size(px(width), px(width)));
        client.settle();
        let notice = client.cx.debug_bounds(NOTICE).unwrap();
        let button = client.cx.debug_bounds(TRY_AGAIN).unwrap();
        assert!(
            notice.left() < button.left() && button.right() <= notice.right(),
            "{width}"
        );
        assert!(
            notice.top() <= button.top() && button.bottom() <= notice.bottom(),
            "{width}"
        );
    }
    host.answer(ONE, png(100, 100));
    client.click(TRY_AGAIN);
    client.settle();
    assert!(client.shows(PICTURE));
}

#[gpui::test]
fn a_zoomed_picture_says_that_it_is_being_decoded(cx: &mut TestAppContext) {
    Host::serving(&[(ONE, png(3000, 2000))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    let position = client.cx.debug_bounds(PICTURE).unwrap().center();
    client.cx.update(|window, cx| {
        let down = MouseDownEvent {
            position,
            click_count: 1,
            ..MouseDownEvent::default()
        };
        let up = MouseUpEvent {
            position,
            click_count: 1,
            ..MouseUpEvent::default()
        };
        window.dispatch_event(PlatformInput::MouseDown(down), cx);
        window.dispatch_event(PlatformInput::MouseUp(up), cx);
        window.draw(cx).clear(cx);
    });
    assert!(client.cx.debug_bounds(DECODING).is_some());
    assert!(client.cx.debug_bounds(ZOOMED_BAR).is_none());
    client.settle();
    assert!(client.shows(ZOOMED_IMAGE) && client.shows(ZOOMED_BAR) && !client.shows(DECODING));
}

#[gpui::test]
fn only_the_backdrop_and_the_close_button_close_a_zoomed_picture(cx: &mut TestAppContext) {
    Host::serving(&[(ONE, png(3000, 2000))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    client.click(PICTURE);
    client.settle();
    client.click(ZOOMED_IMAGE);
    assert!(client.shows(ZOOMED_PICTURE));
    client.click("3000 × 2000");
    assert!(client.shows(ZOOMED_PICTURE));
    client.click(COPY_ZOOMED_ADDRESS);
    assert_eq!(client.on_the_clipboard().as_deref(), Some(ONE));
    assert_eq!(client.cx.opened_url(), None);
    client.click(OPEN_ZOOMED_IN_BROWSER);
    assert_eq!(client.cx.opened_url().as_deref(), Some(ONE));
    assert!(client.shows(ZOOMED_PICTURE));
    client.key("space");
    client.click(STOP_ZOOMING);
    assert!(!client.shows(ZOOMED_PICTURE));
    client.settle();
    assert_eq!(client.first_line(), "line 1");
    assert_eq!(site.server.upstream(), b"");
    client.key("down");
    assert_eq!(client.first_line(), "line 2");
}

#[gpui::test]
fn pictures_out_of_sight_make_room_and_come_back_when_scrolled_to(cx: &mut TestAppContext) {
    const PICTURES: usize = 10;
    let addresses: Vec<String> = (0..PICTURES)
        .map(|number| format!("https://i.imgur.com/big{number:04}.png"))
        .collect();
    let bytes = MOST_BYTES_KEPT as usize / 5;
    let answers: Vec<(&str, Answer)> = addresses
        .iter()
        .map(|address| (address.as_str(), padded_png(bytes)))
        .collect();
    let host = Host::serving(&answers, cx);
    let rows: Vec<(usize, &str)> = addresses
        .iter()
        .enumerate()
        .map(|(index, address)| (3 + index * 20, address.as_str()))
        .collect();
    let site = article(&rows, 220);
    let mut client = site.reader(cx);
    client.press_until("space", "line 220");
    client.settle();
    let kept = client.with_grid(|grid, _, cx| grid.pictures().read(cx).bytes_kept());
    assert!(kept <= MOST_BYTES_KEPT, "{kept}");
    let asked_for_the_first = |host: &Host| {
        let asked = host.asked();
        asked.iter().filter(|asked| **asked == addresses[0]).count()
    };
    assert_eq!(asked_for_the_first(&host), 1);
    let height = client.with_grid(|grid, _, cx| grid.long_page(cx).unwrap().0.lowest_top());
    client.key("home");
    client.settle();
    assert!(client.shows(PICTURE));
    assert_eq!(asked_for_the_first(&host), 2);
    let height_after = client.with_grid(|grid, _, cx| grid.long_page(cx).unwrap().0.lowest_top());
    assert_eq!(height_after, height);
}

const VIDEO: &str = "https://youtu.be/dQw4w9WgXcQ?t=42";
const LARGE_THUMBNAIL: &str = "https://i.ytimg.com/vi/dQw4w9WgXcQ/hq720.jpg";
const SMALL_THUMBNAIL: &str = "https://i.ytimg.com/vi/dQw4w9WgXcQ/mqdefault.jpg";

#[gpui::test]
fn a_click_on_the_thumbnail_of_a_video_opens_its_address(cx: &mut TestAppContext) {
    let host = Host::serving(&[(SMALL_THUMBNAIL, png(320, 180))], cx);
    let site = article(&[(PICTURE_ROW, VIDEO)], 100);
    let mut client = site.reader(cx);
    client.settle();
    assert_eq!(host.asked(), [LARGE_THUMBNAIL, SMALL_THUMBNAIL]);
    assert_eq!(client.marks(), [LinkMark::Shown]);
    let left = client.middle_of(Position { row: 0, column: 0 });
    let right = client.middle_of(Position { row: 0, column: 32 });
    let thumbnail = client.cx.debug_bounds(PICTURE).unwrap();
    assert!((thumbnail.size.width - (right.x - left.x)).abs() < px(1.0));
    client.hover(PICTURE);
    assert!(!client.shows(COPY_ADDRESS));
    client.click(PICTURE);
    assert_eq!(client.cx.opened_url().as_deref(), Some(VIDEO));
    assert!(!client.shows(ZOOMED_PICTURE));
    assert_eq!(site.server.upstream(), b"");
}

#[gpui::test]
fn the_buttons_over_a_picture_copy_and_open_its_address_without_zooming(cx: &mut TestAppContext) {
    const WRITTEN: &str = "http://imgur.com/aaaaaaa";
    const ADDRESS: &str = "https://i.imgur.com/aaaaaaa.jpg";
    Host::serving(&[(ADDRESS, png(4000, 1000))], cx);
    let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
    let mut client = site.reader(cx);
    client.settle();
    assert!(!client.shows(COPY_ADDRESS) && !client.shows(OPEN_IN_BROWSER));
    client.hover(PICTURE);
    let picture = client.cx.debug_bounds(PICTURE).unwrap();
    for button in [COPY_ADDRESS, OPEN_IN_BROWSER] {
        let button = client.cx.debug_bounds(button).unwrap();
        assert!(picture.contains(&button.origin) && picture.contains(&button.bottom_right()));
    }
    client.hover(COPY_ADDRESS);
    client.click(COPY_ADDRESS);
    assert_eq!(client.on_the_clipboard().as_deref(), Some(ADDRESS));
    assert_eq!(client.cx.opened_url(), None);
    client.click(OPEN_IN_BROWSER);
    assert_eq!(client.cx.opened_url().as_deref(), Some(ADDRESS));
    assert!(!client.shows(ZOOMED_PICTURE));
    assert_eq!(site.server.upstream(), b"");
    client.key("down");
    assert_eq!(client.first_line(), "line 2");
}

#[gpui::test]
fn a_picture_too_small_for_the_buttons_can_still_be_zoomed(cx: &mut TestAppContext) {
    Host::serving(&[(ONE, png(40, 300))], cx);
    let site = article(&[(PICTURE_ROW, ONE)], 100);
    let mut client = site.reader(cx);
    client.settle();
    client.hover(PICTURE);
    assert!(!client.shows(COPY_ADDRESS) && !client.shows(OPEN_IN_BROWSER));
    client.click(PICTURE);
    client.settle();
    assert!(client.shows(ZOOMED_PICTURE));
}

#[gpui::test]
fn a_link_says_whether_its_picture_is_shown(cx: &mut TestAppContext) {
    let too_many = LARGEST_WITHOUT_ASKING.bytes + 1;
    let [broken, large] =
        ["b", "l"].map(|name| format!("https://i.imgur.com/{}.png", name.repeat(7)));
    let stalls = Answer::Stalls {
        sent: 100,
        whole: 400,
    };
    Host::serving(
        &[
            (ONE, png(20, 20)),
            (TWO, stalls),
            (&large, Answer::Announced(too_many)),
        ],
        cx,
    );
    let site = article(
        &[
            (3, "https://www.ptt.cc/bbs/index.html"),
            (4, ONE),
            (5, TWO),
            (6, &broken),
            (7, &large),
            (8, "https://example.com/photo.jpg"),
        ],
        100,
    );
    let mut client = site.reader(cx);
    client.settle();
    let loading = LinkMark::Loading(Progress {
        read: 100,
        whole: Some(400),
    });
    let (plain, shown) = (LinkMark::Plain, LinkMark::Shown);
    assert_eq!(client.marks(), [plain, shown, loading, plain, plain, plain]);
    client.set_pictures(PictureSettings {
        body: PictureSize::Off,
        ..PictureSettings::default()
    });
    client.settle();
    assert_eq!(client.marks(), [plain; 6]);
}
