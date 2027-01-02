use bbs_screen::{Cells, Position, Selection};
use gpui::{
    App, Entity, Hitbox, KeyBinding, MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Window,
};

use crate::{
    grid_placement::GridPlacement,
    grid_view::GridView,
    long_page::RowInSight,
    paint_plan::{CellMetrics, PixelRect},
    wheel::{RowsTurned, follow_the_wheel},
};

pub const KEY_CONTEXT: &str = "Grid";
pub const HIGHLIGHT_RGBA: u32 = 0x3399_ff80;

gpui_kit::actions!(grid, [CopySelection]);

pub fn bind_keys(cx: &mut App) {
    cx.bind_keys(
        ["ctrl-shift-c", "ctrl-insert"]
            .map(|key| KeyBinding::new(key, CopySelection, Some(KEY_CONTEXT))),
    );
}

#[derive(Default)]
pub struct MouseSelection {
    press: Option<Press>,
    selected: Option<Selected>,
}

#[derive(Clone, Copy)]
struct Press {
    point: Point<Pixels>,
    cell: Position,
}

struct Selected {
    selection: Selection,
    text: String,
}

impl MouseSelection {
    pub fn selection(&self) -> Option<Selection> {
        self.selected.as_ref().map(|selected| selected.selection)
    }

    pub fn text(&self) -> Option<&str> {
        let text = self.selected.as_ref()?.text.as_str();
        (!text.is_empty()).then_some(text)
    }

    pub fn select(&mut self, selection: Selection, cells: &impl Cells) {
        self.selected = Some(Selected {
            selection,
            text: selection.text(cells),
        });
    }

    pub fn is_still_on(&self, cells: &impl Cells) -> bool {
        self.selected
            .as_ref()
            .is_none_or(|selected| selected.selection.text(cells) == selected.text)
    }

    pub fn highlight(
        &self,
        cells: &impl Cells,
        rows: &[RowInSight],
        metrics: CellMetrics,
    ) -> Vec<PixelRect> {
        let Some(selection) = self.selection() else {
            return vec![];
        };
        rows.iter()
            .map(|row| (row.on_screen, selection.columns(cells, row.number)))
            .filter(|(_, columns)| !columns.is_empty())
            .map(|(row, columns)| {
                let first = Position {
                    row,
                    column: columns.start,
                };
                metrics.cells_rect(first, columns.len() as i32)
            })
            .collect()
    }

    fn press(&mut self, point: Point<Pixels>, cell: Position) {
        self.selected = None;
        self.press = Some(Press { point, cell });
    }

    fn clicked_cell(&self) -> Option<Position> {
        self.press
            .filter(|_| self.selected.is_none())
            .map(|press| press.cell)
    }

    fn release(&mut self) {
        self.press = None;
    }

    fn dragged_to(
        &self,
        point: Point<Pixels>,
        cell: Position,
        placement: GridPlacement,
    ) -> Option<Selection> {
        let press = self.press?;
        let moved_enough =
            (point - press.point).magnitude() >= f64::from(placement.cell_width() / 2.0);
        (self.selected.is_some() || moved_enough).then(|| Selection::between(press.cell, cell))
    }
}

pub fn follow_the_mouse(
    grid: &Entity<GridView>,
    placement: GridPlacement,
    hitbox: Hitbox,
    links: Vec<(Hitbox, String)>,
    window: &mut Window,
) {
    let wheel_hitbox = hitbox.clone();
    window.on_mouse_event({
        let grid = grid.clone();
        move |event: &MouseDownEvent, phase, window, cx| {
            if phase.bubble() && event.button == MouseButton::Left && hitbox.is_hovered(window) {
                grid.update(cx, |grid, cx| {
                    let cell = grid.cell_under(event.position, placement, cx);
                    grid.mouse_selection.press(event.position, cell);
                    grid.listen_to_typing(cx);
                    cx.notify();
                });
            }
        }
    });
    window.on_mouse_event({
        let grid = grid.clone();
        move |event: &MouseMoveEvent, phase, window, cx| {
            if !phase.capture() {
                return;
            }
            let hovered = links
                .iter()
                .find(|(area, _)| area.is_hovered(window))
                .map(|(_, address)| address.clone());
            grid.update(cx, |grid, cx| {
                grid.set_hovered_link(hovered, cx);
                if event.pressed_button != Some(MouseButton::Left) {
                    grid.mouse_selection.release();
                    return;
                }
                let cell = grid.cell_under(event.position, placement, cx);
                let dragged = grid
                    .mouse_selection
                    .dragged_to(event.position, cell, placement);
                if let Some(selection) = dragged
                    && grid.selection() != dragged
                {
                    grid.select(selection, cx);
                }
            });
        }
    });
    window.on_mouse_event({
        let grid = grid.clone();
        move |_: &MouseExitEvent, phase, _, cx| {
            if phase.capture() {
                grid.update(cx, |grid, cx| grid.set_hovered_link(None, cx));
            }
        }
    });
    window.on_mouse_event({
        let grid = grid.clone();
        move |event: &MouseUpEvent, phase, _, cx| {
            if phase.capture() && event.button == MouseButton::Left {
                grid.update(cx, |grid, cx| {
                    let released_on = grid.cell_under(event.position, placement, cx);
                    if let Some(cell) = grid.mouse_selection.clicked_cell()
                        && cell == released_on
                    {
                        grid.open_link_at(cell, cx);
                    }
                    grid.mouse_selection.release();
                });
            }
        }
    });
    let grid = grid.clone();
    follow_the_wheel(placement, wheel_hitbox, window, move |rows, cx| {
        grid.update(cx, |grid, cx| match rows {
            RowsTurned::Smoothly(rows) => grid.scroll_smoothly(rows, cx),
            RowsTurned::Exactly(rows) => grid.scroll_exactly(rows, cx),
        });
    });
}
