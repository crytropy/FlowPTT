use crate::big5;

use std::collections::HashMap;
use std::io::{Read, Seek};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use bbs_net::recording::{Chunk, Recording};
use bbs_net::test_support::{RecordedPage, login_recording_path};
use big5::big5;
use flowptt::web_address::addresses_in_text;
use image::RgbaImage;

const BLACK: [u8; 4] = [0, 0, 0, 255];
const BRIGHT_MAGENTA: [u8; 4] = [255, 0, 255, 255];
const HALF_INTENSITY: u8 = 128;
const BACKGROUNDS_AFTER_BLACK: [[u8; 4]; 7] = [
    [0x80, 0, 0, 255],
    [0, 0x80, 0, 255],
    [0x80, 0x80, 0, 255],
    [0, 0, 0x80, 255],
    [0x80, 0, 0x80, 255],
    [0, 0x80, 0x80, 255],
    [0xc0, 0xc0, 0xc0, 255],
];
const ROWS_STARTING_WITH_TWO_WIDE_CHARACTERS_AND_A_BLANK: [u32; 5] = [11, 12, 13, 14, 16];

struct WindowSize {
    scale: &'static str,
    size: Option<&'static str>,
    cell_width: u32,
    line_height: u32,
}

const fn first_window(scale: &'static str, cell_width: u32, line_height: u32) -> WindowSize {
    WindowSize {
        scale,
        size: None,
        cell_width,
        line_height,
    }
}

const fn resized(
    size: &'static str,
    scale: &'static str,
    cell_width: u32,
    line_height: u32,
) -> WindowSize {
    WindowSize {
        scale,
        size: Some(size),
        cell_width,
        line_height,
    }
}

const WINDOWS: [WindowSize; 7] = [
    first_window("1", 12, 27),
    first_window("1.25", 15, 33),
    first_window("1.5", 18, 41),
    first_window("2", 24, 53),
    resized("640x400", "1", 6, 14),
    resized("1003x1400", "1.25", 12, 27),
    resized("1601x903", "1.5", 16, 36),
];
const TINY_WINDOW: WindowSize = resized("240x160", "1", 2, 5);

struct Screenshot {
    request_name: String,
    image: Arc<RgbaImage>,
    cell_width: u32,
    line_height: u32,
}

impl Screenshot {
    fn columns(&self, cells: Range<u32>) -> Range<u32> {
        let left = (self.image.width() - 80 * self.cell_width) / 2;
        left + cells.start * self.cell_width..left + cells.end * self.cell_width
    }

    fn lines(&self, rows: Range<u32>) -> Range<u32> {
        let top = (self.image.height() - 24 * self.line_height) / 2;
        top + rows.start * self.line_height..top + rows.end * self.line_height
    }

    fn pixels(&self, row: u32, column: u32) -> impl Iterator<Item = [u8; 4]> {
        let columns = self.columns(column..column + 1);
        self.lines(row..row + 1)
            .flat_map(move |y| columns.clone().map(move |x| self.image.get_pixel(x, y).0))
    }

    fn has_ink(&self, row: u32, cells: Range<u32>) -> bool {
        self.lines(row..row + 1).any(|y| {
            self.columns(cells.clone())
                .any(|x| self.image.get_pixel(x, y).0 != BLACK)
        })
    }
}

const LONG_ENOUGH_TO_DRAW: Duration = Duration::from_secs(60);

fn screenshot_command(arguments: &[&str]) -> Output {
    let mut stderr_file = tempfile::tempfile().unwrap();
    let mut program = Command::new(env!("CARGO_BIN_EXE_ptt-screenshot"))
        .args(arguments)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(stderr_file.try_clone().unwrap())
        .spawn()
        .unwrap();
    let started = Instant::now();
    let mut ended = program.try_wait().unwrap();
    while ended.is_none() && started.elapsed() < LONG_ENOUGH_TO_DRAW {
        std::thread::sleep(Duration::from_millis(10));
        ended = program.try_wait().unwrap();
    }
    let killed = ended.is_none().then(|| program.kill());
    let mut stderr = Vec::new();
    stderr_file.rewind().unwrap();
    stderr_file.read_to_end(&mut stderr).unwrap();
    let Some(status) = ended else {
        panic!(
            "ptt-screenshot {arguments:?} was still running after {LONG_ENOUGH_TO_DRAW:?}, \
             kill: {killed:?}, stderr: {}",
            String::from_utf8_lossy(&stderr)
        );
    };
    Output {
        status,
        stdout: Vec::new(),
        stderr,
    }
}

fn fake_page_in_every_window() -> Vec<Screenshot> {
    in_every_window(&[])
}

fn in_every_window(page: &[&str]) -> Vec<Screenshot> {
    std::thread::scope(|scope| {
        WINDOWS
            .each_ref()
            .map(|window| scope.spawn(move || take_screenshot(window, page)))
            .map(|drawing| drawing.join().unwrap())
            .into()
    })
}

fn file_for_the_test(name: &str, content: &str) -> String {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    if std::fs::read_to_string(&path).ok().as_deref() != Some(content) {
        std::fs::write(&path, content).unwrap();
    }
    path.to_str().unwrap().to_owned()
}

fn take_screenshot(window: &WindowSize, page: &[&str]) -> Screenshot {
    let mut request = [page, &["--scale", window.scale]].concat();
    if let Some(size) = window.size {
        request.extend(["--size", size]);
    }
    Screenshot {
        request_name: name_of(&request),
        image: drawn_once(&request),
        cell_width: window.cell_width,
        line_height: window.line_height,
    }
}

