use std::collections::HashMap;

use bbs_screen::{DEFAULT_BACKGROUND, Position, ROWS};
use gpui::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, CursorStyle, Element, ElementId,
    ElementInputHandler, Entity, Focusable, FontId, GlobalElementId, Hitbox, HitboxBehavior, Hsla,
    InspectorElementId, LayoutId, PathBuilder, Pixels, ShapedGlyph, Style, TextRun as GpuiTextRun,
    Window, fill, point, px, relative, rgb, rgba, size,
};

use crate::article_page::ROWS_OF_TEXT;
use crate::article_pictures::Placed;
use crate::grid_placement::GridPlacement;
use crate::grid_view::GridView;
use crate::link_mark::LinkMark;
use crate::long_page::RowInSight;
use crate::look::Look;
use crate::mouse_selection::{HIGHLIGHT_RGBA, follow_the_mouse};
use crate::paint_plan::{
    PaintPlan, PaintedShape, PixelRect, PlacedCharacter, RoundedCorner, Shape, TextRun, Visible,
};
use crate::web_address::WebLink;

const CIRCLE_BEZIER_RATIO: f32 = 0.552_284_8;
const MASK_INSET_THAT_SURVIVES_OUTWARD_ROUNDING: f32 = 0.25;

pub struct GridElement {
    typed_into: Entity<GridView>,
    visible: Visible,
}

impl GridElement {
    pub fn new(typed_into: Entity<GridView>, visible: Visible) -> Self {
        Self {
            typed_into,
            visible,
        }
    }
}

impl GridElement {
    fn prepaint_previews(
        &self,
        placed: Vec<Placed>,
        text_area: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) -> Vec<AnyElement> {
        let addresses: Vec<_> = placed.iter().flat_map(Placed::pictures).collect();
        let store = self.typed_into.read(cx).pictures().clone();
        store.update(cx, |store, cx| store.are_in_sight(&addresses, cx));
        window.with_content_mask(Some(ContentMask { bounds: text_area }), |window| {
            placed
                .into_iter()
                .filter_map(|preview| {
                    let Bounds { origin, size } = preview.bounds();
                    let mut element =
                        preview.into_element(text_area, self.typed_into.clone(), window, cx)?;
                    element.prepaint_as_root(
                        origin,
                        size.map(AvailableSpace::Definite),
                        window,
                        cx,
                    );
                    Some(element)
                })
                .collect()
        })
    }
}

pub(crate) fn underline_links<'l>(
    plan: &mut PaintPlan,
    rows: &[RowInSight],
    links: &'l [WebLink],
    placement: GridPlacement,
    mark: impl Fn(&WebLink) -> LinkMark,
) -> Vec<(Bounds<Pixels>, &'l WebLink)> {
    let metrics = placement.metrics;
    let mut areas = Vec::new();
    for link in links {
        let columns: usize = link.places.iter().map(|(_, columns)| columns.len()).sum();
        let lines = mark(link).lines(columns as i32 * metrics.cell_width);
        let mut before = 0;
        for (number, columns) in &link.places {
            for row in rows.iter().filter(|row| row.number == *number) {
                plan.underline(row.on_screen, columns.clone(), before, &lines, metrics);
                let first = Position {
                    row: row.on_screen,
                    column: columns.start,
                };
                let area = metrics.cells_rect(first, columns.len() as i32);
                areas.push((placement.bounds(area), link));
            }
            before += columns.len();
        }
    }
    areas
}

fn whole_page() -> [RowInSight; ROWS] {
    std::array::from_fn(|row| RowInSight {
        on_screen: row,
        number: row,
    })
}

pub struct PreparedGrid {
    placement: GridPlacement,
    parts: Vec<Part>,
    pictures: Vec<AnyElement>,
    text_area: Bounds<Pixels>,
    hitbox: Hitbox,
    links: Vec<(Hitbox, String)>,
}

pub(crate) struct Part {
    pub(crate) placement: GridPlacement,
    pub(crate) visible_in: Option<Bounds<Pixels>>,
    pub(crate) plan: PaintPlan,
    pub(crate) highlight: Vec<PixelRect>,
}

