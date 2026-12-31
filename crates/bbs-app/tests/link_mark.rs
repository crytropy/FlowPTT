use bbs_app::link_mark::{GREEN, GREY, LinkMark, ORANGE, RED};
use bbs_app::paint_plan::{CellMetrics, PaintPlan};
use bbs_app::picture_download::Progress;

fn loading(read: u64, whole: Option<u64>) -> LinkMark {
    LinkMark::Loading(Progress { read, whole })
}

#[test]
fn a_link_is_red_or_orange_along_its_whole_width() {
    assert_eq!(LinkMark::Plain.lines(80), [(0..80, RED)]);
    assert_eq!(LinkMark::NotShown.lines(80), [(0..80, ORANGE)]);
}

#[test]
fn green_grows_over_grey_with_the_bytes_that_arrived() {
    assert_eq!(loading(0, None).lines(80), [(0..80, GREY)]);
    assert_eq!(
        loading(25, Some(100)).lines(80),
        [(0..20, GREEN), (20..80, GREY)]
    );
    for read in [100, 200] {
        assert_eq!(loading(read, Some(100)).lines(80), [(0..80, GREEN)]);
    }
    assert_eq!(loading(1, Some(0)).lines(80), [(0..80, GREEN)]);
}

#[test]
fn a_piece_of_green_moves_along_when_nobody_said_how_large_the_file_is() {
    assert_eq!(
        loading(256 * 1024, None).lines(80),
        [(0..30, GREY), (30..50, GREEN), (50..80, GREY)]
    );
}

#[test]
fn the_line_is_one_pixel_high_and_goes_on_in_the_next_row() {
    for font_size in [16.0, 64.0] {
        let metrics = CellMetrics::with_font_size(font_size);
        let cell = metrics.cell_width;
        let lines = loading(3, Some(4)).lines(4 * cell);
        let mut plan = PaintPlan::default();
        plan.underline(0, 78..80, 0, &lines, metrics);
        plan.underline(1, 0..2, 2, &lines, metrics);
        let drawn: Vec<_> = plan
            .underlines
            .iter()
            .map(|(line, color)| (line.x, line.y, line.width, line.height, *color))
            .collect();
        let bottom = metrics.line_height - 1;
        let next = bottom + metrics.line_height;
        assert_eq!(
            drawn,
            [
                (78 * cell, bottom, 2 * cell, 1, GREEN),
                (0, next, cell, 1, GREEN),
                (cell, next, cell, 1, GREY),
            ]
        );
    }
}
