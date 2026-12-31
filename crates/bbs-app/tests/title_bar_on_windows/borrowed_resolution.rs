use std::collections::BTreeSet;

use windows::Win32::Graphics::Gdi::{
    CDS_FULLSCREEN, CDS_TYPE, ChangeDisplaySettingsW, DEVMODEW, DISP_CHANGE_SUCCESSFUL,
    DM_PELSHEIGHT, DM_PELSWIDTH, ENUM_CURRENT_SETTINGS, ENUM_DISPLAY_SETTINGS_MODE,
    EnumDisplaySettingsW,
};

const SMALLEST_WITH_ROOM: (u32, u32) = (1024, 700);

pub struct BorrowedResolution;

fn empty_mode() -> DEVMODEW {
    DEVMODEW {
        dmSize: size_of::<DEVMODEW>() as u16,
        ..Default::default()
    }
}

fn mode(number: ENUM_DISPLAY_SETTINGS_MODE) -> Option<(u32, u32)> {
    let mut mode = empty_mode();
    unsafe { EnumDisplaySettingsW(None, number, &mut mode) }
        .as_bool()
        .then_some((mode.dmPelsWidth, mode.dmPelsHeight))
}

pub fn other_resolutions() -> BTreeSet<(u32, u32)> {
    let current = mode(ENUM_CURRENT_SETTINGS);
    (0..)
        .map_while(|number| mode(ENUM_DISPLAY_SETTINGS_MODE(number)))
        .filter(|mode| {
            Some(*mode) != current
                && mode.0 >= SMALLEST_WITH_ROOM.0
                && mode.1 >= SMALLEST_WITH_ROOM.1
        })
        .collect()
}

impl BorrowedResolution {
    pub fn until_dropped((width, height): (u32, u32)) -> Option<Self> {
        let mode = DEVMODEW {
            dmFields: DM_PELSWIDTH | DM_PELSHEIGHT,
            dmPelsWidth: width,
            dmPelsHeight: height,
            ..empty_mode()
        };
        let changed = unsafe { ChangeDisplaySettingsW(Some(&mode), CDS_FULLSCREEN) };
        (changed == DISP_CHANGE_SUCCESSFUL).then_some(Self)
    }
}

impl Drop for BorrowedResolution {
    fn drop(&mut self) {
        unsafe { ChangeDisplaySettingsW(None, CDS_TYPE(0)) };
    }
}
