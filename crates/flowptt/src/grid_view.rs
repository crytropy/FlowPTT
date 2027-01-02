use std::{
    borrow::Cow,
    ops::Range,
    sync::Arc,
    time::{Duration, Instant},
};

use bbs_screen::{COLUMNS, Cell, Cells, DEFAULT_BACKGROUND, Position, ScreenModel, Selection};
use gpui::{
    App, AppContext, Bounds, ClipboardItem, Context, ElementInputHandler, Entity,
    EntityInputHandler, FocusHandle, Focusable, InteractiveElement, IntoElement, KeyDownEvent,
    Keystroke, KeystrokeEvent, ParentElement, Pixels, Point, Render, RenderImage, Styled,
    Subscription, Task, UTF16Selection, Window, canvas, deferred, div, prelude::FluentBuilder,
};

use crate::{
    article_header::ArticleHeader,
    article_page::{ROWS_OF_TEXT, has_a_wrap_mark},
    article_pictures::{ArticlePictures, Placed},
    article_reader::{ArticleReader, HeldKey, LastPage, Pressed, ScrollKey},
    blinking::Blinking,
    composition::Composition,
    glide::Glide,
    grid_element::GridElement,
    grid_placement::GridPlacement,
    keys::{self, CharacterKey, TextToSend},
    link_mark::LinkMark,
    long_page::LongPage,
    look::Look,
    mouse_selection::{CopySelection, KEY_CONTEXT, MouseSelection},
    paint_plan::{Visible, has_blinking_text},
    picture_address::PictureAddress,
    picture_element::zoomed_picture,
    picture_file,
    picture_player::{PlayedFrame, play},
    picture_size::PixelSize,
    picture_store::PictureStore,
    settings::{LiveSettings, PictureSettings},
    site::Encoding,
    web_address::{RowOfALine, WebLink, links_in_a_line},
};

pub const INITIAL_WIDTH: f32 = 960.0;
pub const INITIAL_HEIGHT: f32 = 720.0;
pub const GRID: &str = "grid";

pub const PATIENCE: Duration = Duration::from_secs(5);
pub const PATIENCE_WITH_A_KEY: Duration = Duration::from_secs(1);
const PAUSE_THAT_ENDS_TYPING: Duration = Duration::from_secs(1);

const ESCAPE: &str = "escape";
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
    last_key_ignored_at: Option<Instant>,
    composition: Option<Composition>,
    is_resetting_the_input_method: bool,
    characters_not_sent: Vec<char>,
    blinking: Blinking,
    pub(crate) mouse_selection: MouseSelection,
    look: Look,
    live_settings: LiveSettings,
    reader: ArticleReader,
    has_handed_the_site_over: bool,
    glide: Glide,
    patience: Option<Task<()>>,
    patience_with_a_key: Option<Task<()>>,
    article_with_the_selection: Option<usize>,
    _sees_keys_before_shortcuts: Subscription,
    pictures: ArticlePictures,
    height_above_the_grid: Pixels,
    zoomed: Option<Zoomed>,
    hovered_link: Option<String>,
    _follows_the_site: Subscription,
    _follows_the_pictures: Subscription,
    _follows_the_posts: Subscription,
}

