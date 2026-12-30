use std::{
    borrow::Cow,
    collections::{BTreeMap, HashMap},
    ops::Range,
    sync::Arc,
    time::Duration,
};

use bbs_screen::{COLUMNS, Cell, Cells, DEFAULT_BACKGROUND, Position, ScreenModel, Selection};
use gpui::{
    App, AppContext, Bounds, ClipboardItem, Context, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent,
    Keystroke, KeystrokeEvent, ParentElement, Pixels, Point, Render, RenderImage, Styled,
    Subscription, Task, UTF16Selection, Window, canvas, deferred, div, prelude::FluentBuilder,
};

use crate::{
    article_page::ROWS_OF_TEXT,
    article_reader::{ArticleReader, Pressed, ScrollKey},
    blinking::Blinking,
    composition::Composition,
    glide::Glide,
    grid_element::GridElement,
    grid_placement::GridPlacement,
    keys::{self, CharacterKey, TextToSend},
    long_page::{Link, LongPage},
    look::Look,
    mouse_selection::{CopySelection, KEY_CONTEXT, MouseSelection},
    paint_plan::{CellMetrics, PixelRect, Visible, has_blinking_text},
    picture_address::PictureAddress,
    picture_element::{PlacedPicture, Shown, zoomed_picture},
    picture_file::{self, Animation},
    picture_size::{self, PictureSize},
    picture_store::{MOST_BYTES_KEPT, PictureStore, Seen},
    settings::PictureSettings,
    site::Encoding,
};

pub const INITIAL_WIDTH: f32 = 960.0;
pub const INITIAL_HEIGHT: f32 = 720.0;
pub const GRID: &str = "grid";

pub const PATIENCE: Duration = Duration::from_secs(5);
pub const PATIENCE_WITH_A_KEY: Duration = Duration::from_secs(1);

const ABOVE_EVERY_FIELD: usize = usize::MAX;

type TypedListener = Box<dyn Fn(Vec<u8>, &mut App)>;
type EncodingSource = Box<dyn Fn(&App) -> Encoding>;

struct Surface<'a> {
    page: Cow<'a, ScreenModel>,
    long: Option<&'a LongPage>,
}

impl Cells for Surface<'_> {
    fn cell(&self, position: Position) -> Cell {
        match self.long {
            Some(long) => long.cell(position),
            None => self
                .page
                .rows()
                .get(position.row)
                .map_or(Cell::BLANK, |row| row[position.column]),
        }
    }
}

struct OpenedLink {
    link: Link,
    size: PictureSize,
}

struct Zoomed {
    image: Option<Arc<RenderImage>>,
    _drawing: Task<()>,
}

pub struct GridView {
    model: Entity<ScreenModel>,
    focus: FocusHandle,
    on_typed: Option<TypedListener>,
    encoding: Option<EncodingSource>,
    text_input_is_busy: bool,
    composition: Option<Composition>,
    is_resetting_the_input_method: bool,
    characters_not_sent: Vec<char>,
    blinking: Blinking,
    pub(crate) mouse_selection: MouseSelection,
    look: Look,
    reader: ArticleReader,
    glide: Glide,
    patience: Option<Task<()>>,
    patience_with_a_key: Option<Task<()>>,
    article_with_the_selection: Option<usize>,
    _sees_keys_before_shortcuts: Subscription,
    pictures: Entity<PictureStore>,
    picture_settings: PictureSettings,
    links: Vec<OpenedLink>,
    article_with_the_links: Option<usize>,
    metrics: Option<CellMetrics>,
    zoomed: Option<Zoomed>,
    _follows_the_site: Subscription,
    _follows_the_pictures: Subscription,
}

