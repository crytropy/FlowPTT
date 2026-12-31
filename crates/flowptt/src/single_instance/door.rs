use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::thread::{JoinHandle, sleep};
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};

use super::{Doorbell, Knocker};

const LONGEST_WAIT_TO_LET_GO: Duration = Duration::from_secs(3);
const PAUSE_BETWEEN_LOOKS: Duration = Duration::from_millis(20);

pub struct Door {
    state: Arc<State>,
    knocker: Knocker,
    answering: Option<JoinHandle<()>>,
}

pub struct Ring(mpsc::Sender<bool>);

#[derive(Default)]
struct State {
    window_comes_before: Mutex<Option<Instant>>,
    is_let_go: AtomicBool,
}

impl Ring {
    pub fn answer(self, came_forward: bool) {
        let _ = self.0.send(came_forward);
    }
}

impl Door {
    pub fn answered_from_now_on(doorbell: Doorbell) -> io::Result<(Self, Receiver<Ring>)> {
        let (rang, rings) = async_channel::unbounded();
        let state = Arc::<State>::default();
        let knocker = doorbell.knocker();
        let answering = std::thread::Builder::new()
            .name("doorbell".to_owned())
            .spawn({
                let state = state.clone();
                move || answer_each_ring(&doorbell, &rang, &state)
            })?;
        let door = Self {
            state,
            knocker,
            answering: Some(answering),
        };
        Ok((door, rings))
    }

    pub fn a_window_comes_within(&self, longest: Duration) {
        *self.state.window_comes_before() = Some(Instant::now() + longest);
    }

    pub fn the_window_answers(&self) {
        *self.state.window_comes_before() = None;
    }

    pub fn is_let_go(&self) -> bool {
        self.answering.is_none()
    }

    pub fn let_go(&mut self) {
        let Some(answering) = self.answering.take() else {
            return;
        };
        self.state.is_let_go.store(true, Ordering::SeqCst);
        let deadline = Instant::now() + LONGEST_WAIT_TO_LET_GO;
        let mut knocks = Vec::new();
        while !answering.is_finished() {
            if Instant::now() >= deadline {
                tracing::error!("the doorbell is still held");
                return;
            }
            knocks.extend(self.knocker.knock().ok());
            sleep(PAUSE_BETWEEN_LOOKS);
        }
    }
}

impl State {
    fn window_comes_before(&self) -> MutexGuard<'_, Option<Instant>> {
        self.window_comes_before
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn a_window_comes(&self) -> bool {
        self.window_comes_before()
            .is_some_and(|before| Instant::now() < before)
    }

    fn is_let_go(&self) -> bool {
        self.is_let_go.load(Ordering::SeqCst)
    }

    fn answer(&self, rang: &Sender<Ring>) -> bool {
        let (answer, answered) = mpsc::channel();
        let mut unasked = Some(Ring(answer));
        loop {
            if self.is_let_go() {
                return false;
            }
            if self.a_window_comes() {
                return true;
            }
            if let Some(ring) = unasked.take()
                && rang.try_send(ring).is_err()
            {
                return false;
            }
            match answered.recv_timeout(PAUSE_BETWEEN_LOOKS) {
                Ok(came_forward) => return came_forward,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return false,
            }
        }
    }
}

fn answer_each_ring(doorbell: &Doorbell, rang: &Sender<Ring>, state: &State) {
    while !state.is_let_go() {
        match doorbell.wait_for_ring(|| state.answer(rang)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::Unsupported => return,
            Err(error) => {
                tracing::error!("stopped listening for another start: {error}");
                return;
            }
        }
    }
}