fn name_of(request: &[&str]) -> String {
    let words: Vec<_> = request
        .iter()
        .map(|argument| Path::new(argument).file_name().unwrap().to_str().unwrap())
        .map(|argument| argument.trim_start_matches('-'))
        .collect();
    words.join("-")
}

type PictureSlot = Arc<OnceLock<Arc<RgbaImage>>>;

fn drawn_once(request: &[&str]) -> Arc<RgbaImage> {
    static PICTURES: LazyLock<Mutex<HashMap<Vec<String>, PictureSlot>>> =
        LazyLock::new(Mutex::default);
    let key = request.iter().copied().map(str::to_owned).collect();
    let picture = PICTURES.lock().unwrap().entry(key).or_default().clone();
    picture.get_or_init(|| Arc::new(draw(request))).clone()
}

fn empty_folder_for_one_drawing() -> PathBuf {
    static DRAWINGS: AtomicUsize = AtomicUsize::new(0);
    let number = DRAWINGS.fetch_add(1, Ordering::Relaxed);
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("screenshot-{number}"));
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn draw(request: &[&str]) -> RgbaImage {
    let path = empty_folder_for_one_drawing().join(format!("{}.png", name_of(request)));
    let output = screenshot_command(&[request, &[path.to_str().unwrap()]].concat());
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    image::open(&path).unwrap().into_rgba8()
}

#[test]
fn the_png_is_as_large_as_the_window() {
    let sizes: Vec<_> = fake_page_in_every_window()
        .iter()
        .map(|page| page.image.dimensions())
        .collect();
    assert_eq!(
        sizes,
        [
            (960, 720),
            (1200, 900),
            (1440, 1080),
            (1920, 1440),
            (640, 400),
            (1003, 1400),
            (1601, 903),
        ]
    );
}

#[test]
fn a_png_with_the_title_bar_is_as_large_as_the_whole_first_window() {
    let sizes: Vec<_> = WINDOWS
        .iter()
        .filter(|window| window.size.is_none())
        .map(|window| take_screenshot(window, &["--title-bar"]))
        .map(|page| page.image.dimensions())
        .collect();
    assert_eq!(sizes, [(960, 752), (1200, 940), (1440, 1128), (1920, 1504)]);
}

type Table = (u32, &'static [u32], &'static [u32]);

const TABLES: [Table; 6] = [
    (0, &[0, 4, 8], &[5, 7, 9]),
    (14, &[0, 4, 8], &[5, 7, 9]),
    (28, &[0, 4, 8], &[5, 7, 9]),
    (42, &[0, 4, 8], &[5, 7, 9]),
    (56, &[0, 8], &[5, 9]),
    (70, &[0, 4, 8], &[5, 7, 9]),
];
const TABLE_WITH_SINGLE_LINES: Table = TABLES[0];

#[track_caller]
fn assert_border_lines_continue(page: &Screenshot, tables: &[Table]) {
    let inked = |x: u32, y: u32| page.image.get_pixel(x, y).0[1] >= HALF_INTENSITY;
    for (first, vertical_borders, horizontal_borders) in tables.iter().copied() {
        for border in vertical_borders {
            for row in 6..10 {
                let columns = page.columns(first + border..first + border + 2);
                let below = page.lines(row..row + 1).start;
                let ink_at = |y| -> Vec<u32> { columns.clone().filter(|x| inked(*x, y)).collect() };
                assert!(!ink_at(below).is_empty());
                assert_eq!(
                    ink_at(below - 1),
                    ink_at(below),
                    "above row {row}, column {}, {}",
                    first + border,
                    page.request_name
                );
            }
        }
        for row in horizontal_borders {
            for column in (first + 2..first + 10).step_by(2) {
                let lines = page.lines(*row..row + 1);
                let right = page.columns(column..column + 1).start;
                let ink_at = |x| -> Vec<u32> { lines.clone().filter(|y| inked(x, *y)).collect() };
                assert!(!ink_at(right).is_empty());
                assert_eq!(
                    ink_at(right - 1),
                    ink_at(right),
                    "left of column {column}, row {row}, {}",
                    page.request_name
                );
            }
        }
    }
}

#[test]
fn border_lines_continue_across_every_cell_boundary() {
    for page in fake_page_in_every_window() {
        assert_border_lines_continue(&page, &TABLES);
    }
}

#[test]
fn single_border_lines_continue_even_when_the_window_is_tiny() {
    let page = take_screenshot(&TINY_WINDOW, &[]);
    assert_border_lines_continue(&page, &[TABLE_WITH_SINGLE_LINES]);
}

#[test]
fn shades_are_painted_in_their_share_of_the_color() {
    for page in fake_page_in_every_window() {
        for (cells, share) in [(51..53, 64), (53..55, 128), (55..57, 191), (57..59, 255)] {
            for column in cells {
                let expected = std::iter::repeat([share, 0, share, 255]);
                assert!(
                    look_the_same(page.pixels(19, column), expected),
                    "column {column} in {}",
                    page.request_name
                );
            }
        }
    }
}