impl GridView {
    pub fn new(model: Entity<ScreenModel>, cx: &mut Context<Self>) -> Self {
        let this = cx.weak_entity();
        let pictures = cx.new(|_| PictureStore::default());
        let mut view = Self {
            blinking: Blinking::new(model.read(cx).cursor()),
            _follows_the_site: cx.observe(&model, |this, _, cx| this.follow_the_site(cx)),
            _follows_the_pictures: cx.observe(&pictures, |this, _, cx| this.make_room(cx)),
            pictures,
            picture_settings: PictureSettings::default(),
            links: Vec::new(),
            article_with_the_links: None,
            metrics: None,
            zoomed: None,
            model,
            look: Look::default(),
            reader: ArticleReader::default(),
            glide: Glide::default(),
            patience: None,
            patience_with_a_key: None,
            article_with_the_selection: None,
            focus: cx.focus_handle(),
            on_typed: None,
            encoding: None,
            text_input_is_busy: false,
            composition: None,
            is_resetting_the_input_method: false,
            characters_not_sent: Vec::new(),
            mouse_selection: MouseSelection::default(),
            _sees_keys_before_shortcuts: cx.intercept_keystrokes(move |event, window, cx| {
                let _ = this.update(cx, |this, cx| this.take_key(event, window, cx));
            }),
        };
        view.follow_the_site(cx);
        view
    }

    pub fn still(mut self, visible: Visible) -> Self {
        self.blinking = Blinking::still(visible);
        self
    }

    pub fn set_cursor_blinks(&mut self, blinks: bool, cx: &mut Context<Self>) {
        self.blinking.set_cursor_blinks(blinks);
        self.follow_page(cx);
    }

    pub fn look(&self) -> &Look {
        &self.look
    }