impl GridView {
    pub fn new(model: Entity<ScreenModel>, cx: &mut Context<Self>) -> Self {
        let this = cx.weak_entity();
        let pictures = ArticlePictures::new(cx);
        let mut view = Self {
            blinking: Blinking::new(model.read(cx).cursor()),
            _follows_the_site: cx.observe(&model, |this, _, cx| this.follow_the_site(cx)),
            _follows_the_pictures: cx.observe(pictures.store(), |this, _, cx| this.make_room(cx)),
            _follows_the_posts: cx.observe(pictures.posts(), |this, _, cx| this.open_links(cx)),
            pictures,
            height_above_the_grid: Pixels::ZERO,
            zoomed: None,
            hovered_link: None,
            model,
            look: Look::default(),
            live_settings: LiveSettings::default(),
            reader: ArticleReader::default(),
            has_handed_the_site_over: false,
            glide: Glide::default(),
            patience: None,
            patience_with_a_key: None,
            article_with_the_selection: None,
            focus: cx.focus_handle(),
            on_typed: None,
            encoding: None,
            text_input_is_busy: false,
            last_key_ignored_at: None,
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
        self.hold_still(visible);
        self
    }

    pub fn hold_still(&mut self, visible: Visible) {
        self.blinking = Blinking::still(visible);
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

    pub fn live_settings(&self) -> &LiveSettings {
        &self.live_settings
    }

    pub fn set_live_settings(&mut self, settings: LiveSettings, cx: &mut Context<Self>) {
        if self.live_settings != settings {
            self.live_settings = settings;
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

    pub fn web_links(&self, cx: &App) -> Vec<WebLink> {
        if let Some((long, top)) = self.long_page(cx) {
            let rows = long.rows_in_sight(top);
            return match (rows.first(), rows.last()) {
                (Some(first), Some(last)) => long.web_links_around(first.number, last.number),
                _ => Vec::new(),
            };
        }
        let page = self.shown_page(cx);
        page.rows()
            .iter()
            .enumerate()
            .flat_map(|(number, cells)| {
                links_in_a_line(&[RowOfALine {
                    number,
                    cells,
                    goes_on_below: has_a_wrap_mark(cells),
                }])
            })
            .collect()
    }

    pub fn link_mark(&self, link: &WebLink, cx: &App) -> LinkMark {
        if self.long_page(cx).is_some() {
            self.pictures.mark(link, cx)
        } else {
            LinkMark::Plain
        }
    }

    pub fn hovered_link(&self) -> Option<&str> {
        self.hovered_link.as_deref()
    }

    pub(crate) fn set_hovered_link(&mut self, link: Option<String>, cx: &mut Context<Self>) {
        if self.hovered_link != link {
            self.hovered_link = link;
            cx.notify();
        }
    }

    pub(crate) fn open_link_at(&self, cell: Position, cx: &App) {
        let links = self.web_links(cx);
        if let Some(link) = links.iter().find(|link| link.covers(cell.row, cell.column)) {
            cx.open_url(&link.address);
        }
    }

    fn copy_selection(&mut self, _: &CopySelection, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = self.mouse_selection.text() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
        }
    }

    pub(crate) fn follow_the_site(&mut self, cx: &mut Context<Self>) {
        if self.has_handed_the_site_over {
            return;
        }
        let before = self.reader.long_page().map(|(_, top)| top);
        let page = self.model.clone();
        let was_coming_back = self.reader.is_coming_back();
        let key = self.reader.follow(page.read(cx));
        if self.reader.is_coming_back() && !was_coming_back {
            self.start_waiting(cx);
        }
        if self.reader.long_page().map(|(_, top)| top) != before {
            self.glide.stop();
        }
        self.open_links(cx);
        self.send_for_the_reader(key, cx);
        self.follow_page(cx);
        self.press_the_held_keys(cx);
    }

    fn press_the_held_keys(&mut self, cx: &mut Context<Self>) {
        while let Some(HeldKey { scrolls, bytes }) = self.reader.next_held_key() {
            let scrolled = scrolls.is_some_and(|key| self.press_scroll_key(key, &bytes, cx));
            if !scrolled {
                self.send_bytes(bytes, cx);
            }
        }
    }

    fn send_bytes(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        self.site_gets(&bytes, cx);
        if let Some(listener) = &self.on_typed {
            listener(bytes, cx);
        }
    }

    pub fn set_picture_settings(&mut self, settings: PictureSettings, cx: &mut Context<Self>) {
        if self.pictures.change_settings(settings, cx) {
            self.open_links(cx);
            self.follow_page(cx);
        }
    }

    pub fn pictures(&self) -> &Entity<PictureStore> {
        self.pictures.store()
    }

    pub(crate) fn is_placed_at(
        &mut self,
        placement: GridPlacement,
        top: Pixels,
        cx: &mut Context<Self>,
    ) {
        self.height_above_the_grid = top;
        if self.pictures.change_metrics(placement.metrics) {
            self.open_links(cx);
        }
    }

    fn open_links(&mut self, cx: &mut Context<Self>) {
        self.pictures.open(self.reader.article(), cx);
        self.make_room(cx);
    }

    fn make_room(&mut self, cx: &mut Context<Self>) {
        self.reader
            .set_rows_of_pictures(self.pictures.rows_below(cx));
        cx.notify();
    }

    pub(crate) fn previews_in_sight(&self, placement: GridPlacement, cx: &App) -> Vec<Placed> {
        self.long_page(cx).map_or_else(Vec::new, |(long, top)| {
            self.pictures.in_sight(long, top, placement, cx)
        })
    }

    pub(crate) fn try_picture_again(&mut self, address: &PictureAddress, cx: &mut Context<Self>) {
        self.pictures
            .store()
            .update(cx, |store, cx| store.try_again(address, cx));
    }

    pub(crate) fn load_large_picture(&mut self, address: &PictureAddress, cx: &mut Context<Self>) {
        self.pictures
            .store()
            .update(cx, |store, cx| store.load_however_large(address, cx));
    }

    pub(crate) fn zoom(
        &mut self,
        address: &PictureAddress,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((file, original)) = self.pictures().read(cx).file(address) else {
            return;
        };
        let device = |length: Pixels| (f32::from(length) * window.scale_factor()) as u32;
        let viewport = window.viewport_size();
        let size = original.shrunk_into(PixelSize {
            width: device(viewport.width),
            height: device(viewport.height - self.height_above_the_grid),
        });
        let animates = self.pictures().read(cx).animates();
        let drawing = cx.spawn(async move |this, cx| {
            let still = file.clone();
            let drawn = cx
                .background_spawn(async move { picture_file::draw(&still, size) })
                .await;
            let is_open = this.update(cx, |this, cx| match drawn {
                Ok(image) => {
                    this.show_zoomed(image, cx);
                    true
                }
                Err(_) => {
                    this.zoomed = None;
                    cx.notify();
                    false
                }
            });
            let frames = (animates && is_open.unwrap_or(false))
                .then(|| play(file, original, size))
                .flatten();
            let Some(frames) = frames else {
                return;
            };
            while let Ok(PlayedFrame { image, delay }) = frames.recv().await {
                if this
                    .update(cx, |this, cx| this.show_zoomed(image, cx))
                    .is_err()
                {
                    return;
                }
                cx.background_executor().timer(delay).await;
            }
        });
        self.zoomed = Some(Zoomed {
            image: None,
            _drawing: drawing,
        });
        self.set_composition(None, cx);
        self.reset_the_input_method(window, cx);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn show_zoomed(&mut self, image: Arc<RenderImage>, cx: &mut Context<Self>) {
        if let Some(zoomed) = &mut self.zoomed
            && let Some(before) = zoomed.image.replace(image)
        {
            cx.drop_image(before, None);
        }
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

    pub fn holds_keys(&self) -> bool {
        self.reader.holds_keys()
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
                let key = this.reader.stop_waiting_for_a_page(page.read(cx));
                this.send_for_the_reader(key, cx);
                this.follow_page(cx);
                this.press_the_held_keys(cx);
            });
        }));
    }