#[test]
fn triangles_and_diagonals_are_painted() {
    for page in fake_page_in_every_window() {
        let (columns, lines) = (page.columns(4..6), page.lines(18..19));
        let outside = page.image.get_pixel(columns.start, lines.start).0;
        let inside = page.image.get_pixel(columns.end - 1, lines.end - 1).0;
        assert_eq!(
            (outside, inside),
            (BLACK, BRIGHT_MAGENTA),
            "{}",
            page.request_name
        );
        for column in 59..63 {
            assert!(
                page.has_ink(7, column..column + 1),
                "no diagonal in column {column} in {}",
                page.request_name
            );
        }
    }
}

#[test]
fn colored_cells_start_and_end_exactly_on_the_grid() {
    for page in fake_page_in_every_window() {
        let y = page.lines(12..13).end - 1;
        for (index, color) in (1..).zip(BACKGROUNDS_AFTER_BLACK) {
            let first = 5 + index * 4;
            for x in page.columns(first..first + 4) {
                assert_eq!(
                    page.image.get_pixel(x, y).0,
                    color,
                    "x {x} in {}",
                    page.request_name
                );
            }
        }
    }
}

#[test]
fn a_full_width_character_leaves_the_blank_cell_after_it_empty() {
    for page in fake_page_in_every_window() {
        for row in ROWS_STARTING_WITH_TWO_WIDE_CHARACTERS_AND_A_BLANK {
            assert!(page.has_ink(row, 2..3), "left half in row {row}");
            assert!(page.has_ink(row, 3..4), "right half in row {row}");
            assert!(
                !page.has_ink(row, 4..5),
                "ink spills into the blank cell of row {row} in {}",
                page.request_name
            );
        }
    }
}

#[test]
fn a_full_width_character_and_the_letter_after_it_fill_their_own_cells() {
    for page in fake_page_in_every_window() {
        for first in (9..69).step_by(4) {
            assert!(page.has_ink(11, first..first + 1), "left half at {first}");
            assert!(
                page.has_ink(11, first + 1..first + 2),
                "right half at {first}"
            );
            assert!(page.has_ink(11, first + 2..first + 3), "letter at {first}");
            assert!(
                !page.has_ink(11, first + 3..first + 4),
                "ink spills into column {} in {}",
                first + 3,
                page.request_name
            );
        }
    }
}

#[test]
fn characters_next_to_each_other_look_the_same_as_alone() {
    let together = "-> != == <=";
    let mut bytes = together.as_bytes().to_vec();
    for (index, character) in together.chars().enumerate() {
        let (row, column) = (index + 2, index + 1);
        bytes.extend(format!("\x1b[{row};{column}H{character}").bytes());
    }
    bytes.extend(b"\x1b[24;80H");
    let recording = Recording {
        chunks: vec![Chunk {
            at: Duration::ZERO,
            bytes,
        }],
    };
    let path = file_for_the_test("side-by-side.rec", &recording.to_text());
    let window = resized("960x720", "1", 12, 27);
    let page = take_screenshot(&window, &["--replay", &path]);
    for (column, character) in (0..).zip(together.chars()) {
        assert_eq!(page.has_ink(0, column..column + 1), character != ' ');
        assert!(
            page.pixels(0, column).eq(page.pixels(column + 1, column)),
            "{character:?} in column {column}"
        );
    }
}

const ROUNDING: u8 = 1;

#[derive(Clone, Copy)]
struct SnapshotCell {
    character: char,
    foreground: [u8; 4],
    background: [u8; 4],
}

const UNDER_A_LINK: SnapshotCell = SnapshotCell {
    character: '_',
    foreground: [0x34, 0x65, 0xa4, 255],
    background: [0x34, 0x65, 0xa4, 255],
};

fn columns_of_links(text: &str) -> Vec<Range<usize>> {
    let column = |at: usize| text[..at].chars().count();
    addresses_in_text(text)
        .into_iter()
        .map(|link| column(link.start)..column(link.end))
        .collect()
}

impl SnapshotCell {
    fn stray_pixel(
        &self,
        pixels: impl Iterator<Item = [u8; 4]>,
        width: u32,
        is_a_link: bool,
    ) -> Option<[u8; 4]> {
        let pixels: Vec<_> = pixels.collect();
        let line = if is_a_link { width as usize } else { 0 };
        let (above, line) = pixels.split_at(pixels.len() - line);
        let stray = above.iter().find(|pixel| !self.allows(**pixel));
        stray
            .or(line.iter().find(|pixel| !UNDER_A_LINK.allows(**pixel)))
            .copied()
    }

    fn allows(&self, pixel: [u8; 4]) -> bool {
        if self.character == ' ' {
            return pixel == self.background;
        }
        pixel
            .into_iter()
            .zip(self.foreground.into_iter().zip(self.background))
            .all(|(channel, (one, other))| {
                let darkest = one.min(other).saturating_sub(ROUNDING);
                let brightest = one.max(other).saturating_add(ROUNDING);
                (darkest..=brightest).contains(&channel)
            })
    }
}