    pub fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        if self.look != look {
            self.look = look;
            cx.notify();
        }
    }

    pub fn visible(&self) -> Visible {
        self.blinking.visible()
    }

    pub fn selection(&self) -> Option<Selection> {
        self.mouse_selection.selection()
    }

    pub fn select_in_sight(&mut self, selection: Selection, cx: &mut Context<Self>) {
        let rows_above = self
            .long_page(cx)
            .map_or(0, |(long, top)| long.first_row_from(top));
        self.select(selection.moved_down(rows_above), cx);
    }

    pub fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        let mut mouse_selection = std::mem::take(&mut self.mouse_selection);
        mouse_selection.select(selection, &self.surface(cx));
        self.mouse_selection = mouse_selection;
        cx.notify();
    }

    pub(crate) fn cell_under(
        &self,
        point: Point<Pixels>,
        placement: GridPlacement,
        cx: &App,
    ) -> Position {
        let cell = placement.cell_at(point);
        let Some((long, top)) = self.long_page(cx) else {
            return cell;
        };
        let last_row = ROWS_OF_TEXT as f64 - 1.0;
        let height = (top + placement.rows_below_the_top(point)).clamp(top, top + last_row);
        let row = long.row_at(height);
        let is_on_a_picture = height >= (long.height_down_to(row) + 1) as f64;
        Position {
            row,
            column: if is_on_a_picture {
                COLUMNS - 1
            } else {
                cell.column
            },
        }
    }

    fn copy_selection(&mut self, _: &CopySelection, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.mouse_selection.text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        }
    }

    pub(crate) fn follow_the_site(&mut self, cx: &mut Context<Self>) {
        let before = self.reader.long_page().map(|(_, top)| top);
        let page = self.model.clone();
        let key = self.reader.follow(page.read(cx));
        if self.reader.long_page().map(|(_, top)| top) != before {
            self.glide.stop();
        }
        self.open_links(cx);
        self.send_for_the_reader(key, cx);
        self.follow_page(cx);
    }

    pub fn set_pictures(&mut self, settings: PictureSettings, cx: &mut Context<Self>) {
        if self.picture_settings != settings {
            self.picture_settings = settings;
            self.links.clear();
            self.pictures
                .update(cx, |store, cx| store.set_animates(settings.animate, cx));
            self.open_links(cx);
            self.follow_page(cx);
        }
    }

    pub fn pictures(&self) -> &Entity<PictureStore> {
        &self.pictures
    }

    pub(crate) fn set_metrics(&mut self, metrics: CellMetrics, cx: &mut Context<Self>) {
        if self.metrics != Some(metrics) {
            self.metrics = Some(metrics);
            self.open_links(cx);
        }
    }

    fn open_links(&mut self, cx: &mut Context<Self>) {
        let article = self.reader.article();
        let number = article.map(|(number, _)| number);
        if self.article_with_the_links != number {
            self.article_with_the_links = number;
            self.links.clear();
            self.pictures
                .update(cx, |store, _| store.forget_everything());
        }
        let Some(((_, long), metrics)) = self.reader.article().zip(self.metrics) else {
            return;
        };
        let mut opened: HashMap<(usize, PictureAddress), PictureSize> = self
            .links
            .drain(..)
            .map(|opened| ((opened.link.row, opened.link.address), opened.size))
            .collect();
        for link in long.links() {
            let size = opened
                .remove(&(link.row, link.address.clone()))
                .unwrap_or_else(|| self.picture_settings.size_in(link.section));
            if let Some(room) = size.most_room(metrics) {
                self.pictures
                    .update(cx, |store, cx| store.want(&link.address, room, cx));
                self.links.push(OpenedLink { link, size });
            }
        }
        self.make_room(cx);
    }

    fn make_room(&mut self, cx: &mut Context<Self>) {
        let Some(metrics) = self.metrics else {
            return;
        };
        let mut below = BTreeMap::new();
        for opened in &self.links {
            let (_, rows) = self.drawn(opened, metrics, cx);
            if rows > 0 {
                *below.entry(opened.link.row).or_insert(0) += rows;
            }
        }
        self.reader.set_rows_of_pictures(below);
        cx.notify();
    }

    fn drawn(
        &self,
        opened: &OpenedLink,
        metrics: CellMetrics,
        cx: &App,
    ) -> (picture_size::Pixels, usize) {
        let whole_row = picture_size::Pixels {
            width: metrics.grid_width() as u32,
            height: metrics.line_height as u32,
        };
        let original = match self.pictures.read(cx).see(&opened.link.address) {
            Seen::NotYet => return (picture_size::Pixels::default(), 0),
            Seen::TooLarge | Seen::Broken => return (whole_row, 1),
            Seen::Picture { original, .. } | Seen::WithoutItsPicture { original } => original,
        };
        let size = opened
            .size
            .most_room(metrics)
            .map_or(whole_row, |room| original.shrunk_into(room));
        (size, size.height.div_ceil(whole_row.height) as usize)
    }

    pub(crate) fn pictures_in_sight(
        &self,
        placement: GridPlacement,
        cx: &App,
    ) -> Vec<PlacedPicture> {
        let Some((long, top)) = self.long_page(cx) else {
            return Vec::new();
        };
        let metrics = placement.metrics;
        let mut placed = Vec::new();
        let mut last_row = None;
        let mut rows_above = 0;
        for (order, opened) in self.links.iter().enumerate() {
            let row = opened.link.row;
            if last_row != Some(row) {
                rows_above = 0;
                last_row = Some(row);
            }
            let (size, rows) = self.drawn(opened, metrics, cx);
            let first = (long.height_down_to(row) + 1 + rows_above) as f64 - top;
            rows_above += rows;
            if rows == 0 || first + rows as f64 <= 0.0 || first >= ROWS_OF_TEXT as f64 {
                continue;
            }
            let shown = match self.pictures.read(cx).see(&opened.link.address) {
                Seen::NotYet | Seen::WithoutItsPicture { .. } => Shown::Nothing,
                Seen::TooLarge => Shown::TooLarge,
                Seen::Broken => Shown::Broken,
                Seen::Picture { original, image } => Shown::Picture {
                    image: image.clone(),
                    percent: (f64::from(size.width) / f64::from(original.width) * 100.0).round()
                        as u32,
                },
            };
            let bounds = placement.bounds(PixelRect {
                x: (metrics.grid_width() - size.width as i32) / 2,
                y: (first * f64::from(metrics.line_height)).round() as i32,
                width: size.width as i32,
                height: size.height as i32,
            });
            placed.push(PlacedPicture {
                order,
                address: opened.link.address.clone(),
                bounds,
                shown,
            });
        }
        placed
    }

    pub(crate) fn try_picture_again(&mut self, address: &PictureAddress, cx: &mut Context<Self>) {
        self.pictures
            .update(cx, |store, cx| store.try_again(address, cx));
    }

    pub(crate) fn load_large_picture(&mut self, address: &PictureAddress, cx: &mut Context<Self>) {
        self.pictures
            .update(cx, |store, cx| store.load_however_large(address, cx));
    }

    pub(crate) fn zoom(
        &mut self,
        address: &PictureAddress,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((file, original)) = self.pictures.read(cx).file(address) else {
            return;
        };
        let device = |length: Pixels| (f32::from(length) * window.scale_factor()) as u32;
        let viewport = window.viewport_size();
        let size = original.shrunk_into(picture_size::Pixels {
            width: device(viewport.width),
            height: device(viewport.height),
        });
        let animation = if self.picture_settings.animate {
            Animation::Plays {
                most_bytes: MOST_BYTES_KEPT,
            }
        } else {
            Animation::StaysOnTheFirstFrame
        };
        let drawing = cx.spawn(async move |this, cx| {
            let drawn = cx
                .background_spawn(async move { picture_file::draw(&file, size, animation) })
                .await;
            let _ = this.update(cx, |this, cx| {
                match (&mut this.zoomed, drawn) {
                    (Some(zoomed), Ok(image)) => zoomed.image = Some(image),
                    _ => this.zoomed = None,
                }
                cx.notify();
            });
        });
        self.zoomed = Some(Zoomed {
            image: None,
            _drawing: drawing,
        });
        window.focus(&self.focus, cx);
        cx.notify();
    }

    pub(crate) fn stop_zooming(&mut self, cx: &mut Context<Self>) {
        if let Some(Zoomed {
            image: Some(image), ..
        }) = self.zoomed.take()
        {
            cx.drop_image(image, None);
        }
        cx.notify();
    }

    pub fn is_zoomed(&self) -> bool {
        self.zoomed.is_some()
    }

    fn send_for_the_reader(&mut self, key: Option<Vec<u8>>, cx: &mut Context<Self>) {
        let Some(key) = key else {
            return;
        };
        self.start_waiting(cx);
        if let Some(listener) = &self.on_typed {
            listener(key, cx);
        }
    }

    fn start_waiting(&mut self, cx: &mut Context<Self>) {
        self.patience = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PATIENCE).await;
            let _ = this.update(cx, |this, cx| {
                let page = this.model.clone();
                this.reader.stop_waiting_for_a_page(page.read(cx));
                this.follow_page(cx);
            });
        }));
    }

    pub fn site_gets(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        self.reader.site_gets(bytes);
        self.glide.stop();
        if self.reader.long_page().is_some() {
            self.patience_with_a_key = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PATIENCE_WITH_A_KEY).await;
                let _ = this.update(cx, |this, _| this.reader.stop_waiting_for_an_answer());
            }));
            self.follow_page(cx);
        }
    }

    fn scrolls_with(
        &mut self,
        keystroke: &Keystroke,
        bytes: &[u8],
        cx: &mut Context<Self>,
    ) -> bool {
        keys::scroll_key(keystroke).is_some_and(|key| self.press_scroll_key(key, bytes, cx))
    }

    fn press_scroll_key(&mut self, key: ScrollKey, bytes: &[u8], cx: &mut Context<Self>) -> bool {
        let Pressed::Scrolled { to_send } = self.reader.press(key, bytes) else {
            return false;
        };
        self.glide.stop();
        self.send_for_the_reader(to_send, cx);
        self.follow_page(cx);
        true
    }

    pub(crate) fn scroll_smoothly(&mut self, rows: f64, cx: &mut Context<Self>) {
        self.scroll(rows, cx);
        self.follow_page(cx);
    }

    pub fn scroll_exactly(&mut self, rows: f64, cx: &mut Context<Self>) {
        self.scroll(rows, cx);
        self.glide.stop();
        self.follow_page(cx);
    }

    fn scroll(&mut self, rows: f64, cx: &mut Context<Self>) {
        let Some((_, before)) = self.reader.long_page() else {
            return;
        };
        let to_send = self.reader.scroll_by(rows);
        if let Some((_, top)) = self.reader.long_page() {
            self.glide.add(before - top, cx.background_executor().now());
        }
        self.send_for_the_reader(to_send, cx);
    }

    pub fn long_page(&self, cx: &App) -> Option<(&LongPage, f64)> {
        let behind = self.glide.rows_behind(cx.background_executor().now());
        self.reader
            .long_page()
            .map(|(long, top)| (long, top + behind))
    }

    fn surface<'a>(&'a self, cx: &'a App) -> Surface<'a> {
        Surface {
            page: self.shown_page(cx),
            long: self.reader.long_page().map(|(long, _)| long),
        }
    }

    fn follow_page(&mut self, cx: &mut Context<Self>) {
        let page = self.shown_page(cx);
        let cursor = page.cursor();
        let text_blinks = match self.long_page(cx) {
            Some((long, top)) => has_blinking_text(
                long.rows_in_sight(top)
                    .into_iter()
                    .filter_map(|row| long.row(row.number))
                    .chain([&page.rows()[ROWS_OF_TEXT]]),
            ),
            None => has_blinking_text(page.rows()),
        };
        let article = self.reader.shown_article();
        if self.article_with_the_selection != article
            || !self.mouse_selection.is_still_on(&self.surface(cx))
        {
            self.article_with_the_selection = article;
            self.mouse_selection = MouseSelection::default();
        }
        self.blinking.follow(cursor, text_blinks, Self::blink, cx);
        cx.notify();
    }

    fn blink(&mut self, cx: &mut Context<Self>) {
        self.blinking.toggle();
        cx.notify();
    }

    pub fn start_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.characters_not_sent.clear();
        self.mouse_selection = MouseSelection::default();
        self.reader = ArticleReader::default();
        self.stop_zooming(cx);
        self.open_links(cx);
        self.glide.stop();
        self.patience = None;
        self.patience_with_a_key = None;
        self.text_input_is_busy = false;
        if self.composition.is_some() {
            self.set_composition(None, cx);
            self.reset_the_input_method(window, cx);
        }
        cx.notify();
    }

    fn reset_the_input_method(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_resetting_the_input_method = true;
        cx.on_next_frame(window, |_, window, cx| {
            cx.on_next_frame(window, |this, _, cx| {
                this.is_resetting_the_input_method = false;
                cx.notify();
            });
        });
    }

    pub fn encoding_from(mut self, source: impl Fn(&App) -> Encoding + 'static) -> Self {
        self.encoding = Some(Box::new(source));
        self
    }

    fn encoding(&self, cx: &App) -> Encoding {
        self.encoding
            .as_ref()
            .map(|source| source(cx))
            .unwrap_or_default()
    }

    pub fn on_typed(mut self, listener: impl Fn(Vec<u8>, &mut App) + 'static) -> Self {
        self.on_typed = Some(Box::new(listener));
        self
    }

    pub fn shown_page<'a>(&'a self, cx: &'a App) -> Cow<'a, ScreenModel> {
        let page = self.model.read(cx);
        match &self.composition {
            Some(composition) => Cow::Owned(composition.shown_on(page)),
            None => Cow::Borrowed(page),
        }
    }

    fn take_key(&mut self, event: &KeystrokeEvent, window: &Window, cx: &mut Context<Self>) {
        if !self.focus.is_focused(window) {
            return;
        }
        if let Some(bytes) = keys::bytes_for_key(&event.keystroke) {
            cx.stop_propagation();
            if self.is_zoomed() {
                if event.keystroke.key == "escape" {
                    self.stop_zooming(cx);
                }
                return;
            }
            if self.composition.is_none() && !self.scrolls_with(&event.keystroke, &bytes, cx) {
                self.send(TextToSend::all(bytes), cx);
            }
        }
    }

    fn take_character(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.is_zoomed() {
            cx.stop_propagation();
            return;
        }
        match keys::character_key(event) {
            Some(CharacterKey::Typed(_)) if self.composition.is_some() => cx.stop_propagation(),
            Some(CharacterKey::Typed(text)) if !self.text_input_is_busy => {
                cx.stop_propagation();
                if !self.scrolls_with(&event.keystroke, text.as_bytes(), cx) {
                    let encoding = self.encoding(cx);
                    self.send(keys::text_to_send(&text, encoding), cx);
                }
            }
            Some(CharacterKey::LeftToTextInput) => self.text_input_is_busy = true,
            Some(CharacterKey::Reserved) => cx.stop_propagation(),
            Some(CharacterKey::Typed(_)) | None => {}
        }
    }

    fn send(&mut self, text: TextToSend, cx: &mut Context<Self>) {
        let TextToSend {
            bytes,
            without_code,
        } = text;
        if !bytes.is_empty() {
            self.site_gets(&bytes, cx);
            if let Some(listener) = &self.on_typed {
                listener(bytes, cx);
            }
        }
        if self.characters_not_sent != without_code {
            self.characters_not_sent = without_code;
            cx.notify();
        }
    }

    pub fn not_sent_notice(&self) -> Option<String> {
        (!self.characters_not_sent.is_empty()).then(|| {
            let characters: String = self.characters_not_sent.iter().collect();
            format!("Big5-UAO 沒有這些字，沒有送出：{characters}")
        })
    }

    pub fn is_composing(&self) -> bool {
        self.composition.is_some()
    }

    pub fn composition_starts_at(&self, cx: &App) -> Option<Position> {
        let cursor = self.model.read(cx).cursor();
        self.composition
            .as_ref()
            .map(|composition| composition.position_of(0, cursor))
    }

    fn set_composition(&mut self, composition: Option<Composition>, cx: &mut Context<Self>) {
        if self.composition.is_some() || composition.is_some() {
            self.composition = composition;
            self.follow_page(cx);
        }
    }
}

