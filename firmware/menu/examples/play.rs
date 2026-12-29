//! The brain and two pretend machines, in this terminal: `cargo run -p tentzhen-menu --example
//! play`. Every part runs here in one program, in real time, a round each 12 ms.
//!
//! The digits, `b` and Ctrl-C are the person's hands, not the brain's keys: they plug a machine
//! in, press its stop button, and end the program. The brain never sees them.

use std::io::{Read, Write};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tentzhen_menu::screen::{HEIGHT, Out, Screen};
use tentzhen_menu::world::{ROUND, World};

const HANDS: &str = "your hands:  1 slider  2 plotter  3 a stranger  0 unplug\r\n             \
                     b stop button in or out   Ctrl-C quit";
/// What a line of 115,200 baud carries in a round, so it looks as it would on the board.
const BYTES: usize = 138;

struct Terminal;

impl Terminal {
    fn new() -> Result<Self, String> {
        stty(&["raw", "-echo"])?;
        print!("\x1b[2J\x1b[?25l\x1b[{};1H{HANDS}", HEIGHT + 2);
        Ok(Self)
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = stty(&["sane"]);
        println!("\x1b[?25h\x1b[{};1H", HEIGHT + 4);
    }
}

fn stty(args: &[&str]) -> Result<(), String> {
    let status = Command::new("stty").args(args).status();
    match status {
        Ok(status) if status.success() => Ok(()),
        other => Err(format!("this needs a terminal (stty {args:?}: {other:?})")),
    }
}

struct Bytes(Vec<u8>);

impl Out for Bytes {
    fn put(&mut self, byte: u8) {
        self.0.push(byte);
    }
}

fn main() -> Result<(), String> {
    let (send, keys) = mpsc::channel();
    let _terminal = Terminal::new()?;
    std::thread::spawn(move || {
        for byte in std::io::stdin().lock().bytes().map_while(Result::ok) {
            if send.send(byte).is_err() {
                break;
            }
        }
    });
    let since = SystemTime::now().duration_since(UNIX_EPOCH);
    let number = since.map_or(1, |since| since.subsec_nanos());
    let mut world = World::new(number);
    let mut screen = Screen::new();
    let started = Instant::now();
    loop {
        let mut pressed = Vec::new();
        for key in keys.try_iter() {
            match key {
                0x03 => return Ok(()),
                b'0' => world.plug(None),
                b'1'..=b'3' => world.plug(Some(usize::from(key - b'1'))),
                b'b' => {
                    if let Some(machine) = world.plugged {
                        let button = &mut world.machines[machine].button;
                        *button = !*button;
                    }
                }
                key => pressed.push(Ok(key)),
            }
        }
        world.round(&pressed);
        world.draw(&mut screen);
        let mut bytes = Bytes(Vec::new());
        screen.send(&mut bytes, BYTES);
        let mut out = std::io::stdout().lock();
        out.write_all(&bytes.0).map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
        drop(out);
        let next = Duration::from_millis(world.now + ROUND);
        std::thread::sleep(next.saturating_sub(started.elapsed()));
    }
}