fn pcman_color(letter: char, bold: bool) -> [u8; 4] {
    let [red, green, blue] = match if bold {
        letter.to_ascii_uppercase()
    } else {
        letter
    } {
        'k' => [0, 0, 0],
        'r' => [0x80, 0, 0],
        'g' => [0, 0x80, 0],
        'y' => [0x80, 0x80, 0],
        'b' => [0, 0, 0x80],
        'm' => [0x80, 0, 0x80],
        'c' => [0, 0x80, 0x80],
        'w' => [0xc0, 0xc0, 0xc0],
        'K' => [0x80, 0x80, 0x80],
        'R' => [0xff, 0, 0],
        'G' => [0, 0xff, 0],
        'Y' => [0xff, 0xff, 0],
        'B' => [0, 0, 0xff],
        'M' => [0xff, 0, 0xff],
        'C' => [0, 0xff, 0xff],
        'W' => [0xff, 0xff, 0xff],
        other => panic!("{other:?} is not a color letter"),
    };
    [red, green, blue, 255]
}

fn snapshot_cells(page: RecordedPage) -> Vec<Vec<SnapshotCell>> {
    let snapshot = page.snapshot();
    let layer = |row: usize, name: &str| {
        let content = snapshot
            .lines()
            .find_map(|line| line.strip_prefix(&format!("{row:02} {name:<7} |")))?;
        Some(
            content
                .strip_suffix('|')
                .unwrap()
                .chars()
                .collect::<Vec<_>>(),
        )
    };
    (0..24)
        .map(|row| {
            let text: Vec<char> = layer(row, "text")
                .unwrap_or_default()
                .into_iter()
                .flat_map(|character| vec![character; if character.is_ascii() { 1 } else { 2 }])
                .collect();
            let [foreground, background, bold, reverse] =
                ["fg", "bg", "bold", "reverse"].map(|name| layer(row, name).unwrap_or_default());
            (0..80)
                .map(|column| {
                    let letter = |layer: &[char], unset| *layer.get(column).unwrap_or(&unset);
                    let is_bold = letter(&bold, '.') == 'x';
                    let written = SnapshotCell {
                        character: letter(&text, ' '),
                        foreground: pcman_color(letter(&foreground, 'w'), is_bold),
                        background: pcman_color(letter(&background, 'k'), false),
                    };
                    if letter(&reverse, '.') == 'x' {
                        SnapshotCell {
                            foreground: written.background,
                            background: written.foreground,
                            ..written
                        }
                    } else {
                        written
                    }
                })
                .collect()
        })
        .collect()
}

fn snapshot_cursor(page: RecordedPage) -> (u32, u32) {
    let snapshot = page.snapshot();
    let (row, column) = snapshot
        .lines()
        .find_map(|line| line.strip_prefix("cursor ")?.split_once(','))
        .unwrap();
    (row.parse().unwrap(), column.parse().unwrap())
}

fn replaying(page: RecordedPage) -> [String; 4] {
    let recording = login_recording_path().to_str().unwrap().to_owned();
    let millis = page.at.as_millis().to_string();
    ["--replay".into(), recording, "--at".into(), millis]
}

fn recorded_page_in_every_window(page: RecordedPage) -> Vec<Screenshot> {
    in_every_window(&replaying(page).each_ref().map(String::as_str))
}

#[track_caller]
fn assert_every_cell_shows_only_the_colors_in_its_snapshot(recorded: RecordedPage) {
    let name = recorded.name;
    let cells = snapshot_cells(recorded);
    let (cursor_row, cursor_column) = snapshot_cursor(recorded);
    let links: Vec<_> = cells
        .iter()
        .map(|row| columns_of_links(&row.iter().map(|cell| cell.character).collect::<String>()))
        .collect();
    let mut wrong = Vec::new();
    for page in recorded_page_in_every_window(recorded) {
        for (row, column) in (0..24).flat_map(|row| (0..80).map(move |column| (row, column))) {
            if row == cursor_row && u32::abs_diff(column, cursor_column) <= 1 {
                continue;
            }
            let cell = cells[row as usize][column as usize];
            let is_a_link = links[row as usize]
                .iter()
                .any(|link| link.contains(&(column as usize)));
            let pixels = page.pixels(row, column);
            let width = page.columns(column..column + 1).len() as u32;
            if let Some(stray) = cell.stray_pixel(pixels, width, is_a_link) {
                wrong.push(format!(
                    "{}, row {row}, column {column}: {:?} has {stray:?}, not {:?} on {:?}",
                    page.request_name, cell.character, cell.foreground, cell.background
                ));
            }
        }
    }
    assert!(wrong.is_empty(), "{name}:\n{}", wrong.join("\n"));
}

#[test]
fn the_replayed_login_page_has_the_colors_in_its_snapshot() {
    assert_every_cell_shows_only_the_colors_in_its_snapshot(RecordedPage::LOGIN);
}

#[test]
fn the_replayed_board_list_has_the_colors_in_its_snapshot() {
    assert_every_cell_shows_only_the_colors_in_its_snapshot(RecordedPage::BOARD_LIST);
}

#[test]
fn the_replayed_pages_with_two_colored_characters_have_the_colors_in_their_snapshots() {
    assert_every_cell_shows_only_the_colors_in_its_snapshot(RecordedPage::MAIN_MENU);
    assert_every_cell_shows_only_the_colors_in_its_snapshot(RecordedPage::GOSSIPING_ENTRY_ART);
    assert_every_cell_shows_only_the_colors_in_its_snapshot(RecordedPage::C_CHAT_ENTRY_ART);
}

