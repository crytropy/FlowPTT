use std::time::Duration;

use flowptt::download::ListedAddress;
use flowptt::picture_address::previews_in;
use flowptt::x_post::{MediaKind, XPost, posted_at_as_told, views_as_told};
use jiff::tz::{TimeZone, offset};
use serde_json::{Value, json};

fn asked_for(written: &str) -> Option<String> {
    let previews = previews_in(written, false);
    Some(previews.first()?.post()?.id.address())
}

fn answer(post: Value) -> Vec<u8> {
    json!({"code": 200, "message": "OK", "tweet": post})
        .to_string()
        .into_bytes()
}

fn made_up_post() -> Value {
    json!({
        "text": "年末のご挨拶",
        "created_timestamp": 1_798_727_440,
        "views": 59450,
        "author": {
            "name": "Somebody",
            "screen_name": "somebody",
            "avatar_url": "https://pbs.twimg.com/profile_images/1/a_200x200.jpg",
            "verification": {"verified": true}
        },
        "translation": null
    })
}

fn with(changes: Value) -> Vec<u8> {
    let mut post = made_up_post();
    for (name, value) in changes.as_object().unwrap() {
        post[name] = value.clone();
    }
    answer(post)
}

#[test]
fn only_the_number_of_a_post_is_asked_for() {
    for written in [
        "https://x.com/somebody/status/2138644009598026149?s=46",
        "https://x.com/somebody/status/2138644009598026149",
        "http://twitter.com/some_body1/status/2138644009598026149/photo/1",
        "https://www.x.com/i/status/2138644009598026149",
        "https://www.twitter.com/i/web/status/2138644009598026149#top",
        "https://mobile.twitter.com/somebody/status/2138644009598026149/",
        "https://mobile.x.com/somebody/status/2138644009598026149/video/1",
    ] {
        assert_eq!(
            asked_for(written).as_deref(),
            Some("https://api.fxtwitter.com/i/status/2138644009598026149/zh-tw"),
            "{written}"
        );
        let preview = previews_in(written, false).remove(0);
        assert_eq!(preview.post().unwrap().address, written);
    }
}

#[test]
fn other_pages_on_x_have_no_preview() {
    for written in [
        "https://x.com/somebody",
        "https://x.com/somebody/status/",
        "https://x.com/somebody/status/12a",
        "https://x.com/somebody/status/123456789012345678901",
        "https://x.com/somebody/likes/123",
        "https://x.com/search?q=/status/123",
        "https://x.com/i/spaces/123",
        "https://t.co/abc",
        "https://x.com.example/somebody/status/123",
        "https://fakex.com/somebody/status/123",
        "https://fxtwitter.com/somebody/status/123",
        "https://x.com:8443/somebody/status/123",
        "https://me@x.com/somebody/status/123",
    ] {
        assert_eq!(previews_in(written, false), [], "{written}");
    }
    let cut_in_two_rows = "https://x.com/somebody/status/123\\";
    assert_eq!(previews_in(cut_in_two_rows, true), []);
}

#[test]
fn a_post_is_read_with_its_author_and_numbers() {
    let post = XPost::read(&answer(made_up_post())).unwrap();
    assert_eq!(post.author, "Somebody");
    assert_eq!(post.handle, "somebody");
    assert!(post.is_verified);
    assert_eq!(
        post.avatar.unwrap().as_str(),
        "https://pbs.twimg.com/profile_images/1/a_200x200.jpg"
    );
    assert_eq!(post.text, "年末のご挨拶");
    assert_eq!(post.views, Some(59450));
    assert_eq!(post.media, []);
}

#[test]
fn a_translation_is_shown_when_there_is_one() {
    let translated = with(json!({"translation": {"text": "年末問候", "target_lang": "zh-tw"}}));
    assert_eq!(XPost::read(&translated).unwrap().text, "年末問候");
    let empty = with(json!({"translation": {"text": ""}}));
    assert_eq!(XPost::read(&empty).unwrap().text, "年末のご挨拶");
}

