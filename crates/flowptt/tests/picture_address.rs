use flowptt::download::ListedAddress;
use flowptt::picture_address::{PictureAddress, PicturePreview, Preview, previews_in};

fn picture(preview: &Preview) -> &PicturePreview {
    let Preview::Picture(picture) = preview else {
        panic!("{preview:?} is not a picture");
    };
    picture
}

fn address_of_the_first(text: &str) -> PictureAddress {
    picture(&previews_in(text, false)[0]).address.clone()
}

fn addresses(text: &str) -> Vec<String> {
    previews_in(text, false)
        .iter()
        .map(|preview| picture(preview).address.as_str().to_owned())
        .collect()
}

#[test]
fn pictures_on_the_listed_hosts_are_opened_over_https() {
    for (written, asked_for) in [
        (
            "https://i.imgur.com/CzXTtJV.jpg",
            "https://i.imgur.com/CzXTtJV.jpg",
        ),
        (
            "http://i.imgur.com/CzXTtJV.PNG",
            "https://i.imgur.com/CzXTtJV.PNG",
        ),
        (
            "https://imgur.com/CzXTtJV",
            "https://i.imgur.com/CzXTtJV.jpg",
        ),
        (
            "https://i.imgur.com/CzXTtJV",
            "https://i.imgur.com/CzXTtJV.jpg",
        ),
        (
            "https://imgur.com/CzXTtJV.gif",
            "https://imgur.com/CzXTtJV.gif",
        ),
        (
            "https://i.meee.com.tw/w69IWMT.jpg",
            "https://i.meee.com.tw/w69IWMT.jpg",
        ),
        (
            "https://meee.com.tw/w69IWMT.jpg",
            "https://meee.com.tw/w69IWMT.jpg",
        ),
        (
            "https://l.urusai.cc/9X8Sq.jpg",
            "https://l.urusai.cc/9X8Sq.jpg",
        ),
        (
            "https://i.urusai.cc/0iPEr.jpeg",
            "https://i.urusai.cc/0iPEr.jpeg",
        ),
        (
            "https://imgpoi.com/i/7BTR09G.png",
            "https://imgpoi.com/i/7BTR09G.png",
        ),
        (
            "https://i.verb.tw/ud2u3BWX.jpg",
            "https://i.verb.tw/ud2u3BWX.jpg",
        ),
        (
            "https://i.mopix.cc/U1xCVC.jpg",
            "https://i.mopix.cc/U1xCVC.jpg",
        ),
        (
            "https://pbs.twimg.com/media/HZQKToGaUAAQHj_.jpg",
            "https://pbs.twimg.com/media/HZQKToGaUAAQHj_.jpg",
        ),
        (
            "https://pbs.twimg.com/media/HZQKToGaUAAQHj_?format=jpg&name=large",
            "https://pbs.twimg.com/media/HZQKToGaUAAQHj_?format=jpg&name=large",
        ),
    ] {
        assert_eq!(addresses(written), [asked_for], "{written}");
    }
}

#[test]
fn nothing_else_is_opened() {
    for written in [
        "https://imgur.com/a/CzXTtJV",
        "https://imgur.com/gallery/CzXTtJV",
        "https://i.imgur.com/CzXTtJV.mp4",
        "https://i.imgur.com/CzXTtJV.gifv",
        "https://meee.com.tw/w69IWMT",
        "https://i.meee.com.tw/w69IWMT",
        "https://urusai.cc/0iPEr.jpeg",
        "https://l.urusai.cc/9X8Sq",
        "https://pbs.twimg.com/profile_images/1/a.jpg",
        "https://video.twimg.com/media/a.mp4",
        "https://pbs.twimg.com/media/a.mp4",
        "https://imgpoi.com/7BTR09G.png",
        "https://imgpoi.com/i/a/7BTR09G.png",
        "https://imgpoi.com/i/7BTR09G",
        "https://verb.tw/ud2u3BWX.jpg",
        "https://i.imgur.com.example/CzXTtJV.jpg",
        "https://evil-i.imgur.com/CzXTtJV.jpg",
        "https://example.com/i.imgur.com/CzXTtJV.jpg",
        "https://i.imgur.com@example.com/CzXTtJV.jpg",
        "https://somebody:secret@i.imgur.com/CzXTtJV.jpg",
        "https://i.imgur.com:8443/CzXTtJV.jpg",
        "https://i.imgur.com/.jpg",
        "ftp://i.imgur.com/CzXTtJV.jpg",
        "file:///i.imgur.com/CzXTtJV.jpg",
        "i.imgur.com/CzXTtJV.jpg",
        "https://",
        "http",
        "",
    ] {
        assert_eq!(addresses(written), [""; 0], "{written}");
    }
}