#[test]
fn both_halves_of_a_replayed_two_colored_chinese_character_have_ink() {
    let cells = snapshot_cells(RecordedPage::MAIN_MENU);
    let two_colored: Vec<(u32, u32)> = (0..24)
        .flat_map(|row| (0..79).map(move |column| (row, column)))
        .filter(|(row, column)| {
            let [left, right] = [0, 1].map(|half| cells[*row as usize][(column + half) as usize]);
            ('\u{4e00}'..='\u{9fff}').contains(&left.character)
                && left.character == right.character
                && left.foreground != right.foreground
        })
        .collect();
    let characters: String = two_colored
        .iter()
        .map(|(row, column)| cells[*row as usize][*column as usize].character)
        .collect();
    assert_eq!(characters, "寂寞");
    for page in recorded_page_in_every_window(RecordedPage::MAIN_MENU) {
        for (row, column) in &two_colored {
            assert!(page.has_ink(*row, *column..column + 1), "left half");
            assert!(page.has_ink(*row, column + 1..column + 2), "right half");
        }
    }
}

const WHITE: [u8; 4] = [255, 255, 255, 255];
const CURSOR_ON_THE_RIGHT_HALF_OF_A_CIRCLE: (u32, Range<u32>) = (3, 0..2);

#[test]
fn the_cursor_is_a_line_under_the_whole_character_it_is_on() {
    let (row, cells) = CURSOR_ON_THE_RIGHT_HALF_OF_A_CIRCLE;
    assert_eq!(snapshot_cursor(RecordedPage::BOARD_LIST), (3, 1));
    for page in recorded_page_in_every_window(RecordedPage::BOARD_LIST) {
        let bottom = page.lines(row..row + 1).end - 1;
        let white: Vec<u32> = (0..page.image.width())
            .filter(|x| page.image.get_pixel(*x, bottom).0 == WHITE)
            .collect();
        let expected: Vec<u32> = page.columns(cells.clone()).collect();
        assert_eq!(white, expected, "{}", page.request_name);
    }
}

const BLINKING_CELLS_OF_THE_MAIN_MENU: [(u32, Range<u32>); 4] =
    [(7, 52..54), (8, 15..17), (9, 16..18), (9, 46..48)];

fn look_the_same(one: impl Iterator<Item = [u8; 4]>, other: impl Iterator<Item = [u8; 4]>) -> bool {
    one.flatten()
        .zip(other.flatten())
        .all(|(one, other)| one.abs_diff(other) <= ROUNDING)
}

fn scrolled_article(rows: &str) -> Vec<Screenshot> {
    let recording = login_recording_path().to_str().unwrap().to_owned();
    in_every_window(&[
        "--replay", &recording, "--from", "28861", "--at", "30025", "--scroll", rows,
    ])
}

#[test]
fn a_long_page_scrolls_under_a_status_row_that_stays() {
    for (still, half) in scrolled_article("-11")
        .iter()
        .zip(scrolled_article("-11.5"))
    {
        let half_a_row = still.line_height.div_ceil(2);
        let top = still.lines(0..1).start;
        let status = still.lines(23..24);
        let row = |page: &Screenshot, y: u32| -> Vec<[u8; 4]> {
            still
                .columns(0..80)
                .map(|x| page.image.get_pixel(x, y).0)
                .collect()
        };
        for y in status.clone() {
            assert_eq!(row(still, y), row(&half, y), "{}", half.request_name);
        }
        let middle_of_a_row = still.lines(5..6).start + still.line_height / 2;
        assert!(
            look_the_same(
                row(still, middle_of_a_row).into_iter(),
                row(&half, middle_of_a_row + half_a_row).into_iter()
            ) || look_the_same(
                row(still, middle_of_a_row).into_iter(),
                row(&half, middle_of_a_row + still.line_height / 2).into_iter()
            ),
            "{}",
            half.request_name
        );
        assert!(
            row(&half, top - 1).iter().all(|pixel| *pixel == BLACK),
            "{}",
            half.request_name
        );
    }
}

#[test]
fn only_the_cursor_and_blinking_text_go_away() {
    let replay = replaying(RecordedPage::MAIN_MENU);
    let shown: Vec<&str> = replay.iter().map(String::as_str).collect();
    let hidden = [&shown[..], &["--blinked-out"]].concat();
    let cells = snapshot_cells(RecordedPage::MAIN_MENU);
    let (cursor_row, cursor_column) = snapshot_cursor(RecordedPage::MAIN_MENU);
    let pairs = in_every_window(&shown)
        .into_iter()
        .zip(in_every_window(&hidden));
    for (shown, hidden) in pairs {
        let mut changed: Vec<(u32, u32)> = (0..24)
            .flat_map(|row| (0..80).map(move |column| (row, column)))
            .filter(|(row, column)| {
                !look_the_same(shown.pixels(*row, *column), hidden.pixels(*row, *column))
            })
            .collect();
        for (row, columns) in BLINKING_CELLS_OF_THE_MAIN_MENU {
            for column in columns.clone() {
                let background = cells[row as usize][column as usize].background;
                assert!(
                    hidden.pixels(row, column).all(|pixel| pixel == background),
                    "row {row}, column {column} in {}",
                    hidden.request_name
                );
            }
            let before = changed.len();
            changed.retain(|cell| cell.0 != row || !columns.contains(&cell.1));
            assert!(
                changed.len() < before,
                "row {row} in {}",
                shown.request_name
            );
        }
        let cursor = [(cursor_row, cursor_column - 1), (cursor_row, cursor_column)];
        assert_eq!(changed, cursor, "{}", shown.request_name);
    }
}

