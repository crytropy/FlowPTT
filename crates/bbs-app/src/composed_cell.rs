use gpui::Window;
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::UI::Input::Ime::{
    CANDIDATEFORM, CFS_EXCLUDE, CFS_POINT, COMPOSITIONFORM, ImmGetContext, ImmReleaseContext,
    ImmSetCandidateWindow, ImmSetCompositionWindow,
};

use crate::paint_plan::PixelRect;
use crate::win32_handle::win32_handle;

const FIRST_CANDIDATE_LIST: u32 = 0;

pub fn tell_the_input_method(cell: PixelRect, window: &Window) {
    let Some(handle) = win32_handle(window) else {
        return;
    };
    let area = RECT {
        left: cell.x,
        top: cell.y,
        right: cell.x + cell.width,
        bottom: cell.y + cell.height,
    };
    let composition = COMPOSITIONFORM {
        dwStyle: CFS_POINT,
        ptCurrentPos: POINT {
            x: area.left,
            y: area.top,
        },
        ..Default::default()
    };
    let candidates = CANDIDATEFORM {
        dwIndex: FIRST_CANDIDATE_LIST,
        dwStyle: CFS_EXCLUDE,
        ptCurrentPos: POINT {
            x: area.left,
            y: area.bottom,
        },
        rcArea: area,
    };
    unsafe {
        let context = ImmGetContext(handle);
        if context.is_invalid() {
            return;
        }
        if !ImmSetCompositionWindow(context, &composition).as_bool() {
            tracing::error!("could not tell the input method where the composition starts");
        }
        if !ImmSetCandidateWindow(context, &candidates).as_bool() {
            tracing::error!("could not tell the input method which cell candidates keep off");
        }
        let _ = ImmReleaseContext(handle, context);
    }
}
