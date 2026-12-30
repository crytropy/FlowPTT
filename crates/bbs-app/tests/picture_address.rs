use bbs_app::picture_address::addresses_in;

fn addresses(text: &str) -> Vec<String> {
    addresses_in(text, false)
        .iter()
        .map(|address| address.as_str().to_owned())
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
        "https://x.com/somebody/status/123",
        "https://pbs.twimg.com/profile_images/1/a.jpg",
        "https://video.twimg.com/media/a.mp4",
        "https://pbs.twimg.com/media/a.mp4",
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
    let opened: Vec<_> = addresses_in(first_row, true);
    assert_eq!(opened.len(), 1);
    assert_eq!(opened[0].as_str(), "https://i.imgur.com/aaaaaaa.jpg");
    assert_eq!(addresses_in("https://imgur.com/bbbbbbb", true), []);
}

#[test]
fn a_redirect_is_followed_only_to_a_listed_host() {
    let address = addresses_in("https://meee.com.tw/w69IWMT.jpg", false).remove(0);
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