#[test]
fn every_selected_cell_and_no_other_looks_different() {
    let plain = fake_page_in_every_window();
    let selected = in_every_window(&["--select", "11,66-14,5"]);
    for (plain, selected) in plain.into_iter().zip(selected) {
        for (row, column) in (0..24).flat_map(|row| (0..80).map(move |column| (row, column))) {
            let is_selected = match row {
                11 => column >= 65,
                12 | 13 => true,
                14 => column <= 6,
                _ => false,
            };
            let mut pixels = plain
                .pixels(row, column)
                .zip(selected.pixels(row, column))
                .map(|(before, after)| before != after);
            let as_expected = if is_selected {
                pixels.all(|differs| differs)
            } else {
                !pixels.any(|differs| differs)
            };
            assert!(
                as_expected,
                "row {row}, column {column} in {}",
                selected.request_name
            );
        }
    }
}

#[test]
fn a_recording_that_cannot_be_read_is_named_in_the_error() {
    let output = screenshot_command(&["--replay", "no-such.rec", "out.png"]);
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("no-such.rec"));
}

#[test]
fn a_bad_request_prints_the_usage_and_fails() {
    let recording = login_recording_path();
    for arguments in [
        &[][..],
        &["--scale", "big", "out.png"],
        &["--unknown"],
        &["--size", "640", "out.png"],
        &["--size", "0x400", "out.png"],
        &["--size", "640x9999", "out.png"],
        &["--at", "5316", "out.png"],
        &["--select", "1,2", "out.png"],
        &["--select", "1,2-24,0", "out.png"],
        &["--select", "1,80-2,0", "out.png"],
        &[
            "--replay",
            recording.to_str().unwrap(),
            "--at",
            "later",
            "out.png",
        ],
    ] {
        let output = screenshot_command(arguments);
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("usage:"));
    }
}

#[test]
fn the_grid_is_drawn_with_the_chosen_palette_and_font_size() {
    const CAMPBELL_BLACK: [u8; 4] = [0x0c, 0x0c, 0x0c, 255];
    const CAMPBELL_BLUE: [u8; 4] = [0, 0x37, 0xda, 255];
    const CAMPBELL_GREEN: [u8; 4] = [0x13, 0xa1, 0x0e, 255];
    const CAMPBELL_BRIGHT_MAGENTA: [u8; 4] = [0xb4, 0, 0x9e, 255];
    let settings = file_for_the_test(
        "chosen-look.toml",
        "palette = \"campbell\"\n[font]\nsize = 16\n",
    );
    let window = resized("960x720", "1", 8, 18);
    let page = take_screenshot(&window, &["--settings", &settings]);
    let (left, top) = (page.columns(0..1).start, page.lines(0..1).start);
    assert_eq!((left, top), (160, 144));
    assert_eq!(page.image.get_pixel(left - 1, top).0, CAMPBELL_BLACK);
    assert_eq!(page.image.get_pixel(left, top - 1).0, CAMPBELL_BLACK);
    assert_eq!(page.image.get_pixel(left, top).0, CAMPBELL_BLUE);

    let green_text = SnapshotCell {
        character: '字',
        foreground: CAMPBELL_GREEN,
        background: CAMPBELL_BLACK,
    };
    assert!(page.pixels(11, 13).any(|pixel| pixel != CAMPBELL_BLACK));
    assert!(page.pixels(11, 13).all(|pixel| green_text.allows(pixel)));
    let mut block = page.pixels(20, 16);
    assert!(block.all(|pixel| pixel == CAMPBELL_BRIGHT_MAGENTA));
    let cursor = (page.columns(79..80).start, page.lines(23..24).end - 1);
    assert_eq!(page.image.get_pixel(cursor.0, cursor.1).0, CAMPBELL_BLACK);
}

fn fake_page_in_font(family: &str) -> Screenshot {
    let settings = file_for_the_test(
        &format!("font-{}.toml", family.replace(' ', "-")),
        &format!("[font]\nfamily = \"{family}\"\n"),
    );
    let window = resized("960x720", "1", 12, 27);
    take_screenshot(&window, &["--settings", &settings])
}

#[test]
fn a_chosen_font_is_drawn_in_the_same_cells() {
    let (row, letter, blank_after_it) = (11, 11, 12);
    let bundled = fake_page_in_font("Sarasa Mono TC");
    let chosen = fake_page_in_font("Arial");
    assert!(chosen.has_ink(row, letter..letter + 1));
    assert!(!chosen.pixels(row, letter).eq(bundled.pixels(row, letter)));
    assert!(!chosen.has_ink(row, blank_after_it..blank_after_it + 1));
    for column in 0..10 {
        assert!(
            chosen.pixels(5, column).eq(bundled.pixels(5, column)),
            "border in column {column}"
        );
    }
}

#[test]
fn a_font_that_is_not_installed_is_replaced_by_the_bundled_one() {
    let bundled = fake_page_in_font("Sarasa Mono TC");
    let missing = fake_page_in_font("No Such Font");
    assert!(bundled.image == missing.image);
}

#[test]
fn the_settings_page_covers_the_middle_of_the_grid() {
    let window = resized("960x720", "1", 12, 27);
    let closed = take_screenshot(&window, &[]);
    let open = take_screenshot(&window, &["--settings-page"]);
    let differs = |x, y| closed.image.get_pixel(x, y) != open.image.get_pixel(x, y);
    let changed = (200..760)
        .flat_map(|x| (150..550).map(move |y| (x, y)))
        .filter(|(x, y)| differs(*x, *y))
        .count();
    assert!(changed > 20_000, "only {changed} pixels changed");
}

