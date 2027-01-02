use std::sync::Arc;

use bbs_screen::Position;
use flowptt::link_mark::LinkMark;
use flowptt::paint_plan::CellMetrics;
use flowptt::picture_notice::{FAR_TOO_LARGE, LOAD_ANYWAY, TRY_AGAIN};
use flowptt::picture_size::PictureSize;
use flowptt::picture_store::LARGEST_WITHOUT_ASKING;
use flowptt::settings::PictureSettings;
use flowptt::x_post::XPost;
use flowptt::x_post_card::XPostCard;
use flowptt::x_post_element::{
    LEADS_TO_THE_POST, LENGTH_OF_A_VIDEO, POST, POST_AVATAR, POST_PICTURE,
};
use flowptt::x_post_store::MOST_BYTES;
use flowptt::zoomed_picture::ZOOMED_PICTURE;
use gpui::{Modifiers, TestAppContext, px};
use serde_json::{Value, json};

use crate::Client;
use crate::pictures::{Answer, Host, PICTURE_ROW, article, png};

const WRITTEN: &str = "https://x.com/somebody/status/123?s=46";
const ASKED_FOR: &str = "https://api.fxtwitter.com/i/status/123/zh-tw";
const AVATAR: &str = "https://pbs.twimg.com/profile_images/1/a_200x200.jpg";
const COVER: &str = "https://pbs.twimg.com/amplify_video_thumb/1/img/b.jpg";

const ON: PictureSettings = PictureSettings {
    body: PictureSize::Normal,
    signature: PictureSize::Off,
    comments: PictureSize::Small,
    animate: true,
    posts_on_x: true,
};

const OFF: PictureSettings = PictureSettings {
    posts_on_x: false,
    ..ON
};

fn photo(name: &str) -> Value {
    json!({
        "type": "photo",
        "url": format!("https://pbs.twimg.com/media/{name}.jpg?name=orig"),
        "width": 1600,
        "height": 900
    })
}

fn large(name: &str) -> String {
    format!("https://pbs.twimg.com/media/{name}.jpg?name=large")
}

fn post(text: &str, media: &[Value]) -> Answer {
    let post = json!({"code": 200, "tweet": {
        "text": text,
        "created_timestamp": 1_798_727_440,
        "views": 59450,
        "author": {
            "name": "Somebody",
            "screen_name": "somebody",
            "avatar_url": AVATAR,
            "verification": {"verified": true}
        },
        "media": {"all": media}
    }});
    Answer::File(post.to_string().into_bytes())
}

impl Client<'_> {
    fn turn_posts_on(&mut self) {
        self.set_pictures(ON);
        self.settle();
    }

    fn rows_of_the_card(&mut self) -> usize {
        self.row_of("line 6").expect("line 6 is in sight") - PICTURE_ROW
    }
}

#[gpui::test]
fn a_post_opens_by_default(cx: &mut TestAppContext) {
    let host = Host::serving(&[(ASKED_FOR, post("hello", &[]))], cx);
    let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
    let mut client = site.reader(cx);
    client.settle();
    assert!(host.asked().iter().any(|address| address == ASKED_FOR));
    assert!(client.shows(POST));
}

#[gpui::test]
fn nobody_is_asked_about_a_post_when_it_is_turned_off(cx: &mut TestAppContext) {
    let host = Host::serving(&[(ASKED_FOR, post("hello", &[]))], cx);
    let site = article(&[(150, WRITTEN)], 200);
    let mut client = site.reader(cx);
    client.set_pictures(OFF);
    client.press_until("space", WRITTEN);
    client.settle();
    assert_eq!(host.asked(), [] as [&str; 0]);
    assert_eq!(client.marks(), [LinkMark::Plain]);
}

#[gpui::test]
fn a_post_opens_under_its_address_and_a_click_leads_to_it(cx: &mut TestAppContext) {
    let host = Host::serving(
        &[(ASKED_FOR, post("hello", &[])), (AVATAR, png(200, 200))],
        cx,
    );
    let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
    let mut client = site.reader(cx);
    client.turn_posts_on();
    assert_eq!(host.asked(), [ASKED_FOR, AVATAR]);
    assert_eq!(*host.headers.lock().unwrap(), ["user-agent"]);
    assert_eq!(client.marks(), [LinkMark::Shown]);
    assert!(client.shows(POST_AVATAR) && !client.shows(POST_PICTURE));
    let card = client.cx.debug_bounds(POST).unwrap();
    let above = client.middle_of(Position {
        row: PICTURE_ROW - 1,
        column: 0,
    });
    let rows = client.rows_of_the_card();
    let below = client.middle_of(Position {
        row: PICTURE_ROW + rows,
        column: 0,
    });
    let half = px(client.line_height() / 2.0);
    assert!(above.y + half <= card.top() && card.bottom() <= below.y - half);
    client.click(POST);
    assert_eq!(client.cx.opened_url().as_deref(), Some(WRITTEN));
    assert_eq!(site.server.upstream(), b"");
}

