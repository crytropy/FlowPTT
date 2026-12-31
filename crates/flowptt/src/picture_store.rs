use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
    time::Duration,
};

use async_channel::Receiver;
use gpui::{AppContext, Context, RenderImage, Task};

use crate::{
    link_mark::LinkMark,
    picture_address::PictureAddress,
    picture_download::{NotOpened, Progress, download},
    picture_file,
    picture_player::{PlayedFrame, play},
    picture_size::PixelSize,
};

pub const MOST_BYTES_KEPT: u64 = 64 * 1024 * 1024;
pub const LARGEST_WITHOUT_ASKING: Limits = Limits {
    bytes: 20 * 1024 * 1024,
    pixels: 50_000_000,
    time: Duration::from_secs(60),
};
const LARGEST_WHEN_ASKED_FOR: Limits = Limits {
    bytes: 100 * 1024 * 1024,
    pixels: 100_000_000,
    time: Duration::from_secs(600),
};
const TIME_BETWEEN_PROGRESS: Duration = Duration::from_millis(50);
const MOST_AT_ONCE: usize = 4;
const MOST_PLAYING: usize = 4;
const MOST_FRAMES_NOBODY_DREW: usize = 3;

#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub bytes: u64,
    pub pixels: u64,
    pub time: Duration,
}

pub enum Seen<'a> {
    NotYet,
    WithoutItsPicture {
        original: PixelSize,
    },
    Picture {
        original: PixelSize,
        image: &'a Arc<RenderImage>,
    },
    TooLarge,
    FarTooLarge,
    Broken,
}

struct Kept {
    file: Arc<[u8]>,
    original: PixelSize,
    image: Arc<RenderImage>,
    drawn_into: PixelSize,
    has_moved: bool,
    is_a_still: bool,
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
    FarTooLarge,
    Broken,
}

struct Entry {
    state: State,
    original: Option<PixelSize>,
    room: PixelSize,
    limits: Limits,
    last_in_sight: u64,
    is_drawn_again: bool,
    progress: Progress,
    following_progress: Option<Task<()>>,
    task: Option<Task<()>>,
    playing: Option<Playing>,
}

struct Playing {
    frames: Receiver<PlayedFrame>,
    showing: Option<Task<()>>,
    frames_nobody_drew: usize,
}

pub struct PictureStore {
    entries: HashMap<PictureAddress, Entry>,
    waiting: VecDeque<PictureAddress>,
    to_draw_again: VecDeque<PictureAddress>,
    animates: bool,
    looks: u64,
    no_longer_drawn: Vec<Arc<RenderImage>>,
}

impl Entry {
    fn start_playing(&self) -> Option<Playing> {
        let State::Kept(kept) = &self.state else {
            return None;
        };
        if kept.is_a_still {
            return None;
        }
        let size = kept.original.shrunk_into(kept.drawn_into);
        Some(Playing {
            frames: play(kept.file.clone(), kept.original, size)?,
            showing: None,
            frames_nobody_drew: 0,
        })
    }
}

fn follow_the_progress(
    address: PictureAddress,
    progress: Receiver<Progress>,
    cx: &mut Context<PictureStore>,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        while let Ok(progress) = progress.recv().await {
            let followed = this.update(cx, |this, cx| {
                if let Some(entry) = this.entries.get_mut(&address) {
                    entry.progress = progress;
                    cx.notify();
                }
            });
            if followed.is_err() {
                return;
            }
            cx.background_executor().timer(TIME_BETWEEN_PROGRESS).await;
        }
    })
}

fn show_each_frame(
    address: PictureAddress,
    frames: Receiver<PlayedFrame>,
    cx: &mut Context<PictureStore>,
) -> Task<()> {
    cx.spawn(async move |this, cx| {
        let mut next = cx.background_executor().now();
        while let Ok(PlayedFrame { image, delay }) = frames.recv().await {
            let shown = this.update(cx, |this, cx| this.show(&address, image, cx));
            if shown.is_err() {
                return;
            }
            let now = cx.background_executor().now();
            next = (next + delay).max(now);
            cx.background_executor().timer(next - now).await;
        }
        let _ = this.update(cx, |this, _| this.stand_still(&address));
    })
}

