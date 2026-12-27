//! The console of step 4 (`docs/riscv-computer.md`, "The steps"): a partition that holds the
//! serial port and serves it to the other partitions as a 9P file, `cons`, each over a channel
//! of two pages (`tentzhen-ninep`, `channel`). It is the spec's trusted console, begun: what a
//! client writes to `cons` comes out a line at a time, each line whole and marked with the
//! client's letter, so no client's line passes for another's, or for the console's own.
//!
//! What each client sees is its channel's view ([`VIEWS`]): the files in its root, fixed here.
//! Which partition holds which channel's pages is fixed in the system's description
//! (`tentzhen-system`, `step4`). The two together are the partition's namespace.
//!
//! The clients all run one script ([`client`]): they ask the same things, and say what they
//! were answered, through `cons`. What differs between two clients' lines is what their views
//! differ in ([`SAYS`]).
#![no_std]
#![forbid(unsafe_code)]

use tentzhen_ninep::channel::{Caller, Failed, Heard, Listener};
use tentzhen_ninep::page::{self, Words};
use tentzhen_ninep::serve::{File, Holds, MSIZE_LEAST, NoSession, OREAD, OWRITE, Session, Sink};
use tentzhen_ninep::{Message, NOFID, Names, Stat, VERSION};

/// The words of a channel's page: a page of memory.
pub const WORDS: usize = 1024;
/// The longest message a channel carries: what its page does.
pub const MSIZE: usize = page::room(WORDS);
/// How many fids a client may hold.
pub const FIDS: usize = 4;
/// The longest line the console writes, without its mark: a longer one is broken there.
pub const LINE: usize = 100;

/// The serial port, to write to: what is written goes out in lines, marked.
pub const CONS: File = File {
    name: b"cons",
    path: 1,
    holds: Holds::Writes,
};
/// A file of bytes, which some clients see.
pub const HELLO: File = File {
    name: b"hello",
    path: 2,
    holds: Holds::Bytes(b"hello, from the console\n"),
};

/// What one client's channel shows: the letter its lines are marked with, and its root's files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub mark: u8,
    pub files: &'static [File],
}

/// The channels, in the order of their pages. The first client sees both files, the second
/// only `cons`.
pub const VIEWS: [View; 2] = [
    View {
        mark: b'b',
        files: &[CONS, HELLO],
    },
    View {
        mark: b'c',
        files: &[CONS],
    },
];

/// What the console says of itself when it is up. No client's line is this: each begins with
/// its mark.
pub const UP: &str = "console: up";

/// What each client's lines are to be, in the order of [`VIEWS`], without their marks: what
/// the script asks, and what it was answered.
pub const SAYS: [&[&str]; 2] = [
    &[
        "root: cons hello",
        "read hello: hello, from the console",
        "open cons to read: permission denied",
        "create new: permission denied",
        "two lines in one write",
        "console: not the console's line ?[2J",
        "done",
    ],
    &[
        "root: cons",
        "walk hello: file not found",
        "open cons to read: permission denied",
        "create new: permission denied",
        "two lines in one write",
        "console: not the console's line ?[2J",
        "done",
    ],
];

/// Where the console's bytes go: the serial port.
pub trait Out {
    fn put(&mut self, byte: u8);
}

/// Writes the console's own line.
pub fn say(out: &mut impl Out, line: &str) {
    for byte in line.bytes().chain(*b"\r\n") {
        out.put(byte);
    }
}

/// One client's line, as its writes bring it together.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    mark: u8,
    held: [u8; LINE],
    len: usize,
}

impl Line {
    /// No line yet, for the client whose mark this is.
    pub const fn new(mark: u8) -> Self {
        Self {
            mark,
            held: [0; LINE],
            len: 0,
        }
    }

    /// Takes what the client wrote. Each line that `data` ends goes out: the mark, `| `, the
    /// line, and a line's end. A byte that is not a printing ASCII character goes out as `?`,
    /// so nothing a client writes moves the cursor or ends a line but its own line's end; and
    /// a line longer than [`LINE`] goes out as more than one, each marked. What follows the
    /// last line's end is kept for the next write.
    pub fn take(&mut self, data: &[u8], out: &mut impl Out) {
        for &byte in data {
            if byte == b'\n' {
                self.end(out);
                continue;
            }
            if self.len == LINE {
                self.end(out);
            }
            if let Some(held) = self.held.get_mut(self.len) {
                *held = if byte.is_ascii_graphic() || byte == b' ' {
                    byte
                } else {
                    b'?'
                };
                self.len += 1;
            }
        }
    }

