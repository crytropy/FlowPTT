mod big5;

use bbs_app::article_page::{PageRead, read_page, text_in};
use bbs_app::comment_list::CommentList;
use bbs_app::long_page::LongPage;
use bbs_codec::Decoder;
use bbs_net::replay::replay_until;
use bbs_net::test_support::login_recording;
use bbs_screen::{Color, ScreenModel};
use big5::big5;
use std::time::Duration;

const FOOTER: [&str; 3] = [
    "--",
    "\x1b[32m※ 發信站: 批踢踢實業坊(ptt.cc), 來自: 192.0.2.33 (臺灣)\x1b[m",
    "\x1b[32m※ 文章網址: https://www.ptt.cc/bbs/Test/M.1.A.html\x1b[m",
];
const WIDE_ENOUGH: usize = 100;

fn comment(content: &str) -> String {
    format!("\x1b[1;37m推 \x1b[33msomebody\x1b[m\x1b[33m: {content}\x1b[m\x1b[68G12/30 16:36")
}

fn last_page(first_line: usize, last_line: usize, rows: &[String]) -> LongPage {
    let mut page = ScreenModel::new();
    let mut text = String::new();
    for (index, row) in rows.iter().enumerate() {
        text += &format!("\x1b[{};1H{row}", index + 1);
    }
    text += &format!(
        "\x1b[24;1H  瀏覽 第 3/3 頁 (100%)  目前顯示: 第 {first_line:02}~{last_line:02} 行\x1b[24;80H"
    );
    for event in Decoder::new().decode(&big5(&text)) {
        page.apply(event);
    }
    match read_page(&page) {
        PageRead::Article(article) => LongPage::starting_with(article),
        other => panic!("{other:?}"),
    }
}

fn list_of(first_line: usize, rows: &[&str]) -> CommentList {
    let rows: Vec<String> = rows.iter().map(|row| (*row).to_owned()).collect();
    CommentList::on_the_last_page_of(&last_page(first_line, first_line + rows.len() - 1, &rows))
}

fn texts(list: &CommentList, columns: usize) -> Vec<String> {
    list.folded(columns)
        .iter()
        .map(|row| text_in(list.cells(row)))
        .collect()
}

#[test]
fn only_what_is_below_the_article_is_listed() {
    let [signature, sent_from, address] = FOOTER;
    let first = comment("第一則");
    let list = list_of(
        30,
        &[
            "the text",
            signature,
            "a signature",
            sent_from,
            address,
            &first,
            "作者的回覆",
        ],
    );
    assert_eq!(
        texts(&list, WIDE_ENOUGH),
        ["推 somebody: 第一則", "作者的回覆"]
    );
}

#[test]
fn an_article_sent_on_from_another_board_ends_at_its_own_last_footer() {
    let [_, sent_from, address] = FOOTER;
    let (old, new) = (comment("原本的"), comment("新的"));
    let list = list_of(30, &[sent_from, &old, "--", sent_from, address, &new]);
    assert_eq!(texts(&list, WIDE_ENOUGH), ["推 somebody: 新的"]);
}

#[test]
fn a_page_that_starts_below_the_footer_is_all_listed() {
    let (one, other) = (comment("一"), comment("二"));
    let list = list_of(30, &[&one, "", "作者的回覆", &other]);
    assert_eq!(
        texts(&list, WIDE_ENOUGH),
        ["推 somebody: 一", "", "作者的回覆", "推 somebody: 二"]
    );
}

#[test]
fn a_page_that_starts_with_the_second_row_of_the_footer_does_not_list_it() {
    let only = comment("一");
    assert_eq!(
        texts(&list_of(30, &[FOOTER[2], &only]), WIDE_ENOUGH),
        ["推 somebody: 一"]
    );
}

#[test]
fn a_whole_article_without_a_footer_is_listed_from_its_first_comment() {
    let only = comment("一");
    assert_eq!(
        texts(&list_of(1, &["the text", &only]), WIDE_ENOUGH),
        ["推 somebody: 一"]
    );
    assert_eq!(texts(&list_of(1, &["the text"]), WIDE_ENOUGH), [""; 0]);
}

#[test]
fn a_recorded_last_page_lists_its_comment() {
    let page = replay_until(&login_recording(), Duration::from_millis(30025)).model;
    let PageRead::Article(article) = read_page(&page) else {
        panic!("the recording ends an article at this time");
    };
    let list = CommentList::on_the_last_page_of(&LongPage::starting_with(article));
    assert_eq!(texts(&list, WIDE_ENOUGH), ["推 Muilie: 反觀"]);
}

#[test]
fn comments_keep_their_colors_and_other_rows_are_dim() {
    let first = comment("一");
    let list = list_of(30, &[&first, "\x1b[1;32m※ 編輯: somebody\x1b[m"]);
    let colors: Vec<Vec<Color>> = list
        .folded(WIDE_ENOUGH)
        .iter()
        .map(|row| {
            let mut colors: Vec<Color> = list
                .cells(row)
                .iter()
                .map(|cell| cell.style.visible_foreground())
                .collect();
            colors.dedup();
            colors
        })
        .collect();
    assert_eq!(
        colors,
        [
            vec![Color::BrightWhite, Color::BrightYellow, Color::Yellow],
            vec![Color::BrightBlack],
        ]
    );
}

#[test]
fn a_long_comment_folds_without_cutting_a_wide_character_in_half() {
    let first = comment("一二三四★α");
    let list = list_of(30, &[&first]);
    for (columns, rows) in [
        (25, &["推 somebody: 一二三四★α"][..]),
        (24, &["推 somebody: 一二三四★", "α"][..]),
        (18, &["推 somebody: 一二", "三四★α"][..]),
        (17, &["推 somebody: 一二", "三四★α"][..]),
    ] {
        assert_eq!(texts(&list, columns), rows, "{columns} columns");
    }
    assert_eq!(texts(&list, 0).len(), 13);
}

#[test]
fn a_line_ptt_wrapped_is_put_together_before_it_folds() {
    let start = "a".repeat(78);
    let marked = format!("{start}\x1b[1;37m\\\x1b[m");
    let rows = [marked, "bbb".to_owned()];
    let list = CommentList::on_the_last_page_of(&last_page(30, 30, &rows));
    assert_eq!(texts(&list, WIDE_ENOUGH), [format!("{start}bbb")]);
}

#[test]
fn a_folded_address_is_one_link_and_ends_where_the_comment_says() {
    let first = comment("看 https://a.example/bcd 好");
    let list = list_of(30, &[&first]);
    let rows = list.folded(24);
    assert_eq!(
        texts(&list, 24),
        ["推 somebody: 看 https://", "a.example/bcd 好"]
    );
    let links = list.links_on(&rows);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].address, "https://a.example/bcd");
    assert_eq!(links[0].places, [(0, 16..24), (1, 0..13)]);
}