#[test]
fn the_preview_on_the_settings_page_has_the_colors_of_the_chosen_palette() {
    let palettes: [(&str, [u8; 4], [u8; 4]); 3] = [
        ("pcman", [0, 0, 0x80, 255], [0, 0xff, 0xff, 255]),
        ("vga", [0, 0, 0xaa, 255], [0x55, 0xff, 0xff, 255]),
        ("campbell", [0, 0x37, 0xda, 255], [0x61, 0xd6, 0xd6, 255]),
    ];
    let window = resized("960x720", "1", 12, 27);
    for (name, title, link) in palettes {
        let settings = file_for_the_test(
            &format!("preview-{name}.toml"),
            &format!("palette = \"{name}\"\n"),
        );
        let page = take_screenshot(&window, &["--settings", &settings, "--settings-page"]);
        let pixels_of = |color: [u8; 4]| {
            (310..810)
                .flat_map(|x| (140..225).map(move |y| (x, y)))
                .filter(|(x, y)| page.image.get_pixel(*x, *y).0 == color)
                .count()
        };
        assert!(pixels_of(title) > 5_000, "title in {name}");
        assert!(pixels_of(link) > 100, "link in {name}");
    }
}

const LIVE_ROWS: [&str; 7] = [
    "\x1b[1;37m推 \x1b[33msomebody\x1b[m\x1b[33m: 石頭 總之先自拍\x1b[m\x1b[68G12/30 16:36",
    "\x1b[1;31m噓 \x1b[33manotherone\x1b[m\x1b[33m: 這段很長的推文會照視窗的寬度折成好幾列★α\x1b[m\x1b[68G12/30 16:37",
    "\x1b[1;31m→ \x1b[33msomebody\x1b[m\x1b[33m: 看 https://a.example/watch?v=1234567890 這個\x1b[m\x1b[68G12/30 16:38",
    "\x1b[32m※ 編輯: author (192.0.2.33 臺灣), 12/30/2026 16:39:00\x1b[m",
    "作者插在推文中間的字",
    "\x1b[1;37m推 \x1b[33mab\x1b[m\x1b[33m: 中\x1b[m\x1b[68G12/30 16:40",
    "\x1b[1;37m推 \x1b[33msomebody\x1b[m\x1b[33m: 最後一則\x1b[m\x1b[68G12/30 16:41",
];

fn live_page() -> String {
    let recording = Recording {
        chunks: vec![live_chunk(0, &LIVE_ROWS)],
    };
    file_for_the_test("live-thread.rec", &recording.to_text())
}

fn live_chunk(at: u64, rows: &[&str]) -> Chunk {
    let mut page = "\x1b[H\x1b[2J".to_owned();
    for (index, row) in rows.iter().enumerate() {
        page += &format!("\x1b[{};1H{row}", index + 1);
    }
    page += &format!(
        "\x1b[24;1H  瀏覽 第 9/9 頁 (100%)  目前顯示: 第 201~{} 行\x1b[24;80H",
        200 + rows.len()
    );
    Chunk {
        at: Duration::from_millis(at),
        bytes: big5(&page),
    }
}

type ColorsFrom<'a> = &'a [(u32, [u8; 4])];

const LIVE_COLUMNS: u32 = 30;
const LIVE_WINDOWS: [WindowSize; 4] = [
    resized("240x360", "1", 8, 18),
    resized("300x460", "1.25", 10, 23),
    resized("360x540", "1.5", 12, 27),
    resized("480x720", "2", 16, 36),
];

#[test]
fn comments_are_folded_at_the_width_of_the_window_in_their_own_colors() {
    let recording = live_page();
    let [white, red, name, text, dim] =
        ['W', 'R', 'Y', 'y', 'K'].map(|letter| pcman_color(letter, false));
    let rows: [(ColorsFrom, &str); 10] = [
        (
            &[(0, white), (3, name), (13, text)],
            "推 somebody: 石頭 總之先自拍",
        ),
        (
            &[(0, red), (3, name), (15, text)],
            "噓 anotherone: 這段很長的推文",
        ),
        (&[(0, text)], "會照視窗的寬度折成好幾列★α"),
        (
            &[(0, red), (3, name), (13, text)],
            "→ somebody: 看 https://a.exam",
        ),
        (&[(0, text)], "ple/watch?v=1234567890 這個"),
        (&[(0, dim)], "※ 編輯: author (192.0.2.33 臺"),
        (&[(0, dim)], "灣), 12/30/2026 16:39:00"),
        (&[(0, dim)], "作者插在推文中間的字"),
        (&[(0, white), (3, name), (7, text)], "推 ab: 中"),
        (
            &[(0, white), (3, name), (13, text)],
            "推 somebody: 最後一則",
        ),
    ];
    for window in LIVE_WINDOWS {
        let page = take_screenshot(&window, &["--live", "--replay", &recording]);
        let (width, height) = (window.cell_width, window.line_height);
        let above = page.image.height() - rows.len() as u32 * height;
        assert!(
            (0..above)
                .flat_map(|y| (0..page.image.width()).map(move |x| (x, y)))
                .all(|(x, y)| page.image.get_pixel(x, y).0 == BLACK),
            "something is above the comments in {}",
            page.request_name
        );
        let pixels = |row: u32, columns: Range<u32>| {
            let image = &page.image;
            (above + row * height..above + (row + 1) * height).flat_map(move |y| {
                (columns.start * width..columns.end * width).map(move |x| image.get_pixel(x, y).0)
            })
        };
        for (row, (colors, text)) in (0..).zip(rows) {
            let mut column = 0;
            for character in text.chars() {
                let end = column + if character.is_ascii() { 1 } else { 2 };
                let (_, foreground) = *colors.iter().rfind(|(first, _)| *first <= column).unwrap();
                let cell = SnapshotCell {
                    character: '字',
                    foreground,
                    background: BLACK,
                };
                let place = format!("{character:?} of {text:?} in {}", page.request_name);
                let is_a_link = match row {
                    3 => column >= 16,
                    4 => column < 22,
                    _ => false,
                };
                let line = (end - column) * width;
                assert_eq!(
                    cell.stray_pixel(pixels(row, column..end), line, is_a_link),
                    None,
                    "{place} has another color than {foreground:?}"
                );
                assert_eq!(
                    pixels(row, column..end).any(|pixel| pixel != BLACK),
                    character != ' ',
                    "{place}"
                );
                column = end;
            }
            assert!(
                pixels(row, column..LIVE_COLUMNS).all(|pixel| pixel == BLACK),
                "something follows {text:?} in {}",
                page.request_name
            );
        }
    }
}