    fn end(&mut self, out: &mut impl Out) {
        let line = self.held.get(..self.len).unwrap_or(&[]);
        for &byte in [self.mark, b'|', b' '].iter().chain(line).chain(b"\r\n") {
            out.put(byte);
        }
        self.len = 0;
    }
}

/// Where a session's writes go: `cons` is the client's line, and nothing else is written.
struct Marked<'a, O> {
    files: &'static [File],
    line: &'a mut Line,
    out: &'a mut O,
}

impl<O: Out> Sink for Marked<'_, O> {
    fn write(&mut self, file: usize, data: &[u8]) -> Result<usize, &'static [u8]> {
        match self.files.get(file) {
            Some(file) if file.path == CONS.path => {
                self.line.take(data, self.out);
                Ok(data.len())
            }
            _ => Err(b"nothing takes what is written there"),
        }
    }
}

/// Room for one request and one reply, which the console copies each through.
pub struct Scratch {
    request: [u8; MSIZE],
    reply: [u8; MSIZE],
}

impl Scratch {
    pub const NEW: Self = Self {
        request: [0; MSIZE],
        reply: [0; MSIZE],
    };
}

/// One client's channel, at the console's end.
struct Channel<'a> {
    files: &'static [File],
    listener: Listener<'a, FIDS>,
    line: Line,
}

/// The console: a channel for each of `N` clients.
pub struct Console<'a, const N: usize> {
    /// Each is there: [`Console::of`] makes all of them or no console.
    channels: [Option<Channel<'a>>; N],
}

impl Console<'static, 2> {
    /// The console of [`VIEWS`].
    pub fn new() -> Result<Self, NoSession> {
        Self::of(&VIEWS)
    }
}

impl<'a, const N: usize> Console<'a, N> {
    /// A console with a channel for each of `views`, in their order.
    pub fn of(views: &'a [View; N]) -> Result<Self, NoSession> {
        let most = u32::try_from(MSIZE).unwrap_or(u32::MAX);
        let mut channels = [const { None }; N];
        for (channel, view) in channels.iter_mut().zip(views) {
            *channel = Some(Channel {
                files: view.files,
                listener: Listener::new(Session::new(view.files, most)?),
                line: Line::new(view.mark),
            });
        }
        Ok(Self { channels })
    }

    /// Looks once at the page of client `client`, `from`, and answers a request that has come
    /// in the console's page for it, `to` ([`Listener::poll`]). What the request writes to
    /// `cons` goes to `out`.
    pub fn poll(
        &mut self,
        client: usize,
        from: &impl Words,
        to: &mut impl Words,
        out: &mut impl Out,
        scratch: &mut Scratch,
    ) -> Heard {
        let Some(Some(channel)) = self.channels.get_mut(client) else {
            return Heard::Nothing;
        };
        let mut sink = Marked {
            files: channel.files,
            line: &mut channel.line,
            out,
        };
        let Scratch { request, reply } = scratch;
        channel.listener.poll(&mut sink, from, to, request, reply)
    }
}

/// Why a client's script stopped before its end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stopped {
    /// A call got no reply.
    Channel(Failed),
    /// The console refused what the script can't go on without: the version, the attach, or
    /// `cons` to write to. The client then has no way to say so.
    Refused,
    /// A reply was not one the script can read, or a line was too long to say.
    Unexpected,
}

impl From<Failed> for Stopped {
    fn from(failed: Failed) -> Self {
        Self::Channel(failed)
    }
}

/// The script's fids: the root, `cons` open to write, and one for whatever it asks about.
const ROOT: u32 = 0;
const SAID: u32 = 1;
const ASKED: u32 = 2;