#[test]
fn photos_and_covers_of_videos_are_read_and_the_rest_is_skipped() {
    let media = json!({"media": {"all": [
        {"type": "photo", "url": "https://pbs.twimg.com/media/A.jpg?name=orig", "width": 1920, "height": 1080},
        {"type": "video", "url": "https://video.twimg.com/a.mp4", "duration": 41.041,
         "thumbnail_url": "https://pbs.twimg.com/amplify_video_thumb/1/img/B.jpg", "width": 1080, "height": 1920},
        {"type": "video", "thumbnail_url": "https://pbs.twimg.com/ext_tw_video_thumb/2/pu/img/C.jpg"},
        {"type": "hologram", "url": "https://pbs.twimg.com/media/D.jpg",
         "thumbnail_url": "https://pbs.twimg.com/media/D.jpg"},
        {"type": "photo", "url": "https://example.com/media/E.jpg", "width": 1, "height": 1},
        {"type": "photo", "url": "https://pbs.twimg.com.example/media/E.jpg"},
        {"type": "photo", "url": "https://pbs.twimg.com/other/E.jpg"},
        "nonsense"
    ]}});
    let post = XPost::read(&with(media)).unwrap();
    let read: Vec<_> = post
        .media
        .iter()
        .map(|media| (media.picture.as_str(), media.size.width, media.size.height))
        .collect();
    assert_eq!(
        read,
        [
            ("https://pbs.twimg.com/media/A.jpg?name=large", 1920, 1080),
            (
                "https://pbs.twimg.com/amplify_video_thumb/1/img/B.jpg",
                1080,
                1920
            ),
            (
                "https://pbs.twimg.com/ext_tw_video_thumb/2/pu/img/C.jpg",
                16,
                9
            ),
        ]
    );
    let kinds: Vec<_> = post.media.iter().map(|media| media.kind).collect();
    let length = Duration::from_secs(41);
    assert_eq!(
        kinds,
        [
            MediaKind::Photo,
            MediaKind::Video {
                length: Some(length)
            },
            MediaKind::Video { length: None }
        ]
    );
}

#[test]
fn at_most_four_pictures_are_shown() {
    let photo = json!({"type": "photo", "url": "https://pbs.twimg.com/media/A.jpg"});
    let media = json!({"media": {"all": vec![photo; 9]}});
    assert_eq!(XPost::read(&with(media)).unwrap().media.len(), 4);
}

#[test]
fn an_answer_without_a_post_is_nothing() {
    for answer in [
        &b"<html>"[..],
        b"",
        b"{}",
        br#"{"code":404,"message":"NOT_FOUND","tweet":{"type":"tombstone","id":"1"}}"#,
        br#"{"code":200,"tweet":null}"#,
        br#"{"code":200,"tweet":{"text":"no author"}}"#,
    ] {
        assert_eq!(XPost::read(answer), None);
    }
}

#[test]
fn missing_numbers_do_not_lose_the_post() {
    let post = XPost::read(&with(json!({
        "views": null,
        "created_timestamp": "soon",
        "author": {"screen_name": "somebody"}
    })))
    .unwrap();
    assert_eq!((post.views, post.posted_at), (None, None));
    assert_eq!((post.author.as_str(), post.avatar), ("somebody", None));
}

#[test]
fn the_time_is_told_as_on_x() {
    let taipei = TimeZone::fixed(offset(8));
    let post = XPost::read(&answer(made_up_post())).unwrap();
    let told = |seconds: i64| {
        let at = jiff::Timestamp::from_second(seconds).unwrap();
        posted_at_as_told(at, taipei.clone())
    };
    assert_eq!(
        posted_at_as_told(post.posted_at.unwrap(), taipei.clone()),
        "下午10:30 · 2026年12月31日"
    );
    assert_eq!(told(1_798_732_800), "上午12:00 · 2027年1月1日");
    assert_eq!(
        told(1_798_732_800 + 12 * 3600 + 300),
        "下午12:05 · 2027年1月1日"
    );
}

#[test]
fn views_are_told_as_on_x() {
    for (views, told) in [
        (0, "0"),
        (999, "999"),
        (1234, "1,234"),
        (9999, "9,999"),
        (10_000, "1萬"),
        (59_450, "5.9萬"),
        (1_234_567, "123.4萬"),
        (99_999_999, "9,999.9萬"),
        (123_456_789, "1.2億"),
    ] {
        assert_eq!(views_as_told(views), told);
    }
}
