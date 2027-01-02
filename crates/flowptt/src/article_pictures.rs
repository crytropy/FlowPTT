use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use gpui::{AnyElement, App, AppContext, Bounds, Context, Entity, Pixels, RenderImage, Window};

use crate::{
    article_page::ROWS_OF_TEXT,
    grid_placement::GridPlacement,
    grid_view::GridView,
    link_mark::LinkMark,
    long_page::{Link, LongPage},
    paint_plan::{CellMetrics, PixelRect},
    picture_address::{PictureAddress, PicturePreview, Preview},
    picture_element::{PlacedPicture, Shown},
    picture_notice::{self, WhyNot},
    picture_size::{PictureSize, PixelSize},
    picture_store::{PictureStore, Seen},
    settings::PictureSettings,
    web_address::WebLink,
    x_post_card::XPostCard,
    x_post_element::PlacedPost,
    x_post_store::XPostStore,
};

pub struct ArticlePictures {
    store: Entity<PictureStore>,
    posts: Entity<XPostStore>,
    settings: PictureSettings,
    opened: Vec<OpenedLink>,
    article: Option<usize>,
    metrics: Option<CellMetrics>,
}

struct OpenedLink {
    link: Link,
    size: PictureSize,
    card: Option<Arc<XPostCard>>,
}

pub enum Placed {
    Picture(PlacedPicture),
    Post(PlacedPost),
}

impl Placed {
    pub fn bounds(&self) -> Bounds<Pixels> {
        match self {
            Self::Picture(picture) => picture.bounds,
            Self::Post(post) => post.bounds,
        }
    }

    pub fn pictures(&self) -> Vec<PictureAddress> {
        match self {
            Self::Picture(picture) => vec![picture.preview.address.clone()],
            Self::Post(post) => post.card.pictures().map(|(address, _)| address).collect(),
        }
    }

    pub fn into_element(
        self,
        in_sight: Bounds<Pixels>,
        grid: Entity<GridView>,
        window: &Window,
        cx: &App,
    ) -> Option<AnyElement> {
        match self {
            Self::Picture(picture) => picture.into_element(grid, window, cx),
            Self::Post(post) => Some(post.into_element(in_sight, grid, window, cx)),
        }
    }
}

struct Drawn {
    size: PixelSize,
    rows: usize,
    shown: Shown,
}

fn room_for(
    preview: &PicturePreview,
    size: PictureSize,
    metrics: CellMetrics,
) -> Option<PixelSize> {
    if preview.video.is_some() {
        size.room_for_a_video(metrics)
    } else {
        size.most_room(metrics)
    }
}

impl ArticlePictures {
    pub fn new(cx: &mut App) -> Self {
        Self {
            store: cx.new(|_| PictureStore::default()),
            posts: cx.new(|_| XPostStore::default()),
            settings: PictureSettings::default(),
            opened: Vec::new(),
            article: None,
            metrics: None,
        }
    }

    pub fn posts(&self) -> &Entity<XPostStore> {
        &self.posts
    }

    pub fn store(&self) -> &Entity<PictureStore> {
        &self.store
    }

    pub fn change_settings<V>(&mut self, settings: PictureSettings, cx: &mut Context<V>) -> bool {
        if self.settings == settings {
            return false;
        }
        self.settings = settings;
        self.opened.clear();
        self.store
            .update(cx, |store, cx| store.set_animates(settings.animate, cx));
        true
    }

    pub fn change_metrics(&mut self, metrics: CellMetrics) -> bool {
        self.metrics.replace(metrics) != Some(metrics)
    }

