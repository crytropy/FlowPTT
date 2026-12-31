use bbs_codec::Decoder;
use bbs_screen::ScreenModel;
use flowptt::web_address::{RowOfALine, WebLink, addresses_in_text, links_in_a_line};

fn addresses(text: &str) -> Vec<&str> {
    addresses_in_text(text)
        .into_iter()
        .map(|address| &text[address])
        .collect()
}

#[test]
fn an_address_ends_before_the_text_around_it() {
    for (text, address) in [
        ("看https://a.example/b，很好", "https://a.example/b"),
        ("(https://a.example/b)", "https://a.example/b"),
        ("https://a.example/b.", "https://a.example/b"),
        (
            "https://a.example/b?c=1&d=2#e",
            "https://a.example/b?c=1&d=2#e",
        ),
        ("https://a.example/B_(c)", "https://a.example/B_(c)"),
        ("(https://a.example/B_(c)).", "https://a.example/B_(c)"),
        ("<http://a.example>", "http://a.example"),
        (
            "https://web.example/save/https://a.example/b",
            "https://web.example/save/https://a.example/b",
        ),
        (
            "https://a.example/?to=http://b.example/",
            "https://a.example/?to=http://b.example/",
        ),
    ] {
        assert_eq!(addresses(text), [address], "{text}");
    }
    assert_eq!(
        addresses("https://a.example/b.jpghttps://a.example/c.jpg"),
        ["https://a.example/b.jpg", "https://a.example/c.jpg"]
    );
    assert_eq!(addresses("http ftp://a.example www.a.example"), [""; 0]);
}

fn links(lines: &[&str], goes_on_after_the_last: bool) -> Vec<WebLink> {
    let mut page = ScreenModel::new();
    for (row, line) in lines.iter().enumerate() {
        let bytes = bbs_codec::encode(line).unwrap();
        let moved = format!("\x1b[{};1H", row + 1).into_bytes();
        for event in Decoder::new().decode(&[moved, bytes].concat()) {
            page.apply(event);
        }
        if row + 1 < lines.len() || goes_on_after_the_last {
            let mark = format!("\x1b[{};79H\x1b[1;37m\\", row + 1);
            for event in Decoder::new().decode(mark.as_bytes()) {
                page.apply(event);
            }
        }
    }
    let rows: Vec<_> = (0..lines.len())
        .map(|number| RowOfALine {
            number,
            cells: &page.rows()[number],
            goes_on_below: number + 1 < lines.len() || goes_on_after_the_last,
        })
        .collect();
    links_in_a_line(&rows)
}

#[test]
fn an_address_in_several_rows_is_one_link() {
    let first = format!("圖 https://a.example/{}", "b".repeat(57));
    let found = links(&[&first, "ccc 後面"], false);
    assert_eq!(found.len(), 1);
    assert_eq!(
        found[0].address,
        format!("https://a.example/{}ccc", "b".repeat(57))
    );
    assert_eq!(found[0].places, [(0, 3..78), (1, 0..3)]);
    assert!(found[0].covers(1, 2) && !found[0].covers(1, 3) && !found[0].covers(0, 2));
}

#[test]
fn an_address_whose_end_is_not_there_is_no_link() {
    let cut = format!("https://a.example/{}", "b".repeat(60));
    assert_eq!(links(&[&cut], true), []);
    assert_eq!(links(&["https://a.example/b c"], true).len(), 1);
}
