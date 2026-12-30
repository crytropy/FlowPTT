use bbs_app::article_page::text_of;
use bbs_app::comment::{Comment, CommentKind, read_comment};
use bbs_codec::Decoder;
use bbs_screen::{Row, ScreenModel};

const PUSH: &str = "\x1b[1;37m推 ";
const BOO: &str = "\x1b[1;31m噓 ";
const ARROW: &str = "\x1b[1;31m→ ";

fn row(text: &str) -> Row {
    let mut page = ScreenModel::new();
    let bytes: Vec<Vec<u8>> = text
        .split('\x1b')
        .map(|part| bbs_codec::encode(part).unwrap())
        .collect();
    for event in Decoder::new().decode(&bytes.join(&0x1b)) {
        page.apply(event);
    }
    page.rows()[0]
}

fn sent(kind: &str, author: &str, content: &str, end: &str) -> Row {
    row(&format!(
        "{kind}\x1b[33m{author}\x1b[m\x1b[33m: {content}\x1b[m\x1b[1;79H\x1b[{}D{end}",
        end.len()
    ))
}

#[test]
fn a_comment_has_a_kind_an_author_a_text_and_a_time() {
    for (mark, kind) in [
        (PUSH, CommentKind::Push),
        (BOO, CommentKind::Boo),
        (ARROW, CommentKind::Arrow),
    ] {
        for (author, content) in [
            ("somebody", "石頭 總之先自拍"),
            ("ab", "score: 3 (x"),
            ("Abcdefghij12", "https://a.example/b"),
            ("somebody", ""),
            ("somebody", "明天 12/31 20:00"),
        ] {
            let row = sent(mark, author, content, "12/30 16:36");
            let Comment {
                kind: read,
                author: by,
                content: text,
                time,
                ..
            } = read_comment(&row).unwrap_or_else(|| panic!("{}", text_of(&row)));
            assert_eq!(
                (read, by.as_str(), text.as_str(), time.as_str()),
                (kind, author, content, "12/30 16:36")
            );
        }
    }
}

#[test]
fn a_board_can_line_the_names_up_and_show_where_a_comment_came_from() {
    let row = sent(
        PUSH,
        "somebody    ",
        "good 10.0.0.1",
        "  192.0.2.33 12/30 16:36",
    );
    let comment = read_comment(&row).unwrap();
    assert_eq!(comment.author, "somebody");
    assert_eq!(comment.content, "good 10.0.0.1");
    assert_eq!(comment.time, "12/30 16:36");
}

#[test]
fn an_address_somebody_wrote_at_the_end_stays_in_the_comment() {
    let row = sent(PUSH, "somebody", "ping 10.0.0.1", "12/30 16:36");
    assert_eq!(read_comment(&row).unwrap().content, "ping 10.0.0.1");
}

#[test]
fn what_the_author_wrote_and_what_ptt_added_is_no_comment() {
    for text in [
        "",
        "謝謝大家",
        "推 somebody: 引用別人的話                                          12/30 16:36",
        "\x1b[32m※ 編輯: somebody (192.0.2.33 臺灣), 12/30/2026 16:40:00\x1b[m",
        "\x1b[32m※ 轉錄至看板: Test   12/30 16:40\x1b[m",
        "\x1b[1;37m推 \x1b[33msomebody\x1b[m\x1b[33m: 沒有時間\x1b[m",
        "\x1b[1;37m推 \x1b[33m不是帳號\x1b[m\x1b[33m: 內容\x1b[m  12/30 16:36",
        "\x1b[1;37m推 \x1b[33msomebody\x1b[m\x1b[33m 沒有冒號\x1b[m  12/30 16:36",
    ] {
        assert!(read_comment(&row(text)).is_none(), "{text}");
    }
}
