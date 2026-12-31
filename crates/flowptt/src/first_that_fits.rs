use std::panic::Location;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, LayoutId, Length, Pixels, Style, Window, relative, size,
};

pub(crate) struct FirstThatFits {
    height: Length,
    candidates: Vec<AnyElement>,
}

pub(crate) fn first_that_fits(
    height: impl Into<Length>,
    candidates: impl IntoIterator<Item = AnyElement>,
) -> FirstThatFits {
    FirstThatFits {
        height: height.into(),
        candidates: candidates.into_iter().collect(),
    }
}

impl Element for FirstThatFits {
    type RequestLayoutState = ();
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static Location<'static>> {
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
            size: size(relative(1.0).into(), self.height),
            flex_shrink: 0.0,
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
    ) -> Option<AnyElement> {
        let height = AvailableSpace::Definite(bounds.size.height);
        let as_wide_as_it_likes = size(AvailableSpace::MaxContent, height);
        let mut candidates = self.candidates.drain(..).peekable();
        while let Some(mut candidate) = candidates.next() {
            let is_the_last = candidates.peek().is_none();
            if is_the_last
                || candidate
                    .layout_as_root(as_wide_as_it_likes, window, cx)
                    .width
                    <= bounds.size.width
            {
                candidate.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                return Some(candidate);
            }
        }
        None
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut (),
        chosen: &mut Option<AnyElement>,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(chosen) = chosen {
            chosen.paint(window, cx);
        }
    }
}