#[gpui::test]
fn a_click_on_a_photo_of_a_post_zooms_it(cx: &mut TestAppContext) {
    for photos in [&["A"][..], &["A", "B", "C", "D"]] {
        let answers: Vec<_> = photos.iter().map(|name| large(name)).collect();
        let media: Vec<_> = photos.iter().map(|name| photo(name)).collect();
        let mut serving: Vec<_> = answers
            .iter()
            .map(|address| (address.as_str(), png(1600, 900)))
            .collect();
        serving.push((ASKED_FOR, post("photos", &media)));
        let host = Host::serving(&serving, cx);
        let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
        let mut client = site.reader(cx);
        client.turn_posts_on();
        let asked = host.asked();
        assert!(answers.iter().all(|address| asked.contains(address)));
        let card = client.cx.debug_bounds(POST).unwrap();
        assert!(card.size.height < px(client.line_height() * 22.0));
        client.click(POST_PICTURE);
        client.settle();
        assert!(client.shows(ZOOMED_PICTURE));
        assert!(client.shows("1600 × 900"));
        assert_eq!(client.cx.opened_url(), None);
        assert_eq!(site.server.upstream(), b"");
    }
}

#[gpui::test]
fn a_card_says_where_it_leads_while_the_mouse_is_on_it(cx: &mut TestAppContext) {
    Host::serving(&[(ASKED_FOR, post("hello", &[]))], cx);
    let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
    let mut client = site.reader(cx);
    client.turn_posts_on();
    assert!(!client.shows(LEADS_TO_THE_POST));
    client.hover(POST);
    assert!(client.shows(LEADS_TO_THE_POST));
    client.click(LEADS_TO_THE_POST);
    assert_eq!(client.cx.opened_url().as_deref(), Some(WRITTEN));
    let away = client.middle_of(Position { row: 0, column: 0 });
    client.cx.simulate_mouse_move(away, None, Modifiers::none());
    assert!(!client.shows(LEADS_TO_THE_POST));
}

#[gpui::test]
fn a_photo_too_large_for_a_card_is_loaded_after_a_click_and_moves_nothing(cx: &mut TestAppContext) {
    let address = large("A");
    let host = Host::serving(
        &[
            (ASKED_FOR, post("one", &[photo("A")])),
            (
                &address,
                Answer::Announced(LARGEST_WITHOUT_ASKING.bytes + 1),
            ),
        ],
        cx,
    );
    let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
    let mut client = site.reader(cx);
    client.turn_posts_on();
    let rows = client.rows_of_the_card();
    let asked = host.asked().len();
    host.answer(&address, Answer::Announced(1024 * 1024 * 1024));
    client.click(LOAD_ANYWAY);
    client.settle();
    assert_eq!(host.asked().len(), asked + 1);
    client.click(FAR_TOO_LARGE);
    client.settle();
    assert!(client.shows(FAR_TOO_LARGE) && !client.shows(ZOOMED_PICTURE));
    assert_eq!(host.asked().len(), asked + 1);
    assert_eq!(client.cx.opened_url(), None);
    assert_eq!(client.rows_of_the_card(), rows);
}

#[gpui::test]
fn a_card_has_its_whole_height_before_its_pictures_arrive(cx: &mut TestAppContext) {
    let address = large("A");
    let host = Host::serving(
        &[
            (ASKED_FOR, post("one", &[photo("A")])),
            (&address, Answer::NeverEnds),
        ],
        cx,
    );
    let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
    let mut client = site.reader(cx);
    client.turn_posts_on();
    let waiting = client.rows_of_the_card();
    assert!(waiting > 10);
    host.answer(&address, Answer::Refused);
    client.set_pictures(OFF);
    client.turn_posts_on();
    assert!(client.shows(TRY_AGAIN));
    assert_eq!(client.rows_of_the_card(), waiting);
    host.answer(&address, png(1600, 900));
    client.click(TRY_AGAIN);
    client.settle();
    assert_eq!(client.rows_of_the_card(), waiting);
    client.click(POST_PICTURE);
    client.settle();
    assert!(client.shows(ZOOMED_PICTURE));
    assert_eq!(client.cx.opened_url(), None);
}

