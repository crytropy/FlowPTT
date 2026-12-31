use bbs_net::replay::replay_until;
use bbs_net::test_support::{RecordedPage, login_recording};
use bbs_screen::ScreenModel;
use flowptt::article_header::{ArticleHeader, ListedArticle};
use flowptt::article_page::{ArticlePage, PageRead, read_page, text_of};
use flowptt::article_reader::{ArticleReader, Pressed, ScrollKey};
use flowptt::long_page::{Expected, Joining, LongPage};
use std::time::Duration;

const BIRTHDAY_ARTICLE: [u64; 14] = [
    35901, 37305, 37767, 38671, 39128, 39551, 39941, 40365, 40662, 40946, 41345, 41600, 41855,
    42192,
];
const THREE_PAGE_ARTICLE: [u64; 3] = [28861, 29626, 30025];

fn model_at(millis: u64) -> ScreenModel {
    replay_until(&login_recording(), Duration::from_millis(millis)).model
}

fn page_at(millis: u64) -> ArticlePage {
    match read_page(&model_at(millis)) {
        PageRead::Article(page) => page,
        other => panic!("{millis}: {other:?}"),
    }
}

fn joined(millis: impl IntoIterator<Item = u64>) -> LongPage {
    let mut pages = millis.into_iter().map(page_at);
    let mut long = LongPage::starting_with(pages.next().unwrap());
    for page in pages {
        assert_eq!(long.join(&page, Expected::TheSameText), Joining::Joined);
    }
    long
}

fn text(long: &LongPage) -> Vec<String> {
    (long.highest_top()..=long.last_number())
        .map(|number| text_of(long.row(number).unwrap()))
        .collect()
}

#[test]
fn recorded_articles_are_joined_line_by_line_in_both_directions() {
    for (pages, lines) in [(&BIRTHDAY_ARTICLE[..], 305), (&THREE_PAGE_ARTICLE[..], 59)] {
        let down = joined(pages.iter().copied());
        assert_eq!(
            (down.first_place().line, down.last_place().line),
            (1, lines)
        );
        assert!(down.starts_at_the_top() && down.reaches_the_end());
        let rows_with_the_line_under_the_header = lines + 1;
        assert_eq!(text(&down).len(), rows_with_the_line_under_the_header);
        assert_eq!(text(&down), text(&joined(pages.iter().rev().copied())));
    }
}

#[test]
fn a_recorded_article_reads_as_it_was_written() {
    let expected = include_str!("expected/c-chat-article-long-page.txt");
    let long = joined(THREE_PAGE_ARTICLE);
    assert_eq!(text(&long), expected.lines().collect::<Vec<_>>());
}

#[test]
fn a_last_page_that_does_not_fill_the_grid_ends_at_its_last_line() {
    let last = page_at(22691);
    assert!(last.is_the_end);
    assert_eq!(last.rows.len(), 22);
    assert_eq!(last.rows[21].place.line, 26);
}

#[test]
fn pages_of_different_articles_are_not_joined() {
    let mut long = joined([THREE_PAGE_ARTICLE[0]]);
    for expected in [Expected::TheSameText, Expected::SomeChangedLines] {
        assert_eq!(
            long.join(&page_at(BIRTHDAY_ARTICLE[0]), expected),
            Joining::DifferentText
        );
    }
    assert_eq!(
        long.join(&page_at(BIRTHDAY_ARTICLE[4]), Expected::TheSameText),
        Joining::NothingInCommon
    );
}

#[test]
fn only_articles_are_read_as_articles() {
    for page in [
        RecordedPage::LOGIN,
        RecordedPage::MAIN_MENU,
        RecordedPage::BOARD_LIST,
        RecordedPage::GOSSIPING_ENTRY_ART,
        RecordedPage::GOSSIPING_ARTICLE_LIST,
        RecordedPage::C_CHAT_ENTRY_ART,
    ] {
        let model = model_at(page.at.as_millis() as u64);
        assert_eq!(read_page(&model), PageRead::SomethingElse, "{}", page.name);
        let mut reader = ArticleReader::default();
        assert_eq!(reader.follow(&model), None);
        assert!(reader.long_page().is_none());
        assert_eq!(
            reader.press(ScrollKey::PageDown, b" "),
            Pressed::BelongsToTheSite
        );
    }
}

#[test]
fn the_recorded_list_names_the_article_that_was_just_read() {
    let of_three_pages = ArticleHeader::on(&page_at(THREE_PAGE_ARTICLE[0])).unwrap();
    let of_birthdays = ArticleHeader::on(&page_at(BIRTHDAY_ARTICLE[0])).unwrap();
    let listed = ListedArticle::under_the_cursor(&model_at(31213)).unwrap();
    assert!(of_three_pages.is_listed_as(&listed));
    assert!(!of_birthdays.is_listed_as(&listed));
    let on_an_article = ListedArticle::under_the_cursor(&model_at(THREE_PAGE_ARTICLE[0]));
    assert_eq!(on_an_article, None);
    assert_eq!(ArticleHeader::on(&page_at(THREE_PAGE_ARTICLE[1])), None);
}
