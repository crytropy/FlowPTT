use bbs_codec::Decoder;
use bbs_screen::ScreenModel;
use flowptt::article_page::text_of;

use crate::big5::big5;

pub(crate) const OWN_ID: &str = "somebody";
pub(crate) const COLUMNS_OF_THE_FIELD: usize = 53;
pub(crate) const MOST_COLUMNS: usize = 52;

#[derive(Clone, Copy)]
pub(crate) enum Offers {
    EveryKind,
    NoBoo,
    OnlyTheArrow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Refuses {
    AtOnce,
    AfterTheKind,
    AfterTheAnswer,
}

enum Asks {
    ForTheKind,
    ForTheContent,
    ToConfirm,
    ForAnyKey,
}

pub(crate) enum Reply {
    Asks(Vec<u8>),
    Returns(Option<String>),
}

pub(crate) struct CommentPrompts {
    pub(crate) offers: Offers,
    pub(crate) refusal: Option<(Refuses, &'static str)>,
    pub(crate) name: &'static str,
    pub(crate) columns_of_the_field: usize,
    pub(crate) most_columns: usize,
    asks: Asks,
    kind: char,
    typed: Vec<u8>,
    answer: Vec<u8>,
}

impl CommentPrompts {
    pub(crate) fn offering(offers: Offers) -> Self {
        Self {
            offers,
            refusal: None,
            name: OWN_ID,
            columns_of_the_field: COLUMNS_OF_THE_FIELD,
            most_columns: MOST_COLUMNS,
            asks: Asks::ForTheKind,
            kind: '推',
            typed: Vec::new(),
            answer: Vec::new(),
        }
    }

    fn refuse(&mut self, now: Refuses) -> Option<Vec<u8>> {
        let (_, why) = self.refusal.filter(|(when, _)| *when == now)?;
        self.asks = Asks::ForAnyKey;
        Some(big5(&format!(
            "\x1b[24;1H\x1b[K\x1b[1;36;44m ◆ {why:<30}\x1b[1;33;46m [按任意鍵繼續]\x1b[m \x1b[m"
        )))
    }

    pub(crate) fn open(&mut self) -> Vec<u8> {
        if let Some(refusal) = self.refuse(Refuses::AtOnce) {
            return refusal;
        }
        let boo = match self.offers {
            Offers::EveryKind => "\x1b[31m2.給它噓聲 ",
            Offers::NoBoo => "",
            Offers::OnlyTheArrow => {
                self.kind = '→';
                let why = big5("\x1b[23;1H時間太近, 使用 → 加註方式\x1b[K");
                return [why, self.ask_for_the_content()].concat();
            }
        };
        self.asks = Asks::ForTheKind;
        big5(&format!(
            "\x1b[24;1H\x1b[1;37m您覺得這篇文章 \x1b[33m1.值得推薦 {boo}\x1b[0;1;37m3.只加→註解\x1b[m [1]?\x1b[K"
        ))
    }

    fn ask_for_the_content(&mut self) -> Vec<u8> {
        self.asks = Asks::ForTheContent;
        self.typed.clear();
        self.answer.clear();
        let field = " ".repeat(self.columns_of_the_field);
        let (kind, name) = (self.kind, self.name);
        let start = name.len() + 6;
        big5(&format!(
            "\x1b[24;1H\x1b[1;33m{kind}\x1b[m {name}: \x1b[30;47m{field}\x1b[m\x1b[K\x1b[24;{start}H"
        ))
    }

    pub(crate) fn take(&mut self, keys: &[u8]) -> Reply {
        let mut prompt = Vec::new();
        for key in keys {
            match self.asks {
                Asks::ForTheKind => {
                    self.kind = match key {
                        b'2' if matches!(self.offers, Offers::EveryKind) => '噓',
                        b'3' => '→',
                        _ => '推',
                    };
                    let next = self.refuse(Refuses::AfterTheKind);
                    prompt.extend(next.unwrap_or_else(|| self.ask_for_the_content()));
                }
                Asks::ForTheContent if *key == b'\r' => {
                    if self.typed.is_empty() {
                        return Reply::Returns(None);
                    }
                    self.asks = Asks::ToConfirm;
                    prompt.extend(big5("\x1b[24;68H確定[y/N]:\x1b[30;47m  \x1b[m\x08\x08"));
                }
                Asks::ForTheContent => {
                    if self.typed.len() < self.most_columns {
                        self.typed.push(*key);
                        prompt.extend([b"\x1b[30;47m", &[*key][..], b"\x1b[m"].concat());
                    }
                }
                Asks::ToConfirm if *key == b'\r' => {
                    let is_sent = self.answer.first() == Some(&b'y');
                    if is_sent && let Some(refusal) = self.refuse(Refuses::AfterTheAnswer) {
                        return Reply::Asks(refusal);
                    }
                    return Reply::Returns(is_sent.then(|| self.posted()));
                }
                Asks::ToConfirm => {
                    self.answer.push(*key);
                    prompt.push(*key);
                }
                Asks::ForAnyKey => return Reply::Returns(None),
            }
        }
        Reply::Asks(prompt)
    }

    fn posted(&self) -> String {
        let mut page = ScreenModel::new();
        for event in Decoder::new().decode(&self.typed) {
            page.apply(event);
        }
        let content = text_of(&page.rows()[0]);
        let color = if self.kind == '推' { 37 } else { 31 };
        format!(
            "\x1b[1;{color}m{} \x1b[33m{}\x1b[m\x1b[33m: {content}\x1b[m\x1b[68G12/30 16:36",
            self.kind, self.name
        )
    }
}
