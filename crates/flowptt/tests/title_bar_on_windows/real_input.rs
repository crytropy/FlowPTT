use std::sync::Mutex;
use std::thread;
use std::time::{Duration, Instant};

use gpui::AsyncApp;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MOUSE_EVENT_FLAGS, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEINPUT, SendInput,
    VIRTUAL_KEY, VK_LWIN,
};
use windows::Win32::UI::WindowsAndMessaging::SetCursorPos;

use crate::test_window::wait_until;

const BETWEEN_STEPS: Duration = Duration::from_millis(15);
const LONGER_THAN_A_DOUBLE_CLICK: Duration = Duration::from_millis(700);
const DOUBLE_CLICK_DISTANCE: i32 = 16;

static LAST_LEFT_RELEASE: Mutex<Option<(Instant, POINT)>> = Mutex::new(None);

#[derive(Clone, Copy)]
enum Step {
    MoveTo(i32, i32),
    Press,
    Release,
    PressRight,
    ReleaseRight,
}

fn send(event: INPUT) {
    let accepted = unsafe { SendInput(&[event], size_of::<INPUT>() as i32) };
    assert_eq!(accepted, 1, "Windows refused the input");
}

fn mouse(flags: MOUSE_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn key(key: VIRTUAL_KEY, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn release(button: MOUSE_EVENT_FLAGS, at: Option<POINT>) {
    send(mouse(button));
    if button == MOUSEEVENTF_LEFTUP
        && let Some(at) = at
    {
        *LAST_LEFT_RELEASE.lock().unwrap() = Some((Instant::now(), at));
    }
}

fn near(a: POINT, b: POINT) -> bool {
    (a.x - b.x).abs() <= DOUBLE_CLICK_DISTANCE && (a.y - b.y).abs() <= DOUBLE_CLICK_DISTANCE
}

fn first_left_press_point(steps: &[Step]) -> Option<POINT> {
    let mut position = None;
    for step in steps {
        match *step {
            Step::MoveTo(x, y) => position = Some(POINT { x, y }),
            Step::Press => return position,
            _ => {}
        }
    }
    None
}

async fn wait_out_the_rest_of_the_double_click_time(steps: &[Step], cx: &mut AsyncApp) {
    let Some(target) = first_left_press_point(steps) else {
        return;
    };
    let last_release = *LAST_LEFT_RELEASE.lock().unwrap();
    let Some((released, where_released)) = last_release else {
        return;
    };
    if !near(target, where_released) {
        return;
    }
    wait_until("end of the time for a double click", cx, || {
        released.elapsed() >= LONGER_THAN_A_DOUBLE_CLICK
    })
    .await;
}

async fn perform(steps: Vec<Step>, cx: &mut AsyncApp) {
    wait_out_the_rest_of_the_double_click_time(&steps, cx).await;
    let hand = thread::spawn(move || {
        let mut position = None;
        for step in steps {
            match step {
                Step::MoveTo(x, y) => {
                    position = Some(POINT { x, y });
                    unsafe { SetCursorPos(x, y).unwrap() };
                }
                Step::Press => send(mouse(MOUSEEVENTF_LEFTDOWN)),
                Step::Release => release(MOUSEEVENTF_LEFTUP, position),
                Step::PressRight => send(mouse(MOUSEEVENTF_RIGHTDOWN)),
                Step::ReleaseRight => release(MOUSEEVENTF_RIGHTUP, None),
            }
            thread::sleep(BETWEEN_STEPS);
        }
    });
    wait_until("end of the mouse movement", cx, || hand.is_finished()).await;
    hand.join().unwrap();
}

fn approach(at: POINT) -> Vec<Step> {
    vec![Step::MoveTo(at.x - 2, at.y), Step::MoveTo(at.x, at.y)]
}

pub async fn click(at: POINT, cx: &mut AsyncApp) {
    let mut steps = approach(at);
    steps.extend([Step::Press, Step::Release]);
    perform(steps, cx).await;
}

pub async fn right_click(at: POINT, cx: &mut AsyncApp) {
    let mut steps = approach(at);
    steps.extend([Step::PressRight, Step::ReleaseRight]);
    perform(steps, cx).await;
}

pub async fn double_click(at: POINT, cx: &mut AsyncApp) {
    let mut steps = approach(at);
    steps.extend([Step::Press, Step::Release, Step::Press, Step::Release]);
    perform(steps, cx).await;
}

pub async fn drag(from: POINT, (across, down): (i32, i32), cx: &mut AsyncApp) {
    const MOVES: i32 = 10;
    let mut steps = approach(from);
    steps.push(Step::Press);
    steps
        .extend((1..=MOVES).map(|step| {
            Step::MoveTo(from.x + across * step / MOVES, from.y + down * step / MOVES)
        }));
    steps.push(Step::Release);
    perform(steps, cx).await;
}

pub fn count_as_the_program_with_the_last_input() {
    send(mouse(MOUSE_EVENT_FLAGS(0)));
}

pub fn press(pressed: VIRTUAL_KEY) {
    send(key(pressed, KEYBD_EVENT_FLAGS(0)));
    send(key(pressed, KEYEVENTF_KEYUP));
}

pub fn press_with_the_windows_key(arrow: VIRTUAL_KEY) {
    send(key(VK_LWIN, KEYEVENTF_EXTENDEDKEY));
    send(key(arrow, KEYEVENTF_EXTENDEDKEY));
    send(key(arrow, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP));
    send(key(VK_LWIN, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP));
}