impl Focusable for GridView {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for GridView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.composition.is_some() && !self.focus.is_focused(window) {
            self.reset_the_input_method(window, cx);
            cx.defer_in(window, |this, _, cx| this.set_composition(None, cx));
        }
        let no_longer_drawn = self
            .pictures
            .update(cx, |store, _| store.take_what_is_no_longer_drawn());
        for image in no_longer_drawn {
            cx.drop_image(image, Some(window));
        }
        if !self.glide.is_over(cx.background_executor().now()) {
            window.request_animation_frame();
        }
        #[cfg(not(windows))]
        if self.composition.is_some() {
            window.invalidate_character_coordinates();
        }
        div()
            .track_focus(&self.focus)
            .key_context(KEY_CONTEXT)
            .debug_selector(|| GRID.to_owned())
            .on_action(cx.listener(Self::copy_selection))
            .on_key_down(cx.listener(Self::take_character))
            .size_full()
            .bg(self.look.hsla(DEFAULT_BACKGROUND))
            .child(GridElement::new(cx.entity(), self.visible()))
            .when_some(self.zoomed.as_ref(), |grid, zoomed| {
                grid.child(zoomed_picture(zoomed.image.clone(), cx.entity(), window))
            })
            .when(self.is_resetting_the_input_method, |grid| {
                grid.child(keep_text_input_from_any_other_field(cx.entity()))
            })
    }
}

