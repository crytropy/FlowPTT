use bbs_app::article_page::text_of;
use bbs_codec::Decoder;
use bbs_screen::ScreenModel;

use crate::big5::big5;

pub(crate) const OWN_ID: &str = "somebody";
pub(crate) const COLUMNS_OF_THE_FIELD: usize = 53;

#[derive(Clone, Copy)]
pub(crate) enum Offers {
    EveryKind,
    NoBoo,
    OnlyTheArrow,
}

enum Asks {
    ForTheKind,
    ForTheContent,
    ToConfirm,
}

pub(crate) enum Reply {
    Asks(Vec<u8>),
    Returns(Option<String>),
}

pub(crate) struct CommentPrompts {
    pub(crate) offers: Offers,
    asks: Asks,
    kind: char,
    typed: Vec<u8>,
    answer: Vec<u8>,
}

impl CommentPrompts {
    pub(crate) fn offering(offers: Offers) -> Self {
        Self {
            offers,
            asks: Asks::ForTheKind,
            kind: '推',
            typed: Vec::new(),
            answer: Vec::new(),
        }
    }

    pub(crate) fn open(&mut self) -> Vec<u8> {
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
        let field = " ".repeat(COLUMNS_OF_THE_FIELD);
        let kind = self.kind;
        big5(&format!(
            "\x1b[24;1H\x1b[1;33m{kind}\x1b[m {OWN_ID}: \x1b[30;47m{field}\x1b[m\x1b[K\x1b[24;14H"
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
                    prompt.extend(self.ask_for_the_content());
                }
                Asks::ForTheContent if *key == b'\r' => {
                    if self.typed.is_empty() {
                        return Reply::Returns(None);
                    }
                    self.asks = Asks::ToConfirm;
                    prompt.extend(big5("\x1b[24;68H確定[y/N]:\x1b[30;47m  \x1b[m\x08\x08"));
                }
                Asks::ForTheContent => {
                    if self.typed.len() < COLUMNS_OF_THE_FIELD {
                        self.typed.push(*key);
                        prompt.extend([b"\x1b[30;47m", &[*key][..], b"\x1b[m"].concat());
                    }
                }
                Asks::ToConfirm if *key == b'\r' => {
                    let is_sent = self.answer.first() == Some(&b'y');
                    return Reply::Returns(is_sent.then(|| self.posted()));
                }
                Asks::ToConfirm => {
                    self.answer.push(*key);
                    prompt.push(*key);
                }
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
            "\x1b[1;{color}m{} \x1b[33m{OWN_ID}\x1b[m\x1b[33m: {content}\x1b[m\x1b[68G12/30 16:36",
            self.kind
        )
    }
}