#[test]
fn new_comments_below_are_told_over_the_ones_being_read() {
    let after = [&LIVE_ROWS[..], &LIVE_ROWS[5..], &LIVE_ROWS[5..6]].concat();
    let chunks = [live_chunk(0, &LIVE_ROWS), live_chunk(1000, &after)];
    let recording = |name, chunks: &[Chunk]| {
        let recording = Recording {
            chunks: chunks.to_vec(),
        };
        file_for_the_test(name, &recording.to_text())
    };
    let before = recording("live-before.rec", &chunks[..1]);
    let updated = recording("live-updated.rec", &chunks);
    for window in [
        resized("240x144", "1", 8, 18),
        resized("300x184", "1.25", 10, 23),
        resized("360x216", "1.5", 12, 27),
        resized("480x288", "2", 16, 36),
    ] {
        let picture = |recording: &str| {
            let options = ["--live", "--scroll", "-3", "--from", "0", "--replay"];
            take_screenshot(&window, &[&options[..], &[recording]].concat())
        };
        let (before, updated) = (picture(&before), picture(&updated));
        let scrollbar_margin = (8.0 * window.scale.parse::<f32>().unwrap()).ceil() as u32;
        let changed = |rows: Range<u32>| {
            let height = window.line_height;
            (rows.start * height..rows.end * height)
                .flat_map(|y| {
                    (0..before.image.width().saturating_sub(scrollbar_margin)).map(move |x| (x, y))
                })
                .filter(|(x, y)| before.image.get_pixel(*x, *y) != updated.image.get_pixel(*x, *y))
                .count()
        };
        let name = &updated.request_name;
        assert_eq!(changed(0..5), 0, "the comments being read moved in {name}");
        assert!(changed(5..8) > 500, "no notice in {name}");
    }
}

#[test]
fn the_box_for_a_comment_is_drawn_under_the_comments() {
    let recording = live_page();
    for window in LIVE_WINDOWS {
        let list = take_screenshot(&window, &["--live", "--replay", &recording]);
        let both = take_screenshot(
            &window,
            &["--live", "--comment-box", "--replay", &recording],
        );
        let name = &both.request_name;
        let (width, height) = both.image.dimensions();
        let top_of_the_comments = |image: &RgbaImage| {
            let (_, y, _) = image
                .enumerate_pixels()
                .find(|(_, _, pixel)| pixel.0 != BLACK)
                .expect("there are comments");
            y
        };
        let rows_of_text = 0..9 * window.line_height;
        let [alone, over_the_box] = [&list, &both].map(|shot| top_of_the_comments(&shot.image));
        assert!(over_the_box < alone, "the box covers comments in {name}");
        assert!(
            rows_of_text
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .all(|(x, y)| both.image.get_pixel(x, over_the_box + y)
                    == list.image.get_pixel(x, alone + y)),
            "the comments changed in {name}"
        );
        let top_of_the_box = height - 2 * window.line_height;
        let changed = (top_of_the_box..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .filter(|(x, y)| both.image.get_pixel(*x, *y) != list.image.get_pixel(*x, *y))
            .count();
        assert!(changed > 500, "no box in {name}");
        let refused = take_screenshot(
            &window,
            &[
                "--live",
                "--comment-box",
                "--refusal",
                "a made up reason",
                "--replay",
                &recording,
            ],
        );
        let red_under_the_comments = |image: &RgbaImage| {
            let end = top_of_the_comments(image) + 10 * window.line_height;
            image
                .enumerate_pixels()
                .filter(|(_, y, _)| *y >= end)
                .filter(|(_, _, pixel)| {
                    let [red, green, blue, _] = pixel.0;
                    red > green.saturating_add(80) && red > blue.saturating_add(80)
                })
                .count()
        };
        let [before, after] =
            [&both, &refused].map(|picture| red_under_the_comments(&picture.image));
        assert!(
            after > before + 150,
            "no red notice in {}: {after} red pixels, {before} without it",
            refused.request_name
        );
    }
}