    pub fn open<V>(&mut self, article: Option<(usize, &LongPage)>, cx: &mut Context<V>) {
        let number = article.map(|(number, _)| number);
        if self.article != number {
            self.article = number;
            self.opened.clear();
            self.posts.update(cx, |store, cx| store.want_only(&[], cx));
        }
        let mut sizes: HashMap<(usize, Preview), PictureSize> = self
            .opened
            .drain(..)
            .map(|opened| ((opened.link.row, opened.link.preview), opened.size))
            .collect();
        let links = article.map_or_else(Vec::new, |(_, long)| long.links());
        for link in links {
            let size = sizes
                .remove(&(link.row, link.preview.clone()))
                .unwrap_or_else(|| self.settings.size_in(link.section));
            let is_a_post = link.preview.post().is_some();
            if size != PictureSize::Off && (self.settings.posts_on_x || !is_a_post) {
                self.opened.push(OpenedLink {
                    link,
                    size,
                    card: None,
                });
            }
        }
        let posts: Vec<_> = self
            .opened
            .iter()
            .filter_map(|opened| Some(opened.link.preview.post()?.id.clone()))
            .collect();
        self.posts
            .update(cx, |store, cx| store.want_only(&posts, cx));
        self.want_pictures(cx);
    }

    fn want_pictures<V>(&mut self, cx: &mut Context<V>) {
        let Some(metrics) = self.metrics else {
            return;
        };
        let mut wanted = Vec::new();
        for opened in &mut self.opened {
            match &opened.link.preview {
                Preview::Picture(picture) => {
                    let room = room_for(picture, opened.size, metrics);
                    wanted.extend(room.map(|room| (picture.address.clone(), room)));
                }
                Preview::Post(post) => {
                    let post = self.posts.read(cx).post(&post.id);
                    let card = post.and_then(|post| {
                        XPostCard::laid_out(post, opened.size, metrics, cx.text_system())
                    });
                    opened.card = card.map(Arc::new);
                    wanted.extend(opened.card.iter().flat_map(|card| card.pictures()));
                }
            }
        }
        self.store
            .update(cx, |store, cx| store.want_only(&wanted, cx));
    }

    pub fn mark(&self, link: &WebLink, cx: &App) -> LinkMark {
        let is_open = |preview: &Preview| {
            self.opened.iter().any(|opened| {
                link.places.iter().any(|(row, _)| *row == opened.link.row)
                    && opened.link.preview == *preview
            })
        };
        match Preview::of(&link.address) {
            Some(preview) if is_open(&preview) => match &preview {
                Preview::Picture(picture) => self.store.read(cx).mark(&picture.address),
                Preview::Post(post) => self.posts.read(cx).mark(&post.id),
            },
            _ => LinkMark::Plain,
        }
    }

    pub fn rows_below(&self, cx: &App) -> BTreeMap<usize, usize> {
        let mut below = BTreeMap::new();
        let Some(metrics) = self.metrics else {
            return below;
        };
        for opened in &self.opened {
            let rows = self.rows_of(opened, metrics, cx);
            if rows > 0 {
                *below.entry(opened.link.row).or_insert(0) += rows;
            }
        }
        below
    }

    pub fn in_sight(
        &self,
        long: &LongPage,
        top: f64,
        placement: GridPlacement,
        cx: &App,
    ) -> Vec<Placed> {
        let metrics = placement.metrics;
        let mut placed = Vec::new();
        let mut last_row = None;
        let mut rows_above = 0;
        for (order, opened) in self.opened.iter().enumerate() {
            let row = opened.link.row;
            if last_row.replace(row) != Some(row) {
                rows_above = 0;
            }
            let rows = self.rows_of(opened, metrics, cx);
            let first = (long.height_down_to(row) + 1 + rows_above) as f64 - top;
            rows_above += rows;
            if rows == 0 || first + rows as f64 <= 0.0 || first >= ROWS_OF_TEXT as f64 {
                continue;
            }
            let y = (first * f64::from(metrics.line_height)).round() as i32;
            match (&opened.link.preview, &opened.card) {
                (Preview::Picture(preview), _) => {
                    let Drawn { size, shown, .. } = self.drawn(preview, opened.size, metrics, cx);
                    let bounds = placement.bounds(PixelRect {
                        x: (metrics.grid_width() - size.width as i32) / 2,
                        y,
                        width: size.width as i32,
                        height: size.height as i32,
                    });
                    placed.push(Placed::Picture(PlacedPicture {
                        order,
                        preview: preview.clone(),
                        line_height: placement.length(metrics.line_height),
                        bounds,
                        shown,
                    }));
                }
                (Preview::Post(preview), Some(card)) => {
                    let bounds = placement.bounds(PixelRect {
                        x: 0,
                        y,
                        width: metrics.grid_width(),
                        height: rows as i32 * metrics.line_height,
                    });
                    let avatar = card.post.avatar.as_ref();
                    placed.push(Placed::Post(PlacedPost {
                        order,
                        address: preview.address.clone(),
                        card: card.clone(),
                        placement,
                        bounds,
                        avatar: avatar.and_then(|address| self.image(address, cx)),
                        tiles: card
                            .tiles
                            .iter()
                            .map(|tile| self.shown(&tile.picture, cx))
                            .collect(),
                    }));
                }
                (Preview::Post(_), None) => {}
            }
        }
        placed
    }

