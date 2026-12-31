use std::collections::{BTreeMap, HashMap};

use gpui::{App, AppContext, Context, Entity};

use crate::{
    article_page::ROWS_OF_TEXT,
    grid_placement::GridPlacement,
    link_mark::LinkMark,
    long_page::{Link, LongPage},
    paint_plan::{CellMetrics, PixelRect},
    picture_address::{PictureAddress, Preview, leads_to_a_picture},
    picture_element::{PlacedPicture, Shown},
    picture_size::{PictureSize, PixelSize},
    picture_store::{PictureStore, Seen},
    settings::PictureSettings,
    web_address::WebLink,
};

pub struct ArticlePictures {
    store: Entity<PictureStore>,
    settings: PictureSettings,
    opened: Vec<OpenedLink>,
    article: Option<usize>,
    metrics: Option<CellMetrics>,
}

struct OpenedLink {
    link: Link,
    size: PictureSize,
}

struct Drawn {
    size: PixelSize,
    rows: usize,
    shown: Shown,
}

impl OpenedLink {
    fn room(&self, metrics: CellMetrics) -> Option<PixelSize> {
        room_for(&self.link.preview, self.size, metrics)
    }
}

fn room_for(preview: &Preview, size: PictureSize, metrics: CellMetrics) -> Option<PixelSize> {
    if preview.video.is_some() {
        size.room_for_a_video(metrics)
    } else {
        size.most_room(metrics)
    }
}

pub fn mark_without_pictures(link: &WebLink) -> LinkMark {
    if leads_to_a_picture(&link.address) {
        LinkMark::NotShown
    } else {
        LinkMark::Plain
    }
}

impl ArticlePictures {
    pub fn new(cx: &mut App) -> Self {
        Self {
            store: cx.new(|_| PictureStore::default()),
            settings: PictureSettings::default(),
            opened: Vec::new(),
            article: None,
            metrics: None,
        }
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
        }
        let mut sizes: HashMap<(usize, PictureAddress), PictureSize> = self
            .opened
            .drain(..)
            .map(|opened| ((opened.link.row, opened.link.preview.address), opened.size))
            .collect();
        let links = article.map_or_else(Vec::new, |(_, long)| long.links());
        let mut wanted = Vec::new();
        for link in links {
            let size = sizes
                .remove(&(link.row, link.preview.address.clone()))
                .unwrap_or_else(|| self.settings.size_in(link.section));
            let Some(room) = self
                .metrics
                .and_then(|metrics| room_for(&link.preview, size, metrics))
            else {
                continue;
            };
            wanted.push((link.preview.address.clone(), room));
            self.opened.push(OpenedLink { link, size });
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
            Some(preview) if is_open(&preview) => self.store.read(cx).mark(&preview.address),
            _ => mark_without_pictures(link),
        }
    }

    pub fn rows_below(&self, cx: &App) -> BTreeMap<usize, usize> {
        let mut below = BTreeMap::new();
        let Some(metrics) = self.metrics else {
            return below;
        };
        for opened in &self.opened {
            let rows = self.drawn(opened, metrics, cx).rows;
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
    ) -> Vec<PlacedPicture> {
        let metrics = placement.metrics;
        let mut placed = Vec::new();
        let mut last_row = None;
        let mut rows_above = 0;
        for (order, opened) in self.opened.iter().enumerate() {
            let row = opened.link.row;
            if last_row.replace(row) != Some(row) {
                rows_above = 0;
            }
            let Drawn { size, rows, shown } = self.drawn(opened, metrics, cx);
            let first = (long.height_down_to(row) + 1 + rows_above) as f64 - top;
            rows_above += rows;
            if rows == 0 || first + rows as f64 <= 0.0 || first >= ROWS_OF_TEXT as f64 {
                continue;
            }
            let bounds = placement.bounds(PixelRect {
                x: (metrics.grid_width() - size.width as i32) / 2,
                y: (first * f64::from(metrics.line_height)).round() as i32,
                width: size.width as i32,
                height: size.height as i32,
            });
            placed.push(PlacedPicture {
                order,
                preview: opened.link.preview.clone(),
                line_height: placement.length(metrics.line_height),
                bounds,
                shown,
            });
        }
        placed
    }

    fn drawn(&self, opened: &OpenedLink, metrics: CellMetrics, cx: &App) -> Drawn {
        let whole_row = PixelSize {
            width: metrics.grid_width() as u32,
            height: metrics.line_height as u32,
        };
        let notice = |shown| Drawn {
            size: whole_row,
            rows: 1,
            shown,
        };
        let picture = |original: PixelSize| {
            let size = match opened.room(metrics) {
                Some(room) if opened.link.preview.video.is_some() => original.fitted_into(room),
                Some(room) => original.shrunk_into(room),
                None => whole_row,
            };
            let rows = size.height.div_ceil(whole_row.height) as usize;
            (size, rows)
        };
        match self.store.read(cx).see(&opened.link.preview.address) {
            Seen::NotYet => Drawn {
                size: PixelSize::default(),
                rows: 0,
                shown: Shown::Nothing,
            },
            Seen::TooLarge => notice(Shown::TooLarge),
            Seen::FarTooLarge => notice(Shown::FarTooLarge),
            Seen::Broken => notice(Shown::Broken),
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
                let share = f64::from(size.width) / f64::from(original.width);
                Drawn {
                    size,
                    rows,
                    shown: Shown::Picture {
                        image: image.clone(),
                        percent: (share * 100.0).round() as u32,
                    },
                }
            }
        }
    }
}