impl Default for PictureStore {
    fn default() -> Self {
        Self {
            entries: HashMap::new(),
            waiting: VecDeque::new(),
            to_draw_again: VecDeque::new(),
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
            (State::FarTooLarge, _) => Seen::FarTooLarge,
            (State::Broken, _) => Seen::Broken,
            (State::Waiting | State::Loading, Some(original)) => {
                Seen::WithoutItsPicture { original }
            }
            (State::Waiting | State::Loading, None) => Seen::NotYet,
        }
    }

    pub fn mark(&self, address: &PictureAddress) -> LinkMark {
        match self.entries.get(address) {
            Some(Entry {
                state: State::Kept(_),
                ..
            }) => LinkMark::Shown,
            Some(Entry {
                state: State::Waiting | State::Loading,
                progress,
                ..
            }) => LinkMark::Loading(*progress),
            _ => LinkMark::Plain,
        }
    }

    pub fn file(&self, address: &PictureAddress) -> Option<(Arc<[u8]>, PixelSize)> {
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

    pub fn want_only(&mut self, wanted: &[(PictureAddress, PixelSize)], cx: &mut Context<Self>) {
        let addresses: HashSet<_> = wanted.iter().map(|(address, _)| address).collect();
        let gone = self
            .entries
            .extract_if(|address, _| !addresses.contains(address));
        for (_, entry) in gone {
            if let State::Kept(kept) = entry.state {
                self.no_longer_drawn.push(kept.image);
            }
        }
        self.waiting.retain(|address| addresses.contains(address));
        self.to_draw_again
            .retain(|address| addresses.contains(address));
        for (address, room) in wanted {
            self.want(address, *room, cx);
        }
    }

    fn want(&mut self, address: &PictureAddress, room: PixelSize, cx: &mut Context<Self>) {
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
                        is_drawn_again: false,
                        progress: Progress::default(),
                        following_progress: None,
                        task: None,
                        playing: None,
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
        self.play_only(addresses, cx);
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

    fn play_only(&mut self, in_sight: &[PictureAddress], cx: &mut Context<Self>) {
        let animates = self.animates;
        for (address, entry) in &mut self.entries {
            if !animates || !in_sight.contains(address) {
                entry.playing = None;
            }
        }
        if !animates {
            return;
        }
        let mut playing = self
            .entries
            .values()
            .filter(|entry| entry.playing.is_some())
            .count();
        for address in in_sight {
            let Some(entry) = self.entries.get_mut(address) else {
                continue;
            };
            if entry.playing.is_none() && playing < MOST_PLAYING {
                entry.playing = entry.start_playing();
                playing += usize::from(entry.playing.is_some());
            }
            if let Some(player) = &mut entry.playing {
                player.frames_nobody_drew = 0;
                if player.showing.is_none() {
                    player.showing =
                        Some(show_each_frame(address.clone(), player.frames.clone(), cx));
                }
            }
        }
    }

    fn show(&mut self, address: &PictureAddress, image: Arc<RenderImage>, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.get_mut(address)
            && let State::Kept(kept) = &mut entry.state
        {
            kept.has_moved = true;
            let before = std::mem::replace(&mut kept.image, image);
            self.no_longer_drawn.push(before);
            if let Some(player) = &mut entry.playing {
                player.frames_nobody_drew += 1;
                if player.frames_nobody_drew > MOST_FRAMES_NOBODY_DREW {
                    player.showing = None;
                }
            }
            cx.notify();
        }
    }

    fn stand_still(&mut self, address: &PictureAddress) {
        if let Some(entry) = self.entries.get_mut(address)
            && let State::Kept(kept) = &mut entry.state
        {
            kept.is_a_still = true;
            entry.playing = None;
        }
    }

    pub fn take_what_is_no_longer_drawn(&mut self) -> Vec<Arc<RenderImage>> {
        std::mem::take(&mut self.no_longer_drawn)
    }

    fn load(&mut self, address: &PictureAddress, cx: &mut Context<Self>) {
        if let Some(entry) = self.entries.get_mut(address) {
            entry.state = State::Waiting;
            entry.progress = Progress::default();
            self.waiting.push_back(address.clone());
        }
        self.load_the_next(cx);
        cx.notify();
    }

    fn load_the_next(&mut self, cx: &mut Context<Self>) {
        let mut loading = self
            .entries
            .values()
            .filter(|entry| matches!(entry.state, State::Loading) || entry.is_drawn_again)
            .count();
        while loading < MOST_AT_ONCE
            && let Some(address) = self.to_draw_again.pop_front()
        {
            loading += usize::from(self.start_drawing_again(&address, cx));
        }
        while loading < MOST_AT_ONCE
            && let Some(address) = self.waiting.pop_front()
        {
            let Some(entry) = self.entries.get_mut(&address) else {
                continue;
            };
            if !matches!(entry.state, State::Waiting) {
                continue;
            }
            loading += 1;
            entry.state = State::Loading;
            let (client, room, limits) = (cx.http_client(), entry.room, entry.limits);
            let (tell, told) = async_channel::bounded(1);
            entry.following_progress = Some(follow_the_progress(address.clone(), told, cx));
            entry.task = Some(cx.spawn(async move |this, cx| {
                let asked_for = address.clone();
                let opened = cx
                    .background_spawn(async move {
                        let file =
                            download(client, asked_for, limits.bytes, limits.time, tell).await?;
                        open(file.into(), room, limits)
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
            entry.following_progress = None;
            entry.state = match opened {
                Ok(kept) => {
                    entry.original = Some(kept.original);
                    State::Kept(kept)
                }
                Err(NotOpened::TooLarge) if entry.limits.bytes < LARGEST_WHEN_ASKED_FOR.bytes => {
                    State::TooLarge
                }
                Err(NotOpened::TooLarge) => State::FarTooLarge,
                Err(NotOpened::Broken | NotOpened::TimedOut) => State::Broken,
            };
            self.draw_again(address, cx);
        }
        self.let_the_oldest_go();
        self.load_the_next(cx);
        cx.notify();
    }

    pub fn animates(&self) -> bool {
        self.animates
    }

    fn draw_again(&mut self, address: &PictureAddress, cx: &mut Context<Self>) {
        if self.has_to_be_drawn_again(address) && !self.to_draw_again.contains(address) {
            self.to_draw_again.push_back(address.clone());
            self.load_the_next(cx);
        }
    }

    fn has_to_be_drawn_again(&self, address: &PictureAddress) -> bool {
        let Some(entry) = self.entries.get(address) else {
            return false;
        };
        let State::Kept(kept) = &entry.state else {
            return false;
        };
        let has_the_right_size =
            kept.original.shrunk_into(kept.drawn_into) == kept.original.shrunk_into(entry.room);
        let has_to_go_back = kept.has_moved && !self.animates;
        !entry.is_drawn_again && (!has_the_right_size || has_to_go_back)
    }

    fn start_drawing_again(&mut self, address: &PictureAddress, cx: &mut Context<Self>) -> bool {
        if !self.has_to_be_drawn_again(address) {
            return false;
        }
        let Some(entry) = self.entries.get_mut(address) else {
            return false;
        };
        let State::Kept(kept) = &entry.state else {
            return false;
        };
        let (file, room, limits) = (kept.file.clone(), entry.room, LARGEST_WHEN_ASKED_FOR);
        let address = address.clone();
        entry.is_drawn_again = true;
        entry.task = Some(cx.spawn(async move |this, cx| {
            let opened = cx
                .background_spawn(async move { open(file, room, limits) })
                .await;
            let _ = this.update(cx, |this, cx| this.replace(&address, opened, cx));
        }));
        true
    }

    fn replace(
        &mut self,
        address: &PictureAddress,
        opened: Result<Kept, NotOpened>,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.entries.get_mut(address) else {
            return;
        };
        entry.is_drawn_again = false;
        entry.playing = None;
        if let Ok(kept) = opened {
            if let State::Kept(before) = std::mem::replace(&mut entry.state, State::Kept(kept)) {
                self.no_longer_drawn.push(before.image);
            }
            self.draw_again(address, cx);
        }
        self.load_the_next(cx);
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
            entry.is_drawn_again = false;
            entry.playing = None;
            if let State::Kept(gone) = std::mem::replace(&mut entry.state, State::Waiting) {
                entry.progress = Progress::default();
                kept -= gone.bytes();
                self.no_longer_drawn.push(gone.image);
            }
        }
    }
}

fn open(file: Arc<[u8]>, room: PixelSize, limits: Limits) -> Result<Kept, NotOpened> {
    let original = picture_file::size_of(&file, limits.pixels)?;
    let image = picture_file::draw(&file, original.shrunk_into(room))?;
    Ok(Kept {
        file,
        original,
        image,
        drawn_into: room,
        has_moved: false,
        is_a_still: false,
    })
}