    fn image(&self, address: &PictureAddress, cx: &App) -> Option<Arc<RenderImage>> {
        match self.store.read(cx).see(address) {
            Seen::Picture { image, .. } => Some(image.clone()),
            _ => None,
        }
    }

    fn shown(&self, address: &PictureAddress, cx: &App) -> Shown {
        match self.store.read(cx).see(address) {
            Seen::NotYet | Seen::WithoutItsPicture { .. } => Shown::Nothing,
            Seen::Picture { image, .. } => Shown::Picture(image.clone()),
            Seen::TooLarge => Shown::Notice(WhyNot::TooLarge),
            Seen::FarTooLarge => Shown::Notice(WhyNot::FarTooLarge),
            Seen::Broken => Shown::Notice(WhyNot::Broken),
        }
    }

    fn rows_of(&self, opened: &OpenedLink, metrics: CellMetrics, cx: &App) -> usize {
        match &opened.link.preview {
            Preview::Picture(picture) => self.drawn(picture, opened.size, metrics, cx).rows,
            Preview::Post(_) => opened.card.as_ref().map_or(0, |card| card.rows),
        }
    }

    fn drawn(
        &self,
        preview: &PicturePreview,
        size: PictureSize,
        metrics: CellMetrics,
        cx: &App,
    ) -> Drawn {
        let whole_row = PixelSize {
            width: metrics.grid_width() as u32,
            height: metrics.line_height as u32,
        };
        let notice = |why| Drawn {
            size: PixelSize {
                width: PictureSize::Normal
                    .most_room(metrics)
                    .map_or(whole_row.width, |room| room.width),
                height: whole_row.height * picture_notice::ROWS as u32,
            },
            rows: picture_notice::ROWS,
            shown: Shown::Notice(why),
        };
        let room = room_for(preview, size, metrics);
        let picture = |original: PixelSize| {
            let size = match room {
                Some(room) if preview.video.is_some() => original.fitted_into(room),
                Some(room) => original.shrunk_into(room),
                None => whole_row,
            };
            let rows = size.height.div_ceil(whole_row.height) as usize;
            (size, rows)
        };
        match self.store.read(cx).see(&preview.address) {
            Seen::NotYet => Drawn {
                size: PixelSize::default(),
                rows: 0,
                shown: Shown::Nothing,
            },
            Seen::TooLarge => notice(WhyNot::TooLarge),
            Seen::FarTooLarge => notice(WhyNot::FarTooLarge),
            Seen::Broken => notice(WhyNot::Broken),
            Seen::WithoutItsPicture { original } => {
                let (size, rows) = picture(original);
                Drawn {
                    size,
                    rows,
                    shown: Shown::Nothing,
                }
            }
            Seen::Picture { original, image } => {
                let (size, rows) = picture(original);
                Drawn {
                    size,
                    rows,
                    shown: Shown::Picture(image.clone()),
                }
            }
        }
    }
}
