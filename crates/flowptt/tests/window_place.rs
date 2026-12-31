use flowptt::window_place::Area;

const SCREEN: Area = area(0, 0, 1920, 1040);
const SCREEN_ON_THE_LEFT: Area = area(-1280, 100, 1280, 984);

const fn area(left: i32, top: i32, width: i32, height: i32) -> Area {
    Area {
        left,
        top,
        right: left + width,
        bottom: top + height,
    }
}

#[test]
fn a_window_whose_title_bar_can_be_grabbed_stays_where_it_is() {
    for (what, window) in [
        ("inside", area(1500, 200, 360, 600)),
        ("against the right edge", area(1568, 0, 360, 600)),
        ("partly off the left", area(-200, 200, 360, 600)),
        ("partly off the right", area(1790, 200, 360, 600)),
        ("partly below", area(1500, 1000, 360, 600)),
        ("larger than the screen", area(-100, 0, 3000, 2000)),
    ] {
        assert_eq!(window.within_reach_on(SCREEN, 1.0), window, "{what}");
    }
}

#[test]
fn a_window_out_of_reach_comes_back_to_the_nearest_edge() {
    for (what, window, expected) in [
        (
            "screen on the right is gone",
            area(2500, 200, 360, 600),
            area(1560, 200, 360, 600),
        ),
        (
            "screen on the left is gone",
            area(-900, 200, 360, 600),
            area(0, 200, 360, 600),
        ),
        (
            "only the buttons are left to click",
            area(-300, 200, 360, 600),
            area(0, 200, 360, 600),
        ),
        (
            "title bar is above the screen",
            area(700, -100, 360, 600),
            area(700, 0, 360, 600),
        ),
        (
            "title bar is under the taskbar",
            area(700, 1035, 360, 600),
            area(700, 440, 360, 600),
        ),
    ] {
        assert_eq!(window.within_reach_on(SCREEN, 1.0), expected, "{what}");
    }
}

#[test]
fn a_window_brought_back_fits_on_the_screen() {
    let window = area(5000, 5000, 3000, 2000);
    assert_eq!(window.within_reach_on(SCREEN, 1.0), SCREEN);
    let window = area(-3000, 0, 400, 700);
    assert_eq!(
        window.within_reach_on(SCREEN_ON_THE_LEFT, 1.0),
        area(-1280, 100, 400, 700)
    );
}

#[test]
fn how_much_of_the_title_bar_is_enough_grows_with_the_display_scale() {
    let window = area(1760, 200, 720, 1200);
    assert_eq!(window.within_reach_on(SCREEN, 1.0), window);
    assert_ne!(window.within_reach_on(SCREEN, 2.0), window);
}