#[gpui::test]
fn the_cover_of_a_video_leads_to_the_post(cx: &mut TestAppContext) {
    let video = json!({
        "type": "video",
        "thumbnail_url": COVER,
        "duration": 41.04,
        "width": 1920,
        "height": 1080
    });
    Host::serving(
        &[
            (ASKED_FOR, post("a video", &[video])),
            (COVER, png(1200, 675)),
        ],
        cx,
    );
    let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
    let mut client = site.reader(cx);
    client.turn_posts_on();
    assert!(client.shows(LENGTH_OF_A_VIDEO));
    client.click(POST_PICTURE);
    assert_eq!(client.cx.opened_url().as_deref(), Some(WRITTEN));
}

#[gpui::test]
fn a_post_that_cannot_be_read_leaves_only_its_address(cx: &mut TestAppContext) {
    let too_large = Answer::File(vec![b' '; MOST_BYTES as usize + 1]);
    for answer in [
        Answer::Refused,
        Answer::Announced(MOST_BYTES + 1),
        too_large,
        Answer::File(b"<html>".to_vec()),
        Answer::Redirect("https://api.fxtwitter.com/elsewhere"),
    ] {
        let host = Host::serving(&[(ASKED_FOR, answer)], cx);
        let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
        let mut client = site.reader(cx);
        client.turn_posts_on();
        assert_eq!(host.asked(), [ASKED_FOR]);
        assert_eq!(client.marks(), [LinkMark::Plain]);
        assert_eq!(client.rows_of_the_card(), 0);
        assert!(!client.shows(POST) && !client.shows(TRY_AGAIN));
    }
}

#[gpui::test]
fn a_post_written_twice_is_asked_for_once(cx: &mut TestAppContext) {
    let host = Host::serving(&[(ASKED_FOR, post("hello", &[]))], cx);
    let again = "https://twitter.com/i/status/123";
    let site = article(&[(3, WRITTEN), (PICTURE_ROW, again)], 100);
    let mut client = site.reader(cx);
    client.turn_posts_on();
    let asked = host.asked();
    assert_eq!(
        asked.iter().filter(|address| *address == ASKED_FOR).count(),
        1
    );
    assert_eq!(client.marks(), [LinkMark::Shown; 2]);
}

#[gpui::test]
fn a_long_post_is_cut_and_a_small_card_is_shorter(cx: &mut TestAppContext) {
    let long = "很長的內文\n".repeat(40);
    Host::serving(&[(ASKED_FOR, post(&long, &[]))], cx);
    let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
    let mut client = site.reader(cx);
    client.turn_posts_on();
    let normal = client.rows_of_the_card();
    client.set_pictures(PictureSettings {
        body: PictureSize::Small,
        ..ON
    });
    client.settle();
    let small = client.rows_of_the_card();
    assert!((12..=14).contains(&normal), "{normal}");
    assert!((9..=10).contains(&small), "{small}");
    client.set_pictures(OFF);
    client.settle();
    assert_eq!(client.rows_of_the_card(), 0);
}

#[gpui::test]
fn turning_posts_off_stops_the_ones_still_waiting(cx: &mut TestAppContext) {
    let written: Vec<_> = (0..10)
        .map(|number| format!("https://x.com/i/status/{number}"))
        .collect();
    let asked_for: Vec<_> = (0..10)
        .map(|number| format!("https://api.fxtwitter.com/i/status/{number}/zh-tw"))
        .collect();
    let answers: Vec<_> = asked_for
        .iter()
        .map(|address| (address.as_str(), Answer::NeverEnds))
        .collect();
    let host = Host::serving(&answers, cx);
    let rows: Vec<_> = written
        .iter()
        .enumerate()
        .map(|(index, address)| (3 + index, address.as_str()))
        .collect();
    let site = article(&rows, 100);
    let mut client = site.reader(cx);
    client.turn_posts_on();
    assert_eq!(host.asked().len(), 4);
    assert!(matches!(client.marks()[0], LinkMark::Loading(_)));
    client.set_pictures(OFF);
    client.settle();
    assert_eq!(host.asked().len(), 4);
    assert_eq!(client.marks(), [LinkMark::Plain; 10]);
}

