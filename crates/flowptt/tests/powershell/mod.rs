use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, mpsc};
use std::time::{Duration, Instant};

const LONG_ENOUGH_TO_ANSWER: Duration = Duration::from_secs(30);

struct PersistentShell {
    _process: Child,
    stdin: ChildStdin,
    lines: mpsc::Receiver<String>,
}

impl PersistentShell {
    fn start() -> Self {
        let mut process = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-Command", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let stdin = process.stdin.take().unwrap();
        let stdout = process.stdout.take().unwrap();
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines() {
                let Ok(line) = line else {
                    break;
                };
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        Self {
            _process: process,
            stdin,
            lines,
        }
    }

    fn ask(&mut self, question: &str) -> String {
        static TURN: AtomicUsize = AtomicUsize::new(0);
        let marker = format!("__FLOWPTT_END_{}__", TURN.fetch_add(1, Ordering::Relaxed));
        writeln!(self.stdin, "{question}").unwrap();
        writeln!(self.stdin, "Write-Output '{marker}'").unwrap();
        self.stdin.flush().unwrap();
        let deadline = Instant::now() + LONG_ENOUGH_TO_ANSWER;
        let mut collected = Vec::new();
        loop {
            let remaining = deadline
                .checked_duration_since(Instant::now())
                .unwrap_or_else(|| panic!("PowerShell never answered {question}"));
            match self.lines.recv_timeout(remaining) {
                Ok(line) if line.trim() == marker => return collected.join("\n").trim().to_owned(),
                Ok(line) => collected.push(line),
                Err(_) => panic!("PowerShell never answered {question}"),
            }
        }
    }
}

pub fn answer_to(question: &str) -> String {
    static SHELL: LazyLock<Mutex<PersistentShell>> =
        LazyLock::new(|| Mutex::new(PersistentShell::start()));
    SHELL.lock().unwrap().ask(question)
}
