use std::io::Read;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const LONG_ENOUGH_TO_ANSWER: Duration = Duration::from_secs(30);

pub fn answer_to(question: &str) -> String {
    let mut asking = Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", question])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let deadline = Instant::now() + LONG_ENOUGH_TO_ANSWER;
    while asking.try_wait().unwrap().is_none() {
        if Instant::now() >= deadline {
            let _ = asking.kill();
            panic!("PowerShell never answered {question}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let mut said = String::new();
    asking.stdout.unwrap().read_to_string(&mut said).unwrap();
    said.trim().to_owned()
}