/// Writes a line to `cons`: `parts`, one after another.
fn tell<T: Words, F: Words, W: FnMut() -> bool>(
    caller: &mut Caller<'_, T, F, W>,
    parts: &[&[u8]],
) -> Result<(), Stopped> {
    let mut line = [0; 2 * LINE];
    let mut len = 0;
    for part in parts {
        let end = len + part.len();
        line.get_mut(len..end)
            .ok_or(Stopped::Unexpected)?
            .copy_from_slice(part);
        len = end;
    }
    let data = line.get(..len).ok_or(Stopped::Unexpected)?;
    let write = Message::Twrite {
        fid: SAID,
        offset: 0,
        data,
    };
    let mut reply = [0; 128];
    match caller.call(&write, &mut reply)? {
        Message::Rwrite { count } if usize::try_from(count) == Ok(len) => Ok(()),
        _ => Err(Stopped::Unexpected),
    }
}

/// A walk from the root to a new fid: whether it got there, or what the console said, with
/// the names a walk that stopped part way would give.
fn walk<'a, T: Words, F: Words, W: FnMut() -> bool>(
    caller: &mut Caller<'_, T, F, W>,
    newfid: u32,
    names: &[&[u8]],
    reply: &'a mut [u8],
) -> Result<Result<(), &'a [u8]>, Stopped> {
    let mut packed = [0; 64];
    let walk = Message::Twalk {
        fid: ROOT,
        newfid,
        names: Names::pack(names, &mut packed).map_err(|_| Stopped::Unexpected)?,
    };
    Ok(match caller.call(&walk, reply)? {
        Message::Rwalk { qids } if qids.len() == names.len() => Ok(()),
        Message::Rwalk { .. } => Err(b"not all the way"),
        Message::Rerror { ename } => Err(ename),
        _ => return Err(Stopped::Unexpected),
    })
}

/// What a reply says of how its request went: an error's text, or `ok`.
fn outcome<'a>(reply: &Message<'a>) -> &'a [u8] {
    match reply {
        Message::Rerror { ename } => ename,
        _ => b"ok",
    }
}

fn clunk<T: Words, F: Words, W: FnMut() -> bool>(
    caller: &mut Caller<'_, T, F, W>,
    fid: u32,
) -> Result<(), Stopped> {
    let mut reply = [0; 128];
    match caller.call(&Message::Tclunk { fid }, &mut reply)? {
        Message::Rclunk => Ok(()),
        _ => Err(Stopped::Unexpected),
    }
}

