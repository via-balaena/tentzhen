//! The brain and the pretend machines, in this terminal: `cargo run -p tentzhen-menu --example
//! play`. Every part runs here in one program, in real time, a round each 12 ms.
//!
//! The digits, `b`, the capital letters and Ctrl-C are your own hands, and what the pretend person
//! on the massage table does. The brain never sees them. The last line is what you would see and it
//! can't: where the person's lines really are, and what the judge says.
//!
//! `play fast` goes ten times as fast.

use std::io::{Read, Write};
use std::process::Command;
use std::sync::mpsc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tentzhen_massage::body::{Body, Make, Point};
use tentzhen_massage::room::Room;
use tentzhen_menu::screen::{HEIGHT, Out, Screen};
use tentzhen_menu::world::{ROUND, TABLE, World};

const HANDS: &str = "your hands:  1 slider  2 plotter  3 a stranger  4 massage table  0 unplug\r\n             \
                     b stop button in or out   Ctrl-C quit\r\n\
                     on the table:  L someone lies down  U they get up  S they shift  C cough\r\n               \
                     Q light squeeze of the bulb  H hard one  R reset the table\r\n\
                     its map:  A B hands on  a b hands over  : touched  + a minute  x kept off";
/// How hard the bulb is squeezed when nobody squeezes it, lightly, and hard, in pascals, and for
/// how many rounds.
const BULB: [i32; 3] = [2_000, 8_000, 30_000];
const SQUEEZE: u32 = 40;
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
        println!("\x1b[?25h\x1b[{};1H", HEIGHT + 9);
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

/// Someone, made up from a number.
fn someone(mut number: u32) -> Make {
    Make::thrown(|below| {
        number = number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (number >> 8) % below
    })
}

/// What you see of the table, and the brain can't.
fn seen(room: &Room) -> String {
    if !room.body.here {
        return "you see: an empty table".into();
    }
    let (hips, middle) = room.body.over(Point { up: 0, out: 0 });
    let mm = |at: i32| f64::from(at) / 1_000.0;
    let mut harms = room.judge.harms().map(|(harm, _)| format!("{harm:?}"));
    let harm = harms.next().unwrap_or("no harm".into());
    format!(
        "you see: hips' edge at {:.0} mm, neck's at {:.0}, spine at {:.0}; {harm}",
        mm(hips),
        mm(hips + 500_000),
        mm(middle),
    )
}

fn main() -> Result<(), String> {
    let fast = match std::env::args().nth(1).as_deref() {
        None => 1,
        Some("fast") => 10,
        Some(other) => return Err(format!("only `fast` can be said, not {other}")),
    };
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
    let mut room = Room::new(someone(number), number);
    room.body.here = false;
    world.room = Some(room);
    let (mut people, mut squeezed, mut said) = (number, 0, String::new());
    let mut screen = Screen::new();
    let started = Instant::now();
    loop {
        let mut pressed = Vec::new();
        for key in keys.try_iter() {
            match key {
                0x03 => return Ok(()),
                b'0' => world.plug(None),
                b'1'..=b'4' => world.plug(Some(usize::from(key - b'1'))),
                b'b' => {
                    // The table's own is the bulb.
                    let machine = world.plugged.filter(|machine| *machine != TABLE);
                    if let Some(machine) = machine {
                        let button = &mut world.machines[machine].button;
                        *button = !*button;
                    }
                }
                b'L' | b'U' | b'S' | b'C' | b'Q' | b'H' | b'R' => {
                    let Some(room) = &mut world.room else {
                        continue;
                    };
                    people = people.wrapping_mul(69_069).wrapping_add(1);
                    match key {
                        b'L' if !room.body.here => room.body = Body::new(someone(people)),
                        b'U' => room.body.gets_up(),
                        b'S' => {
                            // From one to four centimetres up or down.
                            let far = i32::try_from(people >> 16).unwrap_or(0) % 30_000 + 10_000;
                            let up = if people & 1 << 9 == 0 { far } else { -far };
                            room.body.shifts(Point { up, out: 0 });
                        }
                        b'C' => room.body.coughs(),
                        b'Q' => {
                            room.table.squeezed(BULB[1]);
                            squeezed = SQUEEZE;
                        }
                        b'H' => {
                            room.table.squeezed(BULB[2]);
                            squeezed = SQUEEZE;
                        }
                        b'R' => room.table.reset(),
                        _ => {}
                    }
                }
                key => pressed.push(Ok(key)),
            }
        }
        for turn in 0..fast {
            // A key counts once.
            world.round(if turn == 0 { &pressed } else { &[] });
            squeezed = u32::saturating_sub(squeezed, 1);
            if squeezed == 0
                && let Some(room) = &mut world.room
            {
                room.table.squeezed(BULB[0]);
            }
        }
        world.draw(&mut screen);
        let mut bytes = Bytes(Vec::new());
        screen.send(&mut bytes, BYTES);
        let mut out = std::io::stdout().lock();
        out.write_all(&bytes.0).map_err(|e| e.to_string())?;
        let sees = match (&world.room, world.plugged) {
            (Some(room), Some(TABLE)) => seen(room),
            _ => String::new(),
        };
        if sees != said {
            // The screen's own cursor is put back, since it goes by where it left it.
            write!(out, "\x1b7\x1b[{};1H\x1b[K{sees}\x1b8", HEIGHT + 8)
                .map_err(|e| e.to_string())?;
            said = sees;
        }
        out.flush().map_err(|e| e.to_string())?;
        drop(out);
        let next = Duration::from_millis(world.now / fast + ROUND);
        std::thread::sleep(next.saturating_sub(started.elapsed()));
    }
}