fn keep_text_input_from_any_other_field(grid: Entity<GridView>) -> impl IntoElement {
    deferred(canvas(
        |_, _, _| (),
        move |bounds, (), window, cx| {
            if let Some(focused) = window.focused(cx) {
                window.handle_input(&focused, ElementInputHandler::new(bounds, grid), cx);
            }
        },
    ))
    .with_priority(ABOVE_EVERY_FIELD)
}

impl EntityInputHandler for GridView {
    fn accepts_text_input(&self, _window: &mut Window, _cx: &mut Context<Self>) -> bool {
        !self.is_resetting_the_input_method
    }

    fn replace_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.text_input_is_busy = false;
        self.set_composition(None, cx);
        if !self.is_resetting_the_input_method
            && !self.is_zoomed()
            && !(text == keys::SPACE
                && self.press_scroll_key(ScrollKey::PageDown, text.as_bytes(), cx))
        {
            let encoding = self.encoding(cx);
            self.send(keys::text_to_send(text, encoding), cx);
        }
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_resetting_the_input_method || self.is_zoomed() {
            return;
        }
        let caret = new_selected_range.map(|range| range.end);
        self.set_composition(Composition::new(new_text, caret), cx);
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.set_composition(None, cx);
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        self.composition.as_ref().map(Composition::utf16_range)
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let caret = self
            .composition
            .as_ref()
            .map_or(0, Composition::utf16_caret);
        Some(UTF16Selection {
            range: caret..caret,
            reversed: false,
        })
    }

    fn text_for_range(
        &mut self,
        _range: Range<usize>,
        _adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        None
    }

    fn bounds_for_range(
        &mut self,
        range: Range<usize>,
        painted_grid: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let cursor = self.model.read(cx).cursor();
        let position = match &self.composition {
            Some(composition) => composition.position_of(range.start, cursor),
            None => cursor,
        };
        let placement = GridPlacement::within(painted_grid, window.scale_factor());
        Some(placement.cell_bounds(position))
    }

    fn character_index_for_point(
        &mut self,
        _point: Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        None
    }
}