impl Element for GridElement {
    type RequestLayoutState = ();
    type PrepaintState = PreparedGrid;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        let style = Style {
            size: size(relative(1.0).into(), relative(1.0).into()),
            ..Style::default()
        };
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> PreparedGrid {
        let view = self.typed_into.read(cx);
        let look = view.look();
        let placement =
            GridPlacement::with_font_up_to(look.font_size, bounds, window.scale_factor());
        self.typed_into.update(cx, |view, cx| {
            view.is_placed_at(placement, bounds.origin.y, cx)
        });
        let view = self.typed_into.read(cx);
        let look = view.look();
        let page = view.shown_page(cx);
        let metrics = placement.metrics;
        let text_area = placement.bounds(PixelRect {
            x: 0,
            y: 0,
            width: metrics.grid_width(),
            height: metrics.line_height * ROWS_OF_TEXT as i32,
        });
        let links = view.web_links(cx);
        let mark = |link: &WebLink| view.link_mark(link, cx);
        let link_areas;
        let parts = match view.long_page(cx) {
            None => vec![Part {
                placement,
                visible_in: None,
                plan: {
                    let mut plan = PaintPlan::new(look.palette, &page, metrics, self.visible);
                    link_areas = underline_links(&mut plan, &whole_page(), &links, placement, mark);
                    plan
                },
                highlight: view
                    .mouse_selection
                    .highlight(page.as_ref(), &whole_page(), metrics),
            }],
            Some((long, top)) => {
                let in_sight = long.rows_in_sight(top);
                let hidden = ((top - top.floor()) * f64::from(metrics.line_height)).round();
                let rows = in_sight
                    .iter()
                    .filter_map(|row| Some((row.on_screen, long.row(row.number)?)));
                let status_row = [(ROWS_OF_TEXT, &page.rows()[ROWS_OF_TEXT])];
                let moved = placement.moved_up(hidden as i32);
                let mut plan = PaintPlan::of_rows(rows, metrics, self.visible);
                link_areas = underline_links(&mut plan, &in_sight, &links, moved, mark);
                vec![
                    Part {
                        placement: moved,
                        visible_in: Some(text_area),
                        plan,
                        highlight: view.mouse_selection.highlight(long, &in_sight, metrics),
                    },
                    Part {
                        placement,
                        visible_in: None,
                        plan: PaintPlan::of_rows(status_row, metrics, self.visible).with_cursor(
                            look.palette,
                            &page,
                            metrics,
                            self.visible,
                        ),
                        highlight: vec![],
                    },
                ]
            }
        };
        let placed = view.previews_in_sight(placement, cx);
        let hitbox = window.insert_hitbox(bounds, HitboxBehavior::Normal);
        let links = link_areas
            .into_iter()
            .map(|(area, link)| {
                (
                    window.insert_hitbox(area.intersect(&bounds), HitboxBehavior::Normal),
                    link.address.clone(),
                )
            })
            .collect();
        PreparedGrid {
            placement,
            parts,
            pictures: self.prepaint_previews(placed, text_area, window, cx),
            text_area,
            hitbox,
            links,
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        PreparedGrid {
            placement,
            parts,
            pictures,
            text_area,
            hitbox,
            links,
        }: &mut PreparedGrid,
        window: &mut Window,
        cx: &mut App,
    ) {
        window.handle_input(
            &self.typed_into.focus_handle(cx),
            ElementInputHandler::new(placement.grid_bounds(), self.typed_into.clone()),
            cx,
        );
        #[cfg(windows)]
        if window.is_window_active()
            && let Some(start) = self.typed_into.read(cx).composition_starts_at(cx)
        {
            crate::composed_cell::tell_the_input_method(
                placement.cell_in_window_pixels(start),
                window,
            );
        }
        follow_the_mouse(
            &self.typed_into,
            *placement,
            hitbox.clone(),
            links.clone(),
            window,
        );
        for (link, _) in links {
            window.set_cursor_style(CursorStyle::PointingHand, link);
        }
        let look = self.typed_into.read(cx).look().clone();
        window.paint_quad(fill(bounds, look.hsla(DEFAULT_BACKGROUND)));
        for part in parts {
            part.paint(&look, window);
        }
        let mask = ContentMask { bounds: *text_area };
        window.with_content_mask(Some(mask), |window| {
            for picture in pictures {
                picture.paint(window, cx);
            }
        });
    }
}

impl Part {
    pub(crate) fn paint(&self, look: &Look, window: &mut Window) {
        let mask = self.visible_in.map(|bounds| ContentMask { bounds });
        window.with_content_mask(mask, |window| self.paint_unmasked(look, window));
    }

    fn paint_unmasked(&self, look: &Look, window: &mut Window) {
        let hsla = |color| look.hsla(color);
        let placement = self.placement;
        let painter = GridPainter {
            look,
            placement,
            font_size: placement.length(placement.metrics.font_size()),
        };
        for (rect, color) in &self.plan.backgrounds {
            window.paint_quad(fill(placement.bounds(*rect), hsla(*color)));
        }
        for shape in &self.plan.shapes {
            painter.paint_shape(shape, window);
        }
        for run in &self.plan.text_runs {
            painter.paint_text_run(run, window);
        }
        for (line, color) in &self.plan.underlines {
            window.paint_quad(fill(placement.bounds(*line), rgb(*color)));
        }
        for rect in &self.highlight {
            window.paint_quad(fill(placement.bounds(*rect), rgba(HIGHLIGHT_RGBA)));
        }
        for (line, color) in &self.plan.cursor {
            window.paint_quad(fill(placement.bounds(*line), hsla(*color)));
        }
    }
}

struct GridPainter<'a> {
    look: &'a Look,
    placement: GridPlacement,
    font_size: Pixels,
}

