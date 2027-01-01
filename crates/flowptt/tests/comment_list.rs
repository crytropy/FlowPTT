use crate::big5;

use bbs_codec::Decoder;
use bbs_net::replay::replay_until;
use bbs_net::test_support::login_recording;
use bbs_screen::{Color, ScreenModel};
use big5::big5;
use flowptt::article_page::{PageRead, read_page, text_in};
use flowptt::comment_list::{CommentList, Gap};
use flowptt::long_page::LongPage;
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

fn thread(first_line: usize, contents: &[&str]) -> LongPage {
    let rows: Vec<String> = contents.iter().map(|content| comment(content)).collect();
    last_page(first_line, first_line + rows.len() - 1, &rows)
}

fn contents(list: &CommentList) -> Vec<String> {
    texts(list, WIDE_ENOUGH)
        .iter()
        .map(|text| text.replace("推 somebody: ", ""))
        .collect()
}

#[test]
fn a_page_read_again_adds_only_what_is_new() {
    let before = ["a", "b", "c", "d", "e"];
    let cases: [(&str, usize, &[&str], &[&str]); 11] = [
        ("nothing new", 30, &before, &[]),
        ("the page moved on", 32, &["c", "d", "e", "f"], &["f"]),
        ("right below the last one", 35, &["f", "g"], &["f", "g"]),
        ("the last one is gone", 30, &["a", "b", "c", "d"], &[]),
        (
            "lines were added above",
            33,
            &["a", "b", "c", "d", "e", "f"],
            &["f"],
        ),
        (
            "lines were added above and the page moved on",
            35,
            &["c", "d", "e", "f"],
            &["f"],
        ),
        (
            "lines were taken out above",
            27,
            &["a", "b", "c", "d", "e", "f"],
            &["f"],
        ),
        (
            "the last one gave way to another",
            30,
            &["a", "b", "c", "d", "f"],
            &["f"],
        ),
        (
            "one in the middle is gone",
            30,
            &["a", "c", "d", "e", "f"],
            &["f"],
        ),
        (
            "the same words again",
            30,
            &["a", "b", "c", "d", "e", "e", "e"],
            &["e", "e"],
        ),
        (
            "the same words again below lines added above",
            31,
            &["a", "b", "c", "d", "e", "e"],
            &["e"],
        ),
    ];
    for (what, first_line, read, added) in cases {
        let mut list = CommentList::on_the_last_page_of(&thread(30, &before));
        let article = thread(first_line, read);
        assert_eq!(list.gap_before(&article), None, "{what}");
        list.go_on_with(&article, None);
        assert_eq!(contents(&list), [&before, added].concat(), "{what}");
    }
}

#[test]
fn a_gap_is_told_from_lines_that_moved() {
    let before = ["a", "b", "c", "d", "e"];
    let list = CommentList::on_the_last_page_of(&thread(30, &before));
    for (what, first_line, read, gap) in [
        (
            "three lines are missing",
            38,
            &["i", "j"][..],
            Gap::Lines(3),
        ),
        ("too little to be sure", 37, &["e", "f"][..], Gap::Lines(2)),
        (
            "nothing fits",
            30,
            &["v", "w", "x"][..],
            Gap::ArticleChanged,
        ),
    ] {
        assert_eq!(
            list.gap_before(&thread(first_line, read)),
            Some(gap),
            "{what}"
        );
    }
}

#[test]
fn a_gap_is_marked_and_the_page_after_it_follows() {
    for (gap, mark) in [
        (Gap::Lines(3), "略過 3 列"),
        (Gap::ArticleChanged, "文章有變動"),
    ] {
        let mut list = CommentList::on_the_last_page_of(&thread(30, &["a", "b"]));
        list.go_on_with(&thread(35, &["f", "g"]), Some(gap));
        list.go_on_with(&thread(35, &["f", "g", "h"]), None);
        assert_eq!(contents(&list), ["a", "b", mark, "f", "g", "h"]);
        let row = &list.folded(WIDE_ENOUGH)[2];
        assert!(
            list.cells(row)
                .iter()
                .all(|cell| cell.style.foreground == Color::BrightBlack)
        );
    }
}

#[test]
fn the_first_comments_of_an_article_are_all_new() {
    let [_, sent_from, address] = FOOTER;
    let mut list = list_of(30, &[sent_from, address]);
    let rows = ["more text", sent_from, address, &comment("a")].map(str::to_owned);
    let article = last_page(29, 32, &rows);
    assert_eq!(list.gap_before(&article), None);
    list.go_on_with(&article, None);
    assert_eq!(contents(&list), ["a"]);
}

#[test]
fn times_are_shown_when_asked_for() {
    let first = comment("一");
    let mut list = list_of(30, &[&first, "作者的回覆"]);
    list.set_shows_times(true);
    assert_eq!(
        texts(&list, WIDE_ENOUGH),
        ["推 somebody: 一 12/30 16:36", "作者的回覆"]
    );
    let row = &list.folded(WIDE_ENOUGH)[0];
    let time = list.cells(row).last().unwrap();
    assert_eq!(time.style.visible_foreground(), Color::White);
    list.set_shows_times(false);
    assert_eq!(texts(&list, WIDE_ENOUGH)[0], "推 somebody: 一");
}

#[test]
fn older_comments_go_above_and_complete_a_line_cut_at_the_top() {
    let (start, end) = (format!("{:-<77}\x1b[0;1;37m\\\x1b[m", "作者"), "的回覆");
    let one = comment("一");
    let whole = last_page(30, 32, &[one.clone(), start, end.to_owned(), one.clone()]);
    let mut cut = whole.as_page();
    cut.rows.drain(..2);
    let mut list = CommentList::on_the_last_page_of(&LongPage::starting_with(cut));
    assert_eq!(texts(&list, WIDE_ENOUGH), ["的回覆", "推 somebody: 一"]);
    assert_eq!(list.add_older(&whole), 1);
    let joined = format!("{:-<77}的回覆", "作者");
    assert_eq!(
        texts(&list, 200),
        ["推 somebody: 一", &joined, "推 somebody: 一"]
    );
    assert_eq!(list.add_older(&whole), 0);
    assert!(list.may_have_older());
}

#[test]
fn comments_that_all_say_the_same_are_placed_by_their_numbers() {
    let mut list = CommentList::on_the_last_page_of(&thread(50, &["一", "一"]));
    assert_eq!(list.add_older(&thread(47, &["一"; 5])), 3);
    assert_eq!(contents(&list).len(), 5);
    assert_eq!(list.add_older(&thread(20, &["二"; 5])), 0);
    assert_eq!(contents(&list).len(), 5);
}
