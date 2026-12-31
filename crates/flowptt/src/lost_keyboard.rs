use gpui::{App, Context, FocusHandle, Window};
use gpui_kit::component::WindowExt;

pub(crate) fn goes_to<V: 'static>(
    receiver: impl Fn(&V, &App) -> FocusHandle + 'static,
    window: &mut Window,
    cx: &mut Context<V>,
) {
    cx.on_focus_lost(window, move |this, window, cx| {
        if !window.has_active_dialog(cx) {
            let receiver = receiver(this, cx);
            window.focus(&receiver, cx);
            window.defer(cx, |window, _| window.refresh());
        }
    })
    .detach();
}
