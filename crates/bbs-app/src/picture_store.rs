use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

use gpui::{AppContext, Context, RenderImage, Task};
use image::ImageFormat;

use crate::{
    picture_address::PictureAddress,
    picture_download::{NotOpened, download},
    picture_file::{self, Animation},
    picture_size::Pixels,
};

pub const MOST_BYTES_KEPT: u64 = 64 * 1024 * 1024;
pub const LARGEST_WITHOUT_ASKING: Limits = Limits {
    bytes: 20 * 1024 * 1024,
    pixels: 50_000_000,
};
const LARGEST_WHEN_ASKED_FOR: Limits = Limits {
    bytes: 100 * 1024 * 1024,
    pixels: 100_000_000,
};
const MOST_AT_ONCE: usize = 4;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub bytes: u64,
    pub pixels: u64,
}

pub enum Seen<'a> {
    NotYet,
    WithoutItsPicture {
        original: Pixels,
    },
    Picture {
        original: Pixels,
        image: &'a Arc<RenderImage>,
    },
    TooLarge,
    Broken,
}

struct Kept {
    file: Arc<[u8]>,
    original: Pixels,
    image: Arc<RenderImage>,
    drawn_into: Pixels,
    drawn_as: Animation,
}

impl Kept {
    fn bytes(&self) -> u64 {
        self.file.len() as u64 + picture_file::bytes_in(&self.image)
    }
}

enum State {
    Waiting,
    Loading,
    Kept(Kept),
    TooLarge,
    Broken,
}

struct Entry {
    state: State,
    original: Option<Pixels>,
    room: Pixels,
    limits: Limits,
    last_in_sight: u64,
    task: Option<Task<()>>,
}

pub struct PictureStore {
    entries: HashMap<PictureAddress, Entry>,
    waiting: VecDeque<PictureAddress>,
    animates: bool,
    looks: u64,
    no_longer_drawn: Vec<Arc<RenderImage>>,
}

impl Default for PictureStore {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            waiting: VecDeque::new(),
            animates: true,
            looks: 0,
            no_longer_drawn: Vec::new(),
        }
    }
}