#[gpui::test]
fn the_line_being_read_stays_when_a_post_above_it_opens(cx: &mut TestAppContext) {
    Host::serving(&[(ASKED_FOR, post("hello", &[]))], cx);
    let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
    let mut client = site.reader(cx);
    client.set_pictures(OFF);
    client.settle();
    client.press_until("space", "line 30");
    client.settle();
    let before = client.text();
    assert_eq!(client.row_of("line 6"), None);
    client.turn_posts_on();
    assert_eq!(client.text(), before);
    client.press_until("up", WRITTEN);
    assert!(client.shows(POST));
}

#[gpui::test]
fn end_stays_at_the_end_while_a_post_opens(cx: &mut TestAppContext) {
    let host = Host::serving(&[(ASKED_FOR, post("hello", &[]))], cx);
    let site = article(&[(195, WRITTEN)], 200);
    let mut client = site.reader(cx);
    client.turn_posts_on();
    client.key("end");
    client.wait_for_page_with("line 200");
    client.settle();
    assert!(host.asked().iter().any(|address| address == ASKED_FOR));
    assert_eq!(client.text()[22], "line 200");
}

#[gpui::test]
fn copying_across_a_post_copies_only_the_article(cx: &mut TestAppContext) {
    Host::serving(&[(ASKED_FOR, post("hello", &[]))], cx);
    let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
    let mut client = site.reader(cx);
    client.turn_posts_on();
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
        Some(format!("line 4\n{WRITTEN}\nline 6").as_str())
    );
}

fn card(answer: Answer, size: PictureSize, cx: &mut TestAppContext) -> XPostCard {
    let Answer::File(answer) = answer else {
        panic!("there is no post in the answer");
    };
    let post = Arc::new(XPost::read(&answer).unwrap());
    let metrics = CellMetrics::with_font_size(24.0);
    cx.update(|cx| XPostCard::laid_out(&post, size, metrics, cx.text_system()).unwrap())
}

#[gpui::test]
fn only_a_post_with_too_many_lines_ends_with_an_ellipsis(cx: &mut TestAppContext) {
    for (size, most) in [(PictureSize::Normal, 10), (PictureSize::Small, 6)] {
        let fits = card(post(&"內文\n".repeat(most), &[]), size, cx);
        assert_eq!(fits.lines, vec!["內文"; most]);
        let too_long = card(post(&"內文\n".repeat(most + 1), &[]), size, cx);
        assert_eq!(too_long.lines.len(), most);
        assert_eq!(too_long.lines[most - 1], "內文…");
    }
}

#[gpui::test]
fn an_upright_video_fills_the_width_and_an_upright_photo_is_whole(cx: &mut TestAppContext) {
    let upright = |mut media: Value| {
        media["width"] = json!(1080);
        media["height"] = json!(1920);
        post("upright", &[media])
    };
    let video = json!({"type": "video", "thumbnail_url": COVER});
    let video = card(upright(video), PictureSize::Normal, cx);
    assert_eq!(video.tiles[0].place.width, video.first_line.width);
    let photo = card(upright(photo("A")), PictureSize::Normal, cx);
    let place = photo.tiles[0].place;
    assert_eq!(place.height, video.tiles[0].place.height);
    assert!((place.width * 16 - place.height * 9).abs() <= 16);
}

#[gpui::test]
fn a_cover_that_does_not_open_can_be_tried_again(cx: &mut TestAppContext) {
    let video = json!({"type": "video", "thumbnail_url": COVER, "duration": 41.0});
    let host = Host::serving(&[(ASKED_FOR, post("a video", &[video]))], cx);
    let site = article(&[(PICTURE_ROW, WRITTEN)], 100);
    let mut client = site.reader(cx);
    client.turn_posts_on();
    assert!(client.shows(TRY_AGAIN) && !client.shows(LENGTH_OF_A_VIDEO));
    host.answer(COVER, png(1200, 675));
    client.click(TRY_AGAIN);
    client.settle();
    assert!(client.shows(LENGTH_OF_A_VIDEO) && !client.shows(TRY_AGAIN));
    assert_eq!(client.cx.opened_url(), None);
}