impl GridPainter<'_> {
    fn mask(&self, clip: Option<PixelRect>) -> Option<ContentMask<Pixels>> {
        let inset = px(MASK_INSET_THAT_SURVIVES_OUTWARD_ROUNDING / self.placement.scale_factor());
        clip.map(|rect| ContentMask {
            bounds: self.placement.bounds(rect).inset(inset),
        })
    }

    fn paint_shape(&self, painted: &PaintedShape, window: &mut Window) {
        let color = self.look.hsla(painted.color);
        window.with_content_mask(self.mask(painted.clip), |window| match &painted.shape {
            Shape::Rect(rect) => window.paint_quad(fill(self.placement.bounds(*rect), color)),
            Shape::Shade { rect, quarters } => window.paint_quad(fill(
                self.placement.bounds(*rect),
                color.opacity(f32::from(*quarters) / 4.0),
            )),
            Shape::RoundedCorner {
                rect,
                corner,
                stroke,
            } => self.paint_rounded_corner(*rect, *corner, *stroke, color, window),
            Shape::Polygon(points) => self.paint_polygon(points, color, window),
        });
    }

    fn paint_rounded_corner(
        &self,
        rect: PixelRect,
        corner: RoundedCorner,
        stroke: i32,
        color: Hsla,
        window: &mut Window,
    ) {
        let from_corner = |x: f32, y: f32| {
            let x = if corner.is_right() {
                rect.width as f32 - x
            } else {
                x
            };
            let y = if corner.is_bottom() {
                rect.height as f32 - y
            } else {
                y
            };
            self.placement.point(rect.x, rect.y)
                + point(
                    px(x / self.placement.scale_factor()),
                    px(y / self.placement.scale_factor()),
                )
        };
        let (width, height, stroke) = (rect.width as f32, rect.height as f32, stroke as f32);
        let radius = width.min(height);
        let outer_control = radius * (1.0 - CIRCLE_BEZIER_RATIO);
        let inner_control = radius - (radius - stroke) * CIRCLE_BEZIER_RATIO;

        let mut builder = PathBuilder::fill();
        builder.move_to(from_corner(0.0, height));
        builder.line_to(from_corner(0.0, radius));
        builder.cubic_bezier_to(
            from_corner(radius, 0.0),
            from_corner(0.0, outer_control),
            from_corner(outer_control, 0.0),
        );
        builder.line_to(from_corner(width, 0.0));
        builder.line_to(from_corner(width, stroke));
        builder.line_to(from_corner(radius, stroke));
        builder.cubic_bezier_to(
            from_corner(stroke, radius),
            from_corner(inner_control, stroke),
            from_corner(stroke, inner_control),
        );
        builder.line_to(from_corner(stroke, height));
        builder.close();
        paint_filled_path(builder, color, window);
    }

    fn paint_polygon(&self, points: &[(i32, i32)], color: Hsla, window: &mut Window) {
        let corners: Vec<_> = points
            .iter()
            .map(|(x, y)| self.placement.point(*x, *y))
            .collect();
        let mut builder = PathBuilder::fill();
        builder.add_polygon(&corners, true);
        paint_filled_path(builder, color, window);
    }

    fn paint_text_run(&self, run: &TextRun, window: &mut Window) {
        let text: String = run
            .characters
            .iter()
            .map(|placed| placed.character)
            .collect();
        let color = self.look.hsla(run.color);
        let style = GpuiTextRun {
            len: text.len(),
            font: self.look.font(),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped =
            window
                .text_system()
                .shape_line(text.clone().into(), self.font_size, &[style], None);
        let placed_by_index: HashMap<usize, &PlacedCharacter> = text
            .char_indices()
            .map(|(index, _)| index)
            .zip(&run.characters)
            .collect();
        let glyphs: Vec<(FontId, &ShapedGlyph)> = shaped
            .runs
            .iter()
            .flat_map(|run| run.glyphs.iter().map(|glyph| (run.font_id, glyph)))
            .collect();
        window.with_content_mask(self.mask(run.clip), |window| {
            for (order, (font_id, glyph)) in glyphs.iter().enumerate() {
                let Some(placed) = placed_by_index.get(&glyph.index) else {
                    tracing::error!("a shaped glyph at byte {} belongs to no cell", glyph.index);
                    continue;
                };
                let glyph_end = glyphs
                    .get(order + 1)
                    .map_or(shaped.width(), |(_, next)| next.position.x);
                let cells = self.mask(Some(placed.cells));
                let centering = (self.placement.length(placed.cells.width)
                    - (glyph_end - glyph.position.x))
                    / 2.0;
                let origin = self.placement.point(placed.cells.x, run.baseline_y)
                    + point(centering, px(0.0));
                if let Err(error) = window.with_content_mask(cells, |window| {
                    window.paint_glyph(origin, *font_id, glyph.id, self.font_size, color)
                }) {
                    tracing::error!("could not paint a character: {error:#}");
                }
            }
        });
    }
}

fn paint_filled_path(builder: PathBuilder, color: Hsla, window: &mut Window) {
    match builder.build() {
        Ok(path) => window.paint_path(path, color),
        Err(error) => tracing::error!("could not build a glyph path: {error:#}"),
    }
}