impl PictureStore {
    pub fn see(&self, address: &PictureAddress) -> Seen<'_> {
        let Some(entry) = self.entries.get(address) else {
            return Seen::NotYet;
        };
        match (&entry.state, entry.original) {
            (State::Kept(kept), _) => Seen::Picture {
                original: kept.original,
                image: &kept.image,
            },
            (State::TooLarge, _) => Seen::TooLarge,
            (State::Broken, _) => Seen::Broken,
            (State::Waiting | State::Loading, Some(original)) => {
                Seen::WithoutItsPicture { original }
            }
            (State::Waiting | State::Loading, None) => Seen::NotYet,
        }
    }

    pub fn file(&self, address: &PictureAddress) -> Option<(Arc<[u8]>, Pixels)> {
        match &self.entries.get(address)?.state {
            State::Kept(kept) => Some((kept.file.clone(), kept.original)),
            _ => None,
        }
    }

    pub fn bytes_kept(&self) -> u64 {
        self.entries
            .values()
            .filter_map(|entry| match &entry.state {
                State::Kept(kept) => Some(kept.bytes()),
                _ => None,
            })
            .sum()
    }

    pub fn want(&mut self, address: &PictureAddress, room: Pixels, cx: &mut Context<Self>) {
        match self.entries.get_mut(address) {
            None => {
                self.entries.insert(
                    address.clone(),
                    Entry {
                        state: State::Waiting,
                        original: None,
                        room,
                        limits: LARGEST_WITHOUT_ASKING,
                        last_in_sight: self.looks,
                        task: None,
                    },
                );
                self.load(address, cx);
            }
            Some(entry) => {
                let room = entry.room.covering(room);
                if entry.room != room {
                    entry.room = room;
                    self.draw_again(address, cx);
                }
            }
        }
    }

    pub fn set_animates(&mut self, animates: bool, cx: &mut Context<Self>) {
        if self.animates != animates {
            self.animates = animates;
            let addresses: Vec<_> = self.entries.keys().cloned().collect();
            for address in addresses {
                self.draw_again(&address, cx);
            }
        }
    }

    pub fn try_again(&mut self, address: &PictureAddress, cx: &mut Context<Self>) {
        self.load(address, cx);
    }

    pub fn load_however_large(&mut self, address: &PictureAddress, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.get_mut(address) {
            entry.limits = LARGEST_WHEN_ASKED_FOR;
        }
        self.load(address, cx);
    }

    pub fn are_in_sight(&mut self, addresses: &[PictureAddress], cx: &mut Context<Self>) {
        self.looks += 1;
        for address in addresses {
            let Some(entry) = self.entries.get_mut(address) else {
                continue;
            };
            entry.last_in_sight = self.looks;
            let was_let_go = matches!(entry.state, State::Waiting) && entry.original.is_some();
            if was_let_go && !self.waiting.contains(address) {
                self.load(address, cx);
            }
        }
    }

    pub fn forget_everything(&mut self) {
        self.waiting.clear();
        for (_, entry) in self.entries.drain() {
            if let State::Kept(kept) = entry.state {
                self.no_longer_drawn.push(kept.image);
            }
        }
    }

    pub fn take_what_is_no_longer_drawn(&mut self) -> Vec<Arc<RenderImage>> {
        std::mem::take(&mut self.no_longer_drawn)
    }

    fn load(&mut self, address: &PictureAddress, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.get_mut(address) {
            entry.state = State::Waiting;
            self.waiting.push_back(address.clone());
        }
        self.load_the_next(cx);
        cx.notify();
    }

    fn load_the_next(&mut self, cx: &mut Context<Self>) {
        let mut loading = self
            .entries
            .values()
            .filter(|entry| matches!(entry.state, State::Loading))
            .count();
        while loading < MOST_AT_ONCE
            && let Some(address) = self.waiting.pop_front()
        {
            let animation = self.animation();
            let Some(entry) = self.entries.get_mut(&address) else {
                continue;
            };
            if !matches!(entry.state, State::Waiting) {
                continue;
            }
            loading += 1;
            entry.state = State::Loading;
            let (client, room, limits) = (cx.http_client(), entry.room, entry.limits);
            entry.task = Some(cx.spawn(async move |this, cx| {
                let asked_for = address.clone();
                let opened = cx
                    .background_spawn(async move {
                        let file = download(client, asked_for, limits.bytes).await?;
                        open(file.into(), room, limits, animation)
                    })
                    .await;
                let _ = this.update(cx, |this, cx| this.take(&address, opened, cx));
            }));
        }
    }

    fn take(
        &mut self,
        address: &PictureAddress,
        opened: Result<Kept, NotOpened>,
        cx: &mut Context<Self>,
    ) {
        if let Some(entry) = self.entries.get_mut(address) {
            entry.state = match opened {
                Ok(kept) => {
                    entry.original = Some(kept.original);
                    State::Kept(kept)
                }
                Err(NotOpened::TooLarge) if entry.limits.bytes < LARGEST_WHEN_ASKED_FOR.bytes => {
                    State::TooLarge
                }
                Err(_) => State::Broken,
            };
            self.draw_again(address, cx);
        }
        self.let_the_oldest_go();
        self.load_the_next(cx);
        cx.notify();
    }

    fn animation(&self) -> Animation {
        if self.animates {
            Animation::Plays {
                most_bytes: MOST_BYTES_KEPT,
            }
        } else {
            Animation::StaysOnTheFirstFrame
        }
    }

    fn draw_again(&mut self, address: &PictureAddress, cx: &mut Context<Self>) {
        let animation = self.animation();
        let Some(entry) = self.entries.get_mut(address) else {
            return;
        };
        let State::Kept(kept) = &entry.state else {
            return;
        };
        let has_the_right_size =
            kept.original.shrunk_into(kept.drawn_into) == kept.original.shrunk_into(entry.room);
        let is_a_gif =
            image::guess_format(&kept.file).is_ok_and(|format| format == ImageFormat::Gif);
        if has_the_right_size && (!is_a_gif || kept.drawn_as == animation) {
            return;
        }
        let (file, room, limits) = (kept.file.clone(), entry.room, LARGEST_WHEN_ASKED_FOR);
        let address = address.clone();
        entry.task = Some(cx.spawn(async move |this, cx| {
            let opened = cx
                .background_spawn(async move { open(file, room, limits, animation) })
                .await;
            let _ = this.update(cx, |this, cx| this.replace(&address, opened, cx));
        }));
    }

    fn replace(
        &mut self,
        address: &PictureAddress,
        opened: Result<Kept, NotOpened>,
        cx: &mut Context<Self>,
    ) {
        if let (Some(entry), Ok(kept)) = (self.entries.get_mut(address), opened)
            && let State::Kept(before) = std::mem::replace(&mut entry.state, State::Kept(kept))
        {
            self.no_longer_drawn.push(before.image);
        }
        self.draw_again(address, cx);
        self.let_the_oldest_go();
        cx.notify();
    }

    fn let_the_oldest_go(&mut self) {
        let mut kept = self.bytes_kept();
        while kept > MOST_BYTES_KEPT {
            let oldest = self
                .entries
                .values_mut()
                .filter(|entry| {
                    matches!(entry.state, State::Kept(_)) && entry.last_in_sight < self.looks
                })
                .min_by_key(|entry| entry.last_in_sight);
            let Some(entry) = oldest else {
                return;
            };
            entry.task = None;
            if let State::Kept(gone) = std::mem::replace(&mut entry.state, State::Waiting) {
                kept -= gone.bytes();
                self.no_longer_drawn.push(gone.image);
            }
        }
    }
}

fn open(
    file: Arc<[u8]>,
    room: Pixels,
    limits: Limits,
    animation: Animation,
) -> Result<Kept, NotOpened> {
    let original = picture_file::size_of(&file, limits.pixels)?;
    let image = picture_file::draw(&file, original.shrunk_into(room), animation)?;
    Ok(Kept {
        file,
        original,
        image,
        drawn_into: room,
        drawn_as: animation,
    })
}