    pub fn site_gets(&mut self, bytes: &[u8], cx: &mut Context<Self>) {
        self.reader.site_gets(bytes);
        self.glide.stop();
        if self.reader.long_page().is_some() || self.reader.holds_keys() {
            self.patience_with_a_key = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(PATIENCE_WITH_A_KEY).await;
                let _ = this.update(cx, |this, cx| {
                    let key = this.reader.stop_waiting_for_an_answer();
                    this.send_for_the_reader(key, cx);
                    this.press_the_held_keys(cx);
                });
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
        if self.reader.holds_keys() {
            self.reader.hold(Some(key), bytes);
            return true;
        }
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

    pub fn last_page(&self) -> LastPage<'_> {
        self.reader.last_page()
    }

    pub fn can_go_to_the_end(&self) -> bool {
        self.reader.can_go_to_the_end()
    }

    pub fn go_to_the_end(&mut self, cx: &mut Context<Self>) {
        self.glide.stop();
        let key = self.reader.go_to_the_end();
        self.send_for_the_reader(key, cx);
        self.follow_page(cx);
    }

    pub fn stay_unless_the_key_to_the_end_was_sent(&mut self) {
        self.reader.stay_unless_the_key_to_the_end_was_sent();
    }

    pub fn article_number(&self) -> usize {
        self.reader.article_number()
    }

    pub fn article_title(&self) -> Option<&str> {
        self.reader
            .article()
            .and_then(|_| self.reader.header())
            .map(ArticleHeader::full_title)
    }

    pub fn waits_for_a_page(&self) -> bool {
        self.reader.waits_for_a_page()
    }

    pub fn hand_the_site_over(&mut self) -> Option<ArticleHeader> {
        self.has_handed_the_site_over = true;
        self.hovered_link = None;
        self.patience = None;
        self.patience_with_a_key = None;
        self.reader.stop_waiting();
        self.reader.header().cloned()
    }

    pub fn take_the_site_back(
        &mut self,
        unanswered_key: Option<&'static [u8]>,
        cx: &mut Context<Self>,
    ) {
        if !std::mem::take(&mut self.has_handed_the_site_over) {
            return;
        }
        let Some(unanswered_key) = unanswered_key else {
            self.follow_the_site(cx);
            return;
        };
        let page = self.model.clone();
        let key = self
            .reader
            .come_back_from_an_update(unanswered_key, page.read(cx));
        self.start_waiting(cx);
        self.open_links(cx);
        self.send_for_the_reader(key, cx);
        self.follow_page(cx);
    }

    fn surface<'a>(&'a self, cx: &'a App) -> Surface<'a> {
        Surface {
            page: self.shown_page(cx),
            long: self.reader.long_page().map(|(long, _)| long),
        }
    }

    fn follow_page(&mut self, cx: &mut Context<Self>) {
        self.hovered_link = None;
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
        self.hovered_link = None;
        self.reader = ArticleReader::default();
        self.has_handed_the_site_over = false;
        self.stop_zooming(cx);
        self.open_links(cx);
        self.glide.stop();
        self.patience = None;
        self.patience_with_a_key = None;
        self.text_input_is_busy = false;
        self.last_key_ignored_at = None;
        if self.composition.is_some() {
            self.set_composition(None, cx);
            self.reset_the_input_method(window, cx);
        }
        cx.notify();
    }

    pub(crate) fn reset_the_input_method(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.is_resetting_the_input_method = true;
        cx.on_next_frame(window, |_, window, cx| {
            cx.on_next_frame(window, |this, _, cx| {
                this.is_resetting_the_input_method = false;
                cx.notify();
            });
        });
    }

    pub fn ignores_typing(&self) -> bool {
        self.last_key_ignored_at.is_some()
    }

    pub fn ignore_typing(&mut self, cx: &mut Context<Self>) {
        self.last_key_ignored_at = Some(cx.background_executor().now());
        cx.notify();
    }

    pub fn listen_to_typing(&mut self, cx: &mut Context<Self>) {
        if self.last_key_ignored_at.take().is_some() {
            cx.notify();
        }
    }

    fn ignore_or_listen_again(&mut self, key: &str, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let has_paused = self
            .last_key_ignored_at
            .is_some_and(|last| now.duration_since(last) >= PAUSE_THAT_ENDS_TYPING);
        if key != ESCAPE {
            self.ignore_typing(cx);
        } else if has_paused {
            self.listen_to_typing(cx);
        }
    }

    fn accepts_text(&self) -> bool {
        !self.is_resetting_the_input_method && !self.is_zoomed() && !self.ignores_typing()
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

    fn page<'a>(&'a self, cx: &'a App) -> &'a ScreenModel {
        self.reader
            .page_kept_in_sight()
            .unwrap_or_else(|| self.model.read(cx))
    }

    pub fn shown_page<'a>(&'a self, cx: &'a App) -> Cow<'a, ScreenModel> {
        let page = self.page(cx);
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
                if event.keystroke.key == ESCAPE {
                    self.stop_zooming(cx);
                }
                return;
            }
            if self.ignores_typing() {
                self.ignore_or_listen_again(&event.keystroke.key, cx);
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
        if self.ignores_typing() {
            cx.stop_propagation();
            self.ignore_or_listen_again(&event.keystroke.key, cx);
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
            if self.reader.holds_keys() {
                self.reader.hold(None, &bytes);
            } else {
                self.send_bytes(bytes, cx);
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
        let cursor = self.page(cx).cursor();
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
            .store()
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
                grid.child(zoomed_picture(
                    zoomed.image.clone(),
                    self.height_above_the_grid,
                    cx.entity(),
                    window,
                ))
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
        self.accepts_text()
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
        if self.accepts_text()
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
        if !self.accepts_text() {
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
        let cursor = self.page(cx).cursor();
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
