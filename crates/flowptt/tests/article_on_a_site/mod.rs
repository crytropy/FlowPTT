use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use bbs_net::recording::{Chunk, Recording};
use bbs_net::test_support::FakeServer;

use crate::big5::big5;

pub const LEFT: &[u8] = b"\x1b[D";
pub const RIGHT: &[u8] = b"\x1b[C";
const LIST: &str = "\x1b[H\x1b[2J【板主:somebody】 list of articles 看板《Test》\
    \x1b[5;1H●12345 + 112/15 somebody     □ a title\x1b[5;2H";

pub fn site_showing(article: &str) -> FakeServer {
    let article = big5(article);
    let first_page = Recording {
        chunks: vec![Chunk {
            at: Duration::ZERO,
            bytes: article.clone(),
        }],
    };
    let is_on_the_list = AtomicBool::new(false);
    FakeServer::start_answering(first_page, move |key| {
        match (key, is_on_the_list.load(Ordering::SeqCst)) {
            (LEFT, false) => {
                is_on_the_list.store(true, Ordering::SeqCst);
                big5(LIST)
            }
            (RIGHT, true) => {
                is_on_the_list.store(false, Ordering::SeqCst);
                article.clone()
            }
            _ => Vec::new(),
        }
    })
}