#[test]
fn addresses_are_found_between_other_text_in_order() {
    assert_eq!(
        addresses(
            "推 a: 圖https://i.imgur.com/aaaaaaa.jpg，還有(http://i.imgur.com/bbbbbbb.png). 12/15"
        ),
        [
            "https://i.imgur.com/aaaaaaa.jpg",
            "https://i.imgur.com/bbbbbbb.png"
        ]
    );
    assert_eq!(
        addresses("https://i.imgur.com/aaaaaaa.jpghttps://i.imgur.com/bbbbbbb.jpg"),
        [
            "https://i.imgur.com/aaaaaaa.jpg",
            "https://i.imgur.com/bbbbbbb.jpg"
        ]
    );
}

#[test]
fn an_address_cut_in_two_rows_is_not_opened() {
    let first_row = "https://i.imgur.com/aaaaaaa.jpg https://imgur.com/bbbbbbb\\";
    let opened: Vec<_> = previews_in(first_row, true);
    assert_eq!(opened.len(), 1);
    assert_eq!(
        picture(&opened[0]).address.as_str(),
        "https://i.imgur.com/aaaaaaa.jpg"
    );
    assert_eq!(previews_in("https://imgur.com/bbbbbbb", true), []);
}

#[test]
fn a_redirect_is_followed_only_to_a_listed_host() {
    let address = address_of_the_first("https://meee.com.tw/w69IWMT.jpg");
    let goes_to = |location: &str| {
        address
            .redirected_to(location)
            .map(|address| address.as_str().to_owned())
    };
    assert_eq!(
        goes_to("https://i.meee.com.tw/w69IWMT.jpg").as_deref(),
        Some("https://i.meee.com.tw/w69IWMT.jpg")
    );
    assert_eq!(
        goes_to("http://i.meee.com.tw/w69IWMT.jpg").as_deref(),
        Some("https://i.meee.com.tw/w69IWMT.jpg")
    );
    assert_eq!(
        goes_to("/other.jpg").as_deref(),
        Some("https://meee.com.tw/other.jpg")
    );
    for refused in [
        "https://example.com/a.jpg",
        "//example.com/a.jpg",
        "http://example.com/a.jpg",
        "https://i.imgur.com/removed.png",
        "http://i.imgur.com/removed.png",
        "https://i.imgur.com.example/a.jpg",
        "https://127.0.0.1/a.jpg",
    ] {
        assert_eq!(goes_to(refused), None, "{refused}");
    }
}

#[test]
fn a_video_on_youtube_shows_its_thumbnail_and_leads_to_the_address_as_written() {
    const NAME: &str = "dQw4w9WgX-_";
    for written in [
        format!("https://www.youtube.com/watch?v={NAME}"),
        format!("https://youtube.com/watch?app=desktop&v={NAME}&t=42s"),
        format!("http://m.youtube.com/watch?v={NAME}"),
        format!("https://music.youtube.com/watch?v={NAME}"),
        format!("https://youtu.be/{NAME}?si=abc"),
        format!("https://www.youtube.com/shorts/{NAME}"),
        format!("https://www.youtube.com/live/{NAME}?feature=share"),
    ] {
        let preview = previews_in(&written, false).remove(0);
        let PicturePreview { address, video } = picture(&preview);
        let large = format!("https://i.ytimg.com/vi/{NAME}/hq720.jpg");
        assert_eq!(address.as_str(), large, "{written}");
        assert_eq!(video.as_deref(), Some(written.as_str()));
        let other = address.instead_of_a_missing_one().unwrap();
        let of_every_video = format!("https://i.ytimg.com/vi/{NAME}/mqdefault.jpg");
        assert_eq!(other.as_str(), of_every_video);
        assert_eq!(other.instead_of_a_missing_one(), None);
    }
    for written in [
        "https://www.youtube.com/channel/UC0Dq5uZeyjINiJ-BZQugr9g",
        "https://www.youtube.com/@somebody",
        "https://www.youtube.com/watch?list=abc",
        "https://www.youtube.com/watch?v=short",
        "https://youtu.be/../../../ab",
        "https://youtu.be/",
        "https://youtube.com.example/watch?v=dQw4w9WgXcQ",
    ] {
        assert_eq!(previews_in(written, false), [], "{written}");
    }
}