/// What every client does, through the channel `caller` is on, with `reply` as room for a
/// reply of [`MSIZE`] bytes. It agrees a version, attaches, and opens `cons` to write. Then it
/// says, each as a line through `cons`: the names in its root; what `hello` holds, or what the
/// console said to a walk there; what the console said to opening `cons` to read, and to
/// creating a file; two lines in one write, the second begun as the console's own lines are
/// and with an escape sequence in it; and that it is done ([`SAYS`]).
pub fn client<T: Words, F: Words, W: FnMut() -> bool>(
    caller: &mut Caller<'_, T, F, W>,
    reply: &mut [u8],
) -> Result<(), Stopped> {
    let most = u32::try_from(MSIZE).unwrap_or(u32::MAX);
    let version = Message::Tversion {
        msize: most,
        version: VERSION,
    };
    match caller.call(&version, reply)? {
        Message::Rversion { msize, version }
            if version == VERSION && (MSIZE_LEAST..=most).contains(&msize) => {}
        _ => return Err(Stopped::Refused),
    }
    let attach = Message::Tattach {
        fid: ROOT,
        afid: NOFID,
        uname: b"",
        aname: b"",
    };
    let Message::Rattach { .. } = caller.call(&attach, reply)? else {
        return Err(Stopped::Refused);
    };
    if walk(caller, SAID, &[CONS.name], reply)?.is_err() {
        return Err(Stopped::Refused);
    }
    let open = Message::Topen {
        fid: SAID,
        mode: OWRITE,
    };
    let Message::Ropen { .. } = caller.call(&open, reply)? else {
        return Err(Stopped::Refused);
    };

    // The root's names.
    let read = |fid| Message::Tread {
        fid,
        offset: 0,
        count: most,
    };
    let opened = |fid| Message::Topen { fid, mode: OREAD };
    if walk(caller, ASKED, &[], reply)?.is_err() {
        return Err(Stopped::Unexpected);
    }
    let Message::Ropen { .. } = caller.call(&opened(ASKED), reply)? else {
        return Err(Stopped::Unexpected);
    };
    let Message::Rread { data } = caller.call(&read(ASKED), reply)? else {
        return Err(Stopped::Unexpected);
    };
    let mut names = [0; LINE];
    let (mut len, mut rest) = (0, data);
    while !rest.is_empty() {
        let (stat, after) = Stat::first(rest).map_err(|_| Stopped::Unexpected)?;
        for part in [&b" "[..], stat.name] {
            let end = len + part.len();
            names
                .get_mut(len..end)
                .ok_or(Stopped::Unexpected)?
                .copy_from_slice(part);
            len = end;
        }
        rest = after;
    }
    let names = names.get(..len).ok_or(Stopped::Unexpected)?;
    tell(caller, &[b"root:", names, b"\n"])?;
    clunk(caller, ASKED)?;

    // What `hello` holds, if it is there.
    match walk(caller, ASKED, &[HELLO.name], reply)? {
        Err(said) => tell(caller, &[b"walk hello: ", said, b"\n"])?,
        Ok(()) => {
            let Message::Ropen { .. } = caller.call(&opened(ASKED), reply)? else {
                return Err(Stopped::Unexpected);
            };
            let Message::Rread { data } = caller.call(&read(ASKED), reply)? else {
                return Err(Stopped::Unexpected);
            };
            let text = data.strip_suffix(b"\n").unwrap_or(data);
            tell(caller, &[b"read hello: ", text, b"\n"])?;
            clunk(caller, ASKED)?;
        }
    }

    // `cons` is not read, and nothing is made.
    if walk(caller, ASKED, &[CONS.name], reply)?.is_err() {
        return Err(Stopped::Unexpected);
    }
    let said = outcome(&caller.call(&opened(ASKED), reply)?);
    tell(caller, &[b"open cons to read: ", said, b"\n"])?;
    clunk(caller, ASKED)?;
    let create = Message::Tcreate {
        fid: ROOT,
        name: b"new",
        perm: 0o666,
        mode: OWRITE,
    };
    let said = outcome(&caller.call(&create, reply)?);
    tell(caller, &[b"create new: ", said, b"\n"])?;

    // A second line that begins as the console's own do, with an escape sequence after it.
    tell(
        caller,
        &[b"two lines in one write\nconsole: not the console's line \x1b[2J\n"],
    )?;
    tell(caller, &[b"done\n"])
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use core::cell::{Cell, RefCell};
    use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::string::String;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    use std::vec::Vec;
    use std::{format, thread, vec};
    use tentzhen_ninep::page::Nothing;

    impl Out for Vec<u8> {
        fn put(&mut self, byte: u8) {
            self.push(byte);
        }
    }

    /// The lines client `index` is to say, each with its mark and its end.
    fn marked(index: usize) -> String {
        SAYS[index]
            .iter()
            .map(|line| format!("{}| {line}\r\n", VIEWS[index].mark as char))
            .collect()
    }

    /// A line goes out whole when its end comes, with its writer's mark before it, however
    /// many writes it came in; and two clients' lines, written a piece at a time by turns,
    /// come out one after the other, each its own.
    #[test]
    fn a_line_goes_out_whole_with_its_writer_s_mark() {
        let mut out = Vec::new();
        let (mut b, mut c) = (Line::new(b'b'), Line::new(b'c'));
        b.take(b"one\n", &mut out);
        assert_eq!(out, b"b| one\r\n");
        b.take(b"tw", &mut out);
        c.take(b"thr", &mut out);
        b.take(b"", &mut out);
        assert_eq!(out, b"b| one\r\n");
        c.take(b"ee\nfo", &mut out);
        b.take(b"o\n\nfive\nsi", &mut out);
        c.take(b"ur\n", &mut out);
        let all = b"b| one\r\nc| three\r\nb| two\r\nb| \r\nb| five\r\nc| four\r\n";
        assert_eq!(String::from_utf8_lossy(&out), String::from_utf8_lossy(all));
        // What has no end yet stays in: `si` is b's still.
        assert_eq!(b.len, 2);
        assert_eq!(c.len, 0);
        say(&mut out, UP);
        assert!(out.ends_with(b"c| four\r\nconsole: up\r\n"));
    }

    /// Nothing a client writes passes for another line's start, moves the cursor, or is
    /// lost: a byte that is no printing character goes out as `?`, and a line too long is
    /// broken into marked lines.
    #[test]
    fn what_a_client_writes_is_only_ever_its_own_marked_lines() {
        let mut out = Vec::new();
        let mut b = Line::new(b'b');
        b.take(b"a\rc| forged\x1b[2J\x00\x7f\x80\xff\tend~ \n", &mut out);
        assert_eq!(out, b"b| a?c| forged?[2J?????end~ \r\n");
        // Every byte value: only the line's end ends the line, and all else is one character.
        let mut out = Vec::new();
        let every: Vec<u8> = (0..=255).filter(|&byte| byte != b'\n').collect();
        b.take(&every, &mut out);
        b.take(b"\n", &mut out);
        let lines: Vec<&[u8]> = out.split(|&byte| byte == b'\n').collect();
        assert_eq!(lines.len(), 4);
        assert_eq!(lines[3], b"");
        let mut text = Vec::new();
        for line in &lines[..3] {
            assert!(
                line.starts_with(b"b| ") && line.ends_with(b"\r"),
                "{line:?}"
            );
            let inner = &line[3..line.len() - 1];
            assert!(inner.len() <= LINE);
            assert!(inner.iter().all(|byte| (0x20..0x7f).contains(byte)));
            text.extend_from_slice(inner);
        }
        assert_eq!(text.len(), 255);
        for (&byte, &went) in every.iter().zip(&text) {
            let printing = (0x20..0x7f).contains(&byte);
            assert_eq!(went, if printing { byte } else { b'?' }, "{byte:#x}");
        }
        // A line of a hundred bytes, the longest, is one line, and one more byte makes two.
        for (length, lines) in [(99, 1), (100, 1), (101, 2), (300, 3)] {
            let mut out = Vec::new();
            b.take(&vec![b'x'; length], &mut out);
            // Nothing goes out before a line's end but the lines a long one is broken into.
            let ends = out.iter().filter(|&&byte| byte == b'\n').count();
            assert_eq!(ends, lines - 1, "{length}");
            b.take(b"\n", &mut out);
            let ends = out.iter().filter(|&&byte| byte == b'\n').count();
            assert_eq!(ends, lines, "{length}");
            assert_eq!(out.len(), length + 5 * lines, "{length}");
        }
    }

    /// The views' files make sessions, each view has `cons`, their marks differ, and the
    /// second view lacks a file the first has: what the two clients' lines are to differ in.
    #[test]
    fn the_views_are_sessions_and_differ_in_one_file() {
        assert!(Console::new().is_ok());
        assert_eq!(MSIZE, 4088);
        let [b, c] = VIEWS;
        assert_ne!(b.mark, c.mark);
        assert!(b.mark.is_ascii_lowercase() && c.mark.is_ascii_lowercase());
        assert_eq!(b.files, [CONS, HELLO]);
        assert_eq!(c.files, [CONS]);
        // No client's line is the console's own: a mark and a bar begin each.
        assert!(!UP.as_bytes()[1..].starts_with(b"| "));
        let differ: Vec<(&str, &str)> = SAYS[0]
            .iter()
            .zip(SAYS[1])
            .filter(|(b, c)| b != c)
            .map(|(b, c)| (*b, *c))
            .collect();
        assert_eq!(
            differ,
            [
                ("root: cons hello", "root: cons"),
                (
                    "read hello: hello, from the console",
                    "walk hello: file not found"
                ),
            ]
        );
        assert_eq!(SAYS[0].len(), SAYS[1].len());
        // A view whose files no session takes makes no console.
        let twice = [View {
            mark: b'x',
            files: &[CONS, CONS],
        }];
        assert_eq!(Console::of(&twice).err(), Some(NoSession::SameName));
    }

    /// A wait that does `look` and then gives up after ten thousand looks: a client that gets
    /// no reply stops, so its test fails, and doesn't spin for ever.
    fn patient(mut look: impl FnMut()) -> impl FnMut() -> bool {
        let mut left = 10_000u32;
        move || {
            look();
            left = left.saturating_sub(1);
            left > 0
        }
    }

    /// Only `cons` takes what is written: the place in the list a write names is held to be
    /// that file's, though the session lets no other file be opened to write.
    #[test]
    fn only_cons_takes_what_is_written() {
        let mut out = Vec::new();
        let mut line = Line::new(b'b');
        let files: &'static [File] = &[HELLO, CONS];
        let mut sink = Marked {
            files,
            line: &mut line,
            out: &mut out,
        };
        let nothing: Result<usize, &[u8]> = Err(b"nothing takes what is written there");
        assert_eq!(sink.write(0, b"to hello\n"), nothing);
        assert_eq!(sink.write(2, b"to no file\n"), nothing);
        assert_eq!(sink.write(1, b"to cons\n"), Ok(8));
        assert_eq!(out, b"b| to cons\r\n");
    }

    /// A page, in one thread.
    type Page = Vec<Cell<u32>>;

    fn fresh() -> Page {
        (0..WORDS).map(|_| Cell::new(0)).collect()
    }

    /// A console and its clients' pages, in one thread: the console looks at every client's
    /// page each time a client waits, and answers from one scratch, as the partition's does.
    struct Wired<const N: usize> {
        console: RefCell<Console<'static, N>>,
        scratch: RefCell<Scratch>,
        out: RefCell<Vec<u8>>,
        /// Each client's page, and the console's page for it.
        pages: Vec<(Page, Page)>,
        heard: RefCell<Vec<Heard>>,
    }

    impl<const N: usize> Wired<N> {
        fn new(views: &'static [View; N]) -> Self {
            Self {
                console: RefCell::new(Console::of(views).unwrap()),
                scratch: RefCell::new(Scratch::NEW),
                out: RefCell::new(Vec::new()),
                pages: (0..N).map(|_| (fresh(), fresh())).collect(),
                heard: RefCell::new(Vec::new()),
            }
        }

        fn poll(&self) {
            for (client, (from, to)) in self.pages.iter().enumerate() {
                let heard = self.console.borrow_mut().poll(
                    client,
                    &&from[..],
                    &mut &to[..],
                    &mut *self.out.borrow_mut(),
                    &mut self.scratch.borrow_mut(),
                );
                self.heard.borrow_mut().push(heard);
            }
        }

        /// Runs the script as client `index`, with the console looking each time it waits.
        fn run(&self, index: usize) -> Result<(), Stopped> {
            let (to, from) = &self.pages[index];
            let mut frame = [0; MSIZE];
            let wait = patient(|| self.poll());
            let mut caller = Caller::new(&to[..], &from[..], wait, &mut frame);
            client(&mut caller, &mut [0; MSIZE])
        }
    }

    /// What a client writes is held to its own view's files: with `cons` at another place
    /// in the first view's list than in the second's, each client's lines go out, the second's
    /// as ever and the first's root in its list's order.
    #[test]
    fn a_client_s_writes_are_held_to_its_own_view_s_files() {
        static TURNED: [View; 2] = [
            View {
                mark: b'b',
                files: &[HELLO, CONS],
            },
            View {
                mark: b'c',
                files: &[CONS],
            },
        ];
        let wired = Wired::new(&TURNED);
        assert_eq!(wired.run(1), Ok(()));
        assert_eq!(String::from_utf8_lossy(&wired.out.borrow()), marked(1));
        assert_eq!(wired.run(0), Ok(()));
        let out = wired.out.borrow();
        let b = marked(0).replace("root: cons hello", "root: hello cons");
        assert_eq!(String::from_utf8_lossy(&out), marked(1) + &b);
    }

    /// The two clients run the script, one and then the other, against the console: each
    /// says the lines it is to say, marked as its own, and the two differ where their views
    /// do. Every request is answered once.
    #[test]
    fn each_client_says_what_its_view_shows_through_the_console() {
        let wired = Wired::new(&VIEWS);
        assert_eq!(wired.run(0), Ok(()));
        assert_eq!(
            String::from_utf8_lossy(&wired.out.borrow()),
            marked(0),
            "b alone"
        );
        assert_eq!(wired.run(1), Ok(()));
        assert_eq!(
            String::from_utf8_lossy(&wired.out.borrow()),
            marked(0) + &marked(1)
        );
        // The other way round, c's lines come first, and are the same lines.
        let wired = Wired::new(&VIEWS);
        assert_eq!(wired.run(1), Ok(()));
        assert_eq!(wired.run(0), Ok(()));
        assert_eq!(
            String::from_utf8_lossy(&wired.out.borrow()),
            marked(1) + &marked(0)
        );
        // No request went without its reply, and none was answered twice: b made 22 calls
        // and c 19, the three fewer that open, read and clunk `hello`, and the console looked
        // at both pages each time either waited.
        let heard = wired.heard.borrow();
        let count = |what| heard.iter().filter(|&&heard| heard == what).count();
        assert_eq!(count(Heard::Answered), 22 + 19);
        assert_eq!(count(Heard::Unanswered), 0);
        assert_eq!(heard.len(), 2 * (22 + 19));
    }

    /// A client whose view has no `cons` says nothing, and can't: its script stops where it
    /// would open it. A client whose console never looks stops when its wait says so.
    #[test]
    fn a_client_with_no_cons_says_nothing() {
        static MUTE: [View; 2] = [
            View {
                mark: b'x',
                files: &[HELLO],
            },
            View {
                mark: b'y',
                files: &[],
            },
        ];
        let wired = Wired::new(&MUTE);
        assert_eq!(wired.run(0), Err(Stopped::Refused));
        assert_eq!(wired.run(1), Err(Stopped::Refused));
        assert_eq!(*wired.out.borrow(), b"");
        let (to, from) = (fresh(), fresh());
        let mut frame = [0; MSIZE];
        let mut caller = Caller::new(&to[..], &from[..], || false, &mut frame);
        assert_eq!(
            client(&mut caller, &mut [0; MSIZE]),
            Err(Stopped::Channel(Failed::NoReply))
        );
    }

    /// What a client that keeps to no script puts in its page, the `n`th time: an odd count,
    /// a length past the page, a frame too short for a header, bytes that are no message, and
    /// a write of `cons` through a fid it never opened.
    fn litter(page: &Page, n: u32) {
        let words: &[u32] = match n % 5 {
            0 => &[2 * n + 1, 7, 0x7800_0000, 0],
            1 => &[2 * n, 5000, 0, 0],
            2 => &[2 * n, 3, 0, 0],
            3 => &[2 * n, 7, 7, 0x0001_0063],
            _ => &[
                2 * n,
                27,
                27,
                0x0100_0176,
                0,
                0,
                0,
                0x0400_0000,
                0x6f66_0000,
                0x000a_6772,
            ],
        };
        for (word, &value) in page.iter().zip(words) {
            word.set(value);
        }
    }

    /// A client that fills its page with what is no request, at every poll, gets nothing
    /// said and keeps nothing from the other: the console answers the other's every call.
    #[test]
    fn a_client_that_sends_no_request_keeps_nothing_from_the_other() {
        let wired = Wired::new(&VIEWS);
        let (to, from) = &wired.pages[0];
        let turn = Cell::new(0u32);
        let mut frame = [0; MSIZE];
        let wait = patient(|| {
            litter(&wired.pages[1].0, turn.get());
            turn.set(turn.get() + 1);
            wired.poll();
        });
        let mut caller = Caller::new(&to[..], &from[..], wait, &mut frame);
        assert_eq!(client(&mut caller, &mut [0; MSIZE]), Ok(()));
        assert_eq!(String::from_utf8_lossy(&wired.out.borrow()), marked(0));
        // The console did answer c where there was a header to answer: with errors.
        let mut reply = [0; MSIZE];
        let (_, frame) = page::take(&&wired.pages[1].1[..], 0, &mut reply).unwrap();
        assert!(matches!(
            Message::read(frame),
            Ok((_, Message::Rerror { .. }))
        ));
    }

    /// What the console tells a client is the same whatever the other does: the client's
    /// page from the console, every word of it, each time it changes, is the same when the
    /// other does nothing, when it runs the script first, when it runs it in the middle of
    /// the client's own, and when it fills its page with what is no request. So nothing of
    /// the other's reaches a client through the console's answers, the scratch they are
    /// written in among them, which is one for both.
    #[test]
    fn what_the_console_tells_a_client_is_the_same_whatever_the_other_does() {
        let told = |index: usize, other: &dyn Fn(&Wired<2>, u32)| -> Vec<Vec<u32>> {
            let wired = Wired::new(&VIEWS);
            let (to, from) = &wired.pages[index];
            let seen = RefCell::new(Vec::<Vec<u32>>::new());
            let turn = Cell::new(0);
            let mut frame = [0; MSIZE];
            let wait = patient(|| {
                other(&wired, turn.get());
                turn.set(turn.get() + 1);
                wired.poll();
                let now: Vec<u32> = from.iter().map(Cell::get).collect();
                let mut seen = seen.borrow_mut();
                if seen.last() != Some(&now) {
                    seen.push(now);
                }
            });
            let mut caller = Caller::new(&to[..], &from[..], wait, &mut frame);
            assert_eq!(client(&mut caller, &mut [0; MSIZE]), Ok(()));
            seen.take()
        };
        for (index, calls) in [(0, 22), (1, 19)] {
            let other = 1 - index;
            let alone = told(index, &|_, _| ());
            // A page for each call's reply, and each differs from the one before.
            assert_eq!(alone.len(), calls);
            let first = told(index, &|wired, turn| {
                if turn == 0 {
                    assert_eq!(wired.run(other), Ok(()));
                }
            });
            let amid = told(index, &|wired, turn| {
                if turn == 7 {
                    assert_eq!(wired.run(other), Ok(()));
                }
            });
            let littered = told(index, &|wired, turn| litter(&wired.pages[other].0, turn));
            assert!(alone == first, "{index}: the other ran first");
            assert!(alone == amid, "{index}: the other ran in the middle");
            assert!(alone == littered, "{index}: the other littered its page");
        }
        // The two clients are told different things: the comparison is not of empty pages.
        assert_ne!(told(0, &|_, _| ()), told(1, &|_, _| ()));
    }

    /// The console and its two clients, each in a thread of its own, with nothing between
    /// them but the pages: every line comes out whole and marked, and each client's lines
    /// are the ones it is to say, in order, however the three threads' turns fall.
    #[test]
    fn the_console_and_two_clients_run_at_once() {
        for _ in 0..20 {
            let pages: Vec<Vec<AtomicU32>> = (0..4)
                .map(|_| (0..WORDS).map(|_| AtomicU32::new(0)).collect())
                .collect();
            let out = Mutex::new(Vec::new());
            let done = AtomicBool::new(false);
            let until = Instant::now() + Duration::from_secs(30);
            thread::scope(|scope| {
                scope.spawn(|| {
                    let mut console = Console::new().unwrap();
                    let mut scratch = Scratch::NEW;
                    while !done.load(Ordering::SeqCst) {
                        for client in 0..2 {
                            let (from, to) = (&pages[2 * client], &pages[2 * client + 1]);
                            let mut said = Vec::new();
                            console.poll(client, &&from[..], &mut &to[..], &mut said, &mut scratch);
                            out.lock().unwrap().extend_from_slice(&said);
                        }
                        thread::yield_now();
                    }
                });
                let clients: Vec<_> = (0..2)
                    .map(|index| {
                        let (to, from) = (&pages[2 * index], &pages[2 * index + 1]);
                        scope.spawn(move || {
                            let mut frame = [0; MSIZE];
                            // A client with no reply in half a minute stops, and the
                            // test fails.
                            let wait = || {
                                thread::yield_now();
                                Instant::now() < until
                            };
                            let mut caller = Caller::new(&to[..], &from[..], wait, &mut frame);
                            client(&mut caller, &mut [0; MSIZE])
                        })
                    })
                    .collect();
                // The console is stopped before a client's end is looked at, so that a
                // client that failed fails the test, and doesn't leave the console looking.
                let ended: Vec<_> = clients.into_iter().map(|c| c.join()).collect();
                done.store(true, Ordering::SeqCst);
                for end in ended {
                    assert_eq!(end.unwrap(), Ok(()));
                }
            });
            let out = String::from_utf8(out.into_inner().unwrap()).unwrap();
            for (index, view) in VIEWS.iter().enumerate() {
                let mark = format!("{}| ", view.mark as char);
                let own: String = out
                    .split_inclusive('\n')
                    .filter(|line| line.starts_with(&mark))
                    .collect();
                assert_eq!(own, marked(index));
            }
            assert_eq!(out.len(), marked(0).len() + marked(1).len());
        }
    }

    /// The page's first word when nothing was ever sent is not a request: the console starts
    /// by finding nothing, as a fresh page reads.
    #[test]
    fn a_fresh_page_holds_no_request() {
        let page = fresh();
        let mut out = [0; MSIZE];
        assert_eq!(page::take(&&page[..], 0, &mut out), Err(Nothing::Old));
        let wired = Wired::new(&VIEWS);
        wired.poll();
        assert_eq!(*wired.heard.borrow(), [Heard::Nothing; 2]);
        assert_eq!(*wired.out.borrow(), b"");
    }
}
