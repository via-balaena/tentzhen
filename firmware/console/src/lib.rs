//! The console of step 4 (`docs/riscv-computer.md`, "The steps"): a partition that holds the
//! serial port and serves it to the other partitions as a 9P file, `cons`, each over a channel
//! of two pages (`tentzhen-ninep`, `channel`). It is the spec's trusted console, begun: what a
//! client writes to `cons` comes out a line at a time, each line whole and marked with the
//! client's letter, so no client's line passes for another's, or for the console's own.
//!
//! What each client sees is its channel's view ([`View`]): the letter its lines are marked
//! with, and which of the console's files ([`FILES`]) are in its root. The console is told its
//! views in one word ([`Views::from_word`]), which the system's description sets
//! (`tentzhen-system`, `step4`), as it fixes which partition holds which channel's pages. The
//! two together are the partition's namespace, and neither is in this program.
//!
//! The clients all run one script ([`client`]): each says the letter it was told is its
//! partition's, asks the same things, and says what it was answered, through `cons`. What
//! differs between two clients' lines is their letters and what their views differ in
//! ([`says`]).
#![no_std]
#![forbid(unsafe_code)]

use tentzhen_ninep::channel::{Caller, Failed, Heard, Listener};
use tentzhen_ninep::page::{self, Words};
use tentzhen_ninep::serve::{File, Holds, MSIZE_LEAST, NoSession, OREAD, OWRITE, Session, Sink};
use tentzhen_ninep::{HEADER, Message, NOFID, Names, Stat, VERSION};

/// The words of a channel's page: a page of memory.
pub const WORDS: usize = 1024;
/// The longest message a channel carries: what its page does.
pub const MSIZE: usize = page::room(WORDS);
/// How many fids a client may hold.
pub const FIDS: usize = 4;
/// The columns of the narrowest terminal on which a client's line keeps to one row.
pub const COLUMNS: usize = 80;
/// What the console puts after a client's letter, before its line.
const BAR: [u8; 2] = *b"| ";
/// The longest line the console writes, without its mark: a longer one is broken there, so that
/// no line reaches a row's last column, and a terminal of [`COLUMNS`] columns or more never
/// begins a row with what a client wrote.
pub const LINE: usize = COLUMNS - 1 - (1 + BAR.len());
/// The most bytes one request puts out: a write's data can be lines' ends, each of which puts
/// out a line of nothing, five bytes with its mark; and before them goes what was kept, a whole
/// line, which a write whose first byte is no line's end breaks, for that byte more.
pub const PUT_MOST: usize = (MSIZE - WRITE_REQUEST) * (1 + BAR.len() + 2) + LINE + 1;
/// The bytes a write has before its data: a header, fid\[4\], offset\[8\] and count\[4\].
const WRITE_REQUEST: usize = HEADER + 4 + 8 + 4;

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

/// The console's files, in the order of their bits in a view ([`Views::from_word`]).
pub const FILES: [File; 2] = [CONS, HELLO];

/// How many bits of a views word are one channel's: its low byte is the channel's mark, and
/// its high byte has bit `i` set if the channel shows file `i` of [`FILES`].
pub const VIEW_BITS: u32 = 16;
// A view's high byte has a bit for each file.
const _: () = assert!(FILES.len() <= 8);

/// What one client's channel shows: the letter its lines are marked with, and its root's files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    mark: u8,
    files: [File; FILES.len()],
    shown: usize,
}

impl View {
    /// The letter the channel's lines are marked with: a lowercase letter or a digit.
    pub fn mark(&self) -> u8 {
        self.mark
    }

    /// The files in the channel's root, in the order of [`FILES`].
    pub fn files(&self) -> &[File] {
        self.files.get(..self.shown).unwrap_or(&[])
    }
}

/// Why a word is no console's views ([`Views::from_word`]): which channel it is wrong of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoViews {
    /// The channel's mark is no lowercase letter or digit.
    Mark(usize),
    /// The channel's mark is an earlier channel's too.
    Shared(usize),
    /// The channel shows a file the console has none of.
    File(usize),
    /// The word says something past its last channel, which is this one.
    Past(usize),
}

/// What each of a console's `N` channels shows, in the order of their pages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Views<const N: usize>([View; N]);

impl<const N: usize> Views<N> {
    // A word has room for each channel's bits.
    const FIT: () = assert!(N > 0 && N <= (u64::BITS / VIEW_BITS) as usize);

    /// The views `word` says: channel `i`'s are its [`VIEW_BITS`] bits from bit
    /// `i * VIEW_BITS`. A word is refused that gives a channel a mark that is no lowercase
    /// letter or digit, or the mark of a channel before it, so that no two clients' lines
    /// are marked alike; or a file the console has none of; or that has a bit set past its
    /// last channel's.
    pub fn from_word(word: u64) -> Result<Self, NoViews> {
        let () = Self::FIT;
        let none = View {
            mark: 0,
            files: FILES,
            shown: 0,
        };
        let mut views = [none; N];
        let mut rest = word;
        for channel in 0..N {
            let [mark, shows] = [rest & 0xff, (rest >> 8) & 0xff].map(|b| b.to_le_bytes()[0]);
            rest = rest.checked_shr(VIEW_BITS).unwrap_or(0);
            if !(mark.is_ascii_lowercase() || mark.is_ascii_digit()) {
                return Err(NoViews::Mark(channel));
            }
            let before = views.get(..channel).unwrap_or(&[]);
            if before.iter().any(|view| view.mark == mark) {
                return Err(NoViews::Shared(channel));
            }
            let mut view = View { mark, ..none };
            for (bit, file) in FILES.iter().enumerate() {
                if shows & (1 << bit) != 0
                    && let Some(slot) = view.files.get_mut(view.shown)
                {
                    *slot = *file;
                    view.shown += 1;
                }
            }
            if u32::from(shows) >> FILES.len() != 0 {
                return Err(NoViews::File(channel));
            }
            if let Some(slot) = views.get_mut(channel) {
                *slot = view;
            }
        }
        if rest != 0 {
            return Err(NoViews::Past(N - 1));
        }
        Ok(Self(views))
    }

    /// The views, in the order of their channels.
    pub fn each(&self) -> &[View; N] {
        &self.0
    }
}

/// The word [`Views::from_word`] reads as channels that each have a mark and show the files
/// of those names, in `views`' order: nothing if a name is no file's of [`FILES`] or is given
/// twice, or if there are more channels than a word has room for. It doesn't look at the
/// marks, which `from_word` does.
pub fn views_word(views: &[(u8, &[&str])]) -> Option<u64> {
    let mut word = 0;
    for (channel, (mark, names)) in views.iter().enumerate() {
        let mut shows = 0u64;
        for name in *names {
            let bit = FILES.iter().position(|file| file.name == name.as_bytes())?;
            if shows & (1 << bit) != 0 {
                return None;
            }
            shows |= 1 << bit;
        }
        let at = u32::try_from(channel).ok()?.checked_mul(VIEW_BITS)?;
        let bits = u64::from(*mark) | (shows << 8);
        word |= bits.checked_shl(at)?;
    }
    Some(word)
}

/// What the console says of itself when it is up. No client's line is this: each begins with
/// its mark and a bar.
pub const UP: &str = "console: up";

/// What a client's first line begins with: its partition's letter follows, as the client was
/// told it.
pub const NAME: &str = "name: ";

/// What a client's lines after its first are to be, without their marks: what the script
/// asks, and what it was answered. First for a view that shows `cons` and `hello`, then for
/// one that shows `cons` alone ([`says`]).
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

/// Which of [`SAYS`] a client whose view shows `files` is to say after its first line. A
/// client whose view doesn't show `cons` says nothing.
pub fn says(files: &[File]) -> Option<&'static [&'static str]> {
    let shows = |file: &File| files.iter().any(|shown| shown.path == file.path);
    match (shows(&CONS), shows(&HELLO)) {
        (true, true) => SAYS.first().copied(),
        (true, false) => SAYS.get(1).copied(),
        (false, _) => None,
    }
}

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
    /// last line's end is kept for the next write, or for [`Line::close`].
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

    /// Ends the line that has been begun, if one has: what is kept goes out as a line.
    pub fn close(&mut self, out: &mut impl Out) {
        if self.len != 0 {
            self.end(out);
        }
    }

    fn end(&mut self, out: &mut impl Out) {
        let line = self.held.get(..self.len).unwrap_or(&[]);
        for &byte in [self.mark].iter().chain(&BAR).chain(line).chain(b"\r\n") {
            out.put(byte);
        }
        self.len = 0;
    }
}

/// Where a session's writes go: `cons` is the client's line, and nothing else is written.
struct Marked<'a, O> {
    files: &'a [File],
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

    /// A client that lets `cons` go has ended its line: what it wrote after its last line's
    /// end goes out, and is not left to join what it writes next.
    fn clunked(&mut self, file: usize) {
        if self.files.get(file).is_some_and(|f| f.path == CONS.path) {
            self.line.close(self.out);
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
    files: &'a [File],
    listener: Listener<'a, FIDS>,
    line: Line,
}

/// The console: a channel for each of `N` clients.
pub struct Console<'a, const N: usize> {
    /// Each is there: [`Console::of`] makes all of them or no console.
    channels: [Option<Channel<'a>>; N],
}

impl<'a, const N: usize> Console<'a, N> {
    /// A console with a channel for each of `views`, in their order.
    pub fn of(views: &'a Views<N>) -> Result<Self, NoSession> {
        let most = u32::try_from(MSIZE).unwrap_or(u32::MAX);
        let mut channels = [const { None }; N];
        for (channel, view) in channels.iter_mut().zip(views.each()) {
            *channel = Some(Channel {
                files: view.files(),
                listener: Listener::new(Session::new(view.files(), most)?),
                line: Line::new(view.mark()),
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
/// reply of [`MSIZE`] bytes; `name` is the letter the client was told is its partition's. It
/// agrees a version, attaches, and opens `cons` to write. Then it says, each as a line through
/// `cons`: its name ([`NAME`]); the names in its root; what `hello` holds, or what the console
/// said to a walk there; what the console said to opening `cons` to read, and to creating a
/// file; two lines in one write, the second begun as the console's own lines are and with an
/// escape sequence in it; and that it is done ([`says`]).
pub fn client<T: Words, F: Words, W: FnMut() -> bool>(
    caller: &mut Caller<'_, T, F, W>,
    reply: &mut [u8],
    name: u8,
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

    tell(caller, &[NAME.as_bytes(), &[name], b"\n"])?;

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
    use std::boxed::Box;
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

    /// The views of two channels: b's, which shows `cons` and `hello`, and c's, which shows
    /// `cons` alone.
    fn views() -> &'static Views<2> {
        viewing(&[(b'b', &["cons", "hello"]), (b'c', &["cons"])])
    }

    /// The views of the word that says `views` ([`views_word`]).
    fn viewing<const N: usize>(views: &[(u8, &[&str])]) -> &'static Views<N> {
        let word = views_word(views).unwrap();
        Box::leak(Box::new(Views::from_word(word).unwrap()))
    }

    /// The lines a client of `view` that was told its channel's mark for its name is to say,
    /// each with the mark and its end.
    fn marked_of(view: &View) -> String {
        let mark = view.mark() as char;
        let name = format!("{NAME}{mark}");
        let rest = says(view.files()).unwrap();
        core::iter::once(name.as_str())
            .chain(rest.iter().copied())
            .map(|line| format!("{mark}| {line}\r\n"))
            .collect()
    }

    /// The lines client `index` of [`views`] is to say, each with its mark and its end.
    fn marked(index: usize) -> String {
        marked_of(&views().each()[index])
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

    /// Every byte a client writes goes out in the client's own marked lines: a byte that is no
    /// printing character as `?`, so none moves the cursor, and a line too long broken into
    /// marked lines.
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
        assert_eq!(lines.len(), 5);
        assert_eq!(lines[4], b"");
        let mut text = Vec::new();
        for line in &lines[..4] {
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
        // A line of the longest length is one line, and one more byte makes two.
        assert_eq!(LINE, 76);
        for (length, lines) in [(75, 1), (76, 1), (77, 2), (228, 3)] {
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

    /// The rows a terminal of `columns` columns shows of `out`. A byte past a row's last column
    /// begins the next row: as it comes, if `soon`, or else once there is one more to show.
    fn rows(out: &[u8], columns: usize, soon: bool) -> Vec<String> {
        let mut rows = vec![String::new()];
        let mut at = 0;
        for &byte in out {
            match byte {
                b'\r' => at = 0,
                b'\n' => rows.push(String::new()),
                _ => {
                    if at == columns {
                        rows.push(String::new());
                        at = 0;
                    }
                    let row = rows.last_mut().unwrap();
                    assert_eq!(row.len(), at, "a row is written once, from its start");
                    row.push(byte as char);
                    at += 1;
                    if soon && at == columns {
                        rows.push(String::new());
                        at = 0;
                    }
                }
            }
        }
        rows
    }

    /// On a terminal of 80 columns or more, every row begins with its writer's mark or is the
    /// console's own: a client that pads a line, by any number of spaces, so that another's
    /// mark or the console's line comes where a row would end gets neither at a row's start.
    /// On one of 78 columns the same client does, which is the claim's edge and shows that the
    /// rows here can show it.
    #[test]
    fn no_row_of_a_terminal_of_80_columns_begins_with_what_a_client_wrote() {
        let forged = |columns, soon| {
            let mut forged = 0;
            for made_up in ["c| root: cons", UP, "x"] {
                for pad in 0..=3 * COLUMNS {
                    let mut out = Vec::new();
                    let mut b = Line::new(b'b');
                    say(&mut out, UP);
                    b.take(&vec![b' '; pad], &mut out);
                    b.take(made_up.as_bytes(), &mut out);
                    b.take(b"\n", &mut out);
                    let rows = rows(&out, columns, soon);
                    let (first, last) = (rows.first().unwrap(), rows.last().unwrap());
                    assert_eq!((first.as_str(), last.as_str()), (UP, ""));
                    let its = &rows[1..rows.len() - 1];
                    assert!(its.concat().contains(made_up.chars().next().unwrap()));
                    forged += its.iter().filter(|row| !row.starts_with("b| ")).count();
                }
            }
            forged
        };
        for soon in [false, true] {
            for columns in [80, 81, 100, 132, 200] {
                assert_eq!(forged(columns, soon), 0, "{columns} {soon}");
            }
            assert!(forged(78, soon) > 0, "{soon}");
        }
    }

    /// A line that has been begun is kept for its client's next write, and goes out when the
    /// client lets `cons` go, by a clunk, a remove or a new version: once, as a line of its
    /// own, and joined to nothing the client writes in its next session. What is kept of a
    /// client that does neither stays in.
    #[test]
    fn a_line_with_no_end_goes_out_when_its_client_lets_cons_go() {
        let version = Message::Tversion {
            msize: MSIZE as u32,
            version: VERSION,
        };
        for end in [
            Message::Tclunk { fid: SAID },
            Message::Tremove { fid: SAID },
            version,
        ] {
            let wired = Wired::new(views());
            let (to, from) = &wired.pages[0];
            let (mut frame, mut reply) = ([0; MSIZE], [0; MSIZE]);
            let mut caller = Caller::new(&to[..], &from[..], patient(|| wired.poll()), &mut frame);
            open_cons(&mut caller);
            let write = |data| Message::Twrite {
                fid: SAID,
                offset: 0,
                data,
            };
            caller.call(&write(b"one\ntw"), &mut reply).unwrap();
            caller.call(&write(b"o"), &mut reply).unwrap();
            assert_eq!(*wired.out.borrow(), b"b| one\r\n");
            caller.call(&end, &mut reply).unwrap();
            assert_eq!(*wired.out.borrow(), b"b| one\r\nb| two\r\n", "{end:?}");
            // The next session's first line is its own, and nothing goes out for a line that
            // had its end.
            open_cons(&mut caller);
            caller.call(&write(b"three\n"), &mut reply).unwrap();
            caller.call(&end, &mut reply).unwrap();
            let all = b"b| one\r\nb| two\r\nb| three\r\n";
            assert_eq!(*wired.out.borrow(), all, "{end:?}");
        }
    }

    /// One request puts out [`PUT_MOST`] bytes at the most, 20,402. Count what is kept as its
    /// bytes, and one more when the line is full: then a byte written puts out no more than
    /// five bytes and what the count falls by. Every byte value is tried on a line of every
    /// length, so it holds of any number of bytes, and the count is 77 at the most. A request
    /// that puts out that many is one byte and 4,064 lines' ends, after 76 bytes that were
    /// kept.
    #[test]
    fn one_request_puts_out_no_more_than_a_bound() {
        assert_eq!((PUT_MOST, MSIZE - WRITE_REQUEST), (20_402, 4_065));
        let counted = |kept: usize| kept + usize::from(kept == LINE);
        for kept in 0..=LINE {
            for byte in 0..=255 {
                let mut line = Line::new(b'b');
                line.take(&vec![b'x'; kept], &mut Vec::new());
                assert_eq!(line.len, kept);
                let mut out = Vec::new();
                line.take(&[byte], &mut out);
                assert!(
                    out.len() + counted(line.len) <= 5 + counted(kept),
                    "{kept} {byte}"
                );
            }
            let mut line = Line::new(b'b');
            line.take(&vec![b'x'; kept], &mut Vec::new());
            let mut out = Vec::new();
            line.close(&mut out);
            assert!(out.len() <= 5 + kept);
        }
        let wired = Wired::new(views());
        let (to, from) = &wired.pages[0];
        let (mut frame, mut reply) = ([0; MSIZE], [0; MSIZE]);
        let mut caller = Caller::new(&to[..], &from[..], patient(|| wired.poll()), &mut frame);
        open_cons(&mut caller);
        let mut most = vec![b'\n'; MSIZE - WRITE_REQUEST];
        most[0] = b'x';
        for (data, put) in [(vec![b'x'; LINE], 0), (most, PUT_MOST)] {
            let write = Message::Twrite {
                fid: SAID,
                offset: 0,
                data: &data,
            };
            let count = data.len() as u32;
            let before = wired.out.borrow().len();
            assert_eq!(
                caller.call(&write, &mut reply),
                Ok(Message::Rwrite { count })
            );
            assert_eq!(wired.out.borrow().len() - before, put);
        }
        // A byte more of data is no request the channel carries.
        let write = Message::Twrite {
            fid: SAID,
            offset: 0,
            data: &vec![b'\n'; MSIZE - WRITE_REQUEST + 1],
        };
        assert_eq!(caller.call(&write, &mut reply), Err(Failed::Long));
    }

    /// A word's views are its channels' marks and files: every pair of two channels' files
    /// is read back as it was said, in the order of [`FILES`], and makes a console. Of every
    /// value of one channel's bits, beside a channel that is good, the ones taken are those
    /// with a lowercase letter or a digit for a mark that the other channel doesn't have, and
    /// no bit for a file the console lacks; each other is refused, for the first channel that
    /// is wrong and the first thing wrong of it. A bit past the last channel is refused, in a
    /// word of one channel and of two; a word of four has none.
    #[test]
    fn a_word_s_views_are_its_channels_marks_and_files() {
        let subsets: [&[&str]; 4] = [&[], &["cons"], &["hello"], &["cons", "hello"]];
        let files: [&[File]; 4] = [&[], &[CONS], &[HELLO], &[CONS, HELLO]];
        for (first, shown_first) in subsets.iter().zip(files) {
            for (second, shown_second) in subsets.iter().zip(files) {
                let word = views_word(&[(b'k', first), (b'7', second)]).unwrap();
                let views = Views::<2>::from_word(word).unwrap();
                let [k, seven] = views.each();
                assert_eq!((k.mark(), k.files()), (b'k', shown_first));
                assert_eq!((seven.mark(), seven.files()), (b'7', shown_second));
                assert!(Console::of(&views).is_ok());
            }
        }
        // The order the names are said in is not the word's: the files' own is.
        assert_eq!(
            views_word(&[(b'b', &["hello", "cons"])]),
            views_word(&[(b'b', &["cons", "hello"])])
        );
        assert_eq!(views_word(&[(b'b', &["cons", "hello"])]), Some(0x362));
        assert_eq!(views().each()[0].files(), [CONS, HELLO]);
        assert_eq!(views().each()[1].files(), [CONS]);

        // Every value of one channel's sixteen bits, beside the other channel, which is z's.
        let good = |mark: u8| mark.is_ascii_lowercase() || mark.is_ascii_digit();
        let other = u64::from(b'z') | 1 << 8;
        let mut taken = [0u32; 2];
        for bits in 0..=u16::MAX {
            let [mark, shows] = bits.to_le_bytes();
            for (channel, word) in [u64::from(bits) | other << 16, other | u64::from(bits) << 16]
                .into_iter()
                .enumerate()
            {
                // The first channel is read whole before the second's mark is held to it.
                let want = if !good(mark) {
                    Err(NoViews::Mark(channel))
                } else if mark == b'z' && channel == 1 {
                    Err(NoViews::Shared(1))
                } else if shows >> FILES.len() != 0 {
                    Err(NoViews::File(channel))
                } else if mark == b'z' {
                    Err(NoViews::Shared(1))
                } else {
                    Ok((mark, files[usize::from(shows)]))
                };
                let got = Views::<2>::from_word(word);
                let read = got.as_ref().map(|views| {
                    let view = &views.each()[channel];
                    (view.mark(), view.files())
                });
                assert_eq!(read, want.as_ref().map(|&(m, f)| (m, f)), "{word:#x}");
                if let Ok(views) = got {
                    taken[channel] += 1;
                    let z = &views.each()[1 - channel];
                    assert_eq!((z.mark(), z.files()), (b'z', &[CONS][..]));
                }
            }
        }
        // 26 letters and 10 digits but z, each with any of the four sets of files.
        assert_eq!(taken, [35 * 4; 2]);

        // Nothing is said past the last channel.
        let word = views_word(&[(b'b', &["cons", "hello"]), (b'c', &["cons"])]).unwrap();
        for bit in 32..64 {
            assert_eq!(
                Views::<2>::from_word(word | 1 << bit),
                Err(NoViews::Past(1)),
                "{bit}"
            );
        }
        assert!(Views::<1>::from_word(word & 0xffff).is_ok());
        assert_eq!(Views::<1>::from_word(word), Err(NoViews::Past(0)));
        let four = views_word(&[
            (b'a', &["cons"]),
            (b'b', &[]),
            (b'c', &["hello"]),
            (b'd', &["cons", "hello"]),
        ])
        .unwrap();
        let read = Views::<4>::from_word(four).unwrap();
        let marks: Vec<u8> = read.each().iter().map(View::mark).collect();
        assert_eq!(marks, b"abcd");
        assert_eq!(read.each()[3].files(), [CONS, HELLO]);
        assert_eq!(
            Views::<4>::from_word(four | 0x400 << 48),
            Err(NoViews::File(3))
        );
        assert_eq!(Views::<2>::from_word(0), Err(NoViews::Mark(0)));

        // The word of names: a name that is no file's, a name twice, a channel too many.
        assert_eq!(views_word(&[(b'b', &["cons", "new"])]), None);
        for twice in [
            &["cons", "cons"][..],
            &["hello", "hello"],
            &["cons", "hello", "cons"],
            &["hello", "cons", "hello"],
        ] {
            assert_eq!(views_word(&[(b'b', twice)]), None, "{twice:?}");
        }
        let none: &[&str] = &[];
        assert_eq!(views_word(&[(b'b', none); 5]), None);
        assert!(views_word(&[(b'b', none); 4]).is_some());
        // It doesn't look at the marks.
        assert_eq!(views_word(&[(0, &[]), (0, &[])]), Some(0));
    }

    /// What the two clients' lines are to differ in is what a view without `hello` lacks;
    /// a view without `cons` has nothing to say; and no client's line is the console's own.
    #[test]
    fn what_a_client_is_to_say_is_its_view_s() {
        assert_eq!(MSIZE, 4088);
        assert_eq!(says(&[CONS, HELLO]), Some(SAYS[0]));
        assert_eq!(says(&[HELLO, CONS]), Some(SAYS[0]));
        assert_eq!(says(&[CONS]), Some(SAYS[1]));
        assert_eq!(says(&[HELLO]), None);
        assert_eq!(says(&[]), None);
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
        // A view whose files no session takes makes no console: no word says such a view.
        let twice = Views([View {
            mark: b'x',
            files: [CONS, CONS],
            shown: 2,
        }]);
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

    /// Agrees a version, attaches, and opens `cons` to write as fid [`SAID`].
    fn open_cons<T: Words, F: Words, W: FnMut() -> bool>(caller: &mut Caller<'_, T, F, W>) {
        let mut reply = [0; MSIZE];
        let version = Message::Tversion {
            msize: MSIZE as u32,
            version: VERSION,
        };
        assert!(matches!(
            caller.call(&version, &mut reply),
            Ok(Message::Rversion { .. })
        ));
        let attach = Message::Tattach {
            fid: ROOT,
            afid: NOFID,
            uname: b"",
            aname: b"",
        };
        assert!(matches!(
            caller.call(&attach, &mut reply),
            Ok(Message::Rattach { .. })
        ));
        assert_eq!(walk(caller, SAID, &[CONS.name], &mut reply), Ok(Ok(())));
        let open = Message::Topen {
            fid: SAID,
            mode: OWRITE,
        };
        assert!(matches!(
            caller.call(&open, &mut reply),
            Ok(Message::Ropen { .. })
        ));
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
        views: &'static Views<N>,
        console: RefCell<Console<'static, N>>,
        scratch: RefCell<Scratch>,
        out: RefCell<Vec<u8>>,
        /// Each client's page, and the console's page for it.
        pages: Vec<(Page, Page)>,
        heard: RefCell<Vec<Heard>>,
    }

    impl<const N: usize> Wired<N> {
        fn new(views: &'static Views<N>) -> Self {
            Self {
                views,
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

        /// Runs the script as client `index`, told its channel's mark for its name, with the
        /// console looking each time it waits.
        fn run(&self, index: usize) -> Result<(), Stopped> {
            self.run_as(index, self.views.each()[index].mark())
        }

        /// Runs the script through channel `index` as a client told `name`.
        fn run_as(&self, index: usize, name: u8) -> Result<(), Stopped> {
            let (to, from) = &self.pages[index];
            let mut frame = [0; MSIZE];
            let wait = patient(|| self.poll());
            let mut caller = Caller::new(&to[..], &from[..], wait, &mut frame);
            client(&mut caller, &mut [0; MSIZE], name)
        }
    }

    /// What each channel shows is the word's, and nothing of the program's: under each of
    /// four words, two clients that run the one script say what their own channel's view
    /// gives, under its mark. With the two views the other way round, so are the lines.
    #[test]
    fn what_each_channel_shows_is_what_the_word_says() {
        let (both, cons): (&[&str], &[&str]) = (&["cons", "hello"], &["cons"]);
        for shown in [[both, cons], [cons, both], [both, both], [cons, cons]] {
            let wired: Wired<2> = Wired::new(viewing(&[(b'q', shown[0]), (b'4', shown[1])]));
            assert_eq!(wired.run(0), Ok(()));
            assert_eq!(wired.run(1), Ok(()));
            let [q, four] = wired.views.each();
            let hello = |files: &[&str]| files.len() == 2;
            let out = wired.out.borrow();
            let out = String::from_utf8_lossy(&out);
            assert_eq!(out, marked_of(q) + &marked_of(four), "{shown:?}");
            assert_eq!(
                [
                    out.contains("q| read hello: hello, from the console\r\n"),
                    out.contains("4| read hello: hello, from the console\r\n"),
                    out.contains("q| walk hello: file not found\r\n"),
                    out.contains("4| walk hello: file not found\r\n"),
                ],
                [
                    hello(shown[0]),
                    hello(shown[1]),
                    !hello(shown[0]),
                    !hello(shown[1])
                ],
                "{shown:?}"
            );
        }
    }

    /// The mark is the channel's and the name is the client's: a client told another
    /// channel's letter says that letter, in a line under the mark of the channel it came by,
    /// and gets that channel's view. So a console that took one client's pages for the
    /// other's channel shows in the lines.
    #[test]
    fn a_client_s_name_is_what_it_was_told_and_its_mark_is_its_channel_s() {
        let wired = Wired::new(views());
        assert_eq!(wired.run_as(0, b'c'), Ok(()));
        let out = String::from_utf8_lossy(&wired.out.borrow()).into_owned();
        assert_eq!(out, marked(0).replace("b| name: b", "b| name: c"));
        assert_ne!(out, marked(0));
        assert!(out.starts_with("b| name: c\r\nb| root: cons hello\r\n"));
        // A name that is no printing character is said as `?`.
        let wired = Wired::new(views());
        assert_eq!(wired.run_as(1, 0x1b), Ok(()));
        let out = String::from_utf8_lossy(&wired.out.borrow()).into_owned();
        assert!(out.starts_with("c| name: ?\r\nc| root: cons\r\n"));
    }

    /// What a client writes is held to its own view's files: with `cons` at another place
    /// in the first view's list than in the second's, each client's lines go out, the second's
    /// as ever and the first's root in its list's order.
    #[test]
    fn a_client_s_writes_are_held_to_its_own_view_s_files() {
        // No word says a view with its files in another order than the console's.
        let turned = Views([
            View {
                mark: b'b',
                files: [HELLO, CONS],
                shown: 2,
            },
            View {
                mark: b'c',
                files: [CONS, HELLO],
                shown: 1,
            },
        ]);
        let wired = Wired::new(Box::leak(Box::new(turned)));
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
        let wired = Wired::new(views());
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
        let wired = Wired::new(views());
        assert_eq!(wired.run(1), Ok(()));
        assert_eq!(wired.run(0), Ok(()));
        assert_eq!(
            String::from_utf8_lossy(&wired.out.borrow()),
            marked(1) + &marked(0)
        );
        // No request went without its reply, and none was answered twice: b made 23 calls
        // and c 20, the three fewer that open, read and clunk `hello`, and the console looked
        // at both pages each time either waited.
        let heard = wired.heard.borrow();
        let count = |what| heard.iter().filter(|&&heard| heard == what).count();
        assert_eq!(count(Heard::Answered), 23 + 20);
        assert_eq!(count(Heard::Unanswered), 0);
        assert_eq!(heard.len(), 2 * (23 + 20));
    }

    /// A client whose view has no `cons` says nothing, and can't: its script stops where it
    /// would open it, and one that keeps to no script gets nothing out either, by a walk to
    /// each of the console's files, an open of what it reaches in every mode there is, and a
    /// write through every fid it holds. A client whose console never looks stops when its
    /// wait says so.
    #[test]
    fn a_client_with_no_cons_says_nothing() {
        let wired: Wired<2> = Wired::new(viewing(&[(b'x', &["hello"]), (b'y', &[])]));
        assert_eq!(wired.run(0), Err(Stopped::Refused));
        assert_eq!(wired.run(1), Err(Stopped::Refused));
        assert_eq!(*wired.out.borrow(), b"");
        // `write` through a fid that was opened to read, or to nothing, or never.
        let tries = |views: &'static Views<2>, index: usize| {
            let wired = Wired::new(views);
            let (to, from) = &wired.pages[index];
            let (mut frame, mut reply) = ([0; MSIZE], [0; MSIZE]);
            let mut caller = Caller::new(&to[..], &from[..], patient(|| wired.poll()), &mut frame);
            let mut wrote = 0;
            for name in [&b"cons"[..], b"hello", b".."] {
                for mode in 0..=255 {
                    let version = Message::Tversion {
                        msize: MSIZE as u32,
                        version: VERSION,
                    };
                    caller.call(&version, &mut reply).unwrap();
                    let attach = Message::Tattach {
                        fid: ROOT,
                        afid: NOFID,
                        uname: b"",
                        aname: b"",
                    };
                    caller.call(&attach, &mut reply).unwrap();
                    let _ = walk(&mut caller, SAID, &[name], &mut reply).unwrap();
                    let open = Message::Topen { fid: SAID, mode };
                    caller.call(&open, &mut reply).unwrap();
                    for fid in [ROOT, SAID, ASKED] {
                        let write = Message::Twrite {
                            fid,
                            offset: 0,
                            data: b"said\n",
                        };
                        let said = caller.call(&write, &mut reply).unwrap();
                        wrote += u32::from(matches!(said, Message::Rwrite { .. }));
                    }
                }
            }
            (wrote, wired.out.take())
        };
        let none = viewing(&[(b'x', &["hello"]), (b'y', &[])]);
        assert_eq!(tries(none, 0), (0, vec![]));
        assert_eq!(tries(none, 1), (0, vec![]));
        // The same tries by a client that does see `cons`: opened to write, and to write and
        // truncate, each in every way the mode's bits that say nothing leave.
        let (wrote, out) = tries(views(), 0);
        assert!(wrote > 0 && out == b"b| said\r\n".repeat(wrote as usize));
        let (to, from) = (fresh(), fresh());
        let mut frame = [0; MSIZE];
        let mut caller = Caller::new(&to[..], &from[..], || false, &mut frame);
        assert_eq!(
            client(&mut caller, &mut [0; MSIZE], b'x'),
            Err(Stopped::Channel(Failed::NoReply))
        );
    }

    /// What a client that keeps to no script puts in its page, the `n`th time: an odd count,
    /// a length past the page, a frame too short for a header, bytes that are no message, and
    /// a write of `cons` through a fid it never opened, before any version.
    fn litter(page: &Page, n: u32) {
        let words: &[u32] = match n % 5 {
            0 => &[2 * n + 1, 7, 0x7800_0000, 0],
            1 => &[2 * n, 5000, 0, 0],
            2 => &[2 * n, 3, 0, 0],
            3 => &[2 * n, 7, 7, 0x0001_0063],
            _ => &[
                2 * n,
                28,
                28,
                0x0100_0176,
                0,
                0,
                0x0500_0000,
                0x6600_0000,
                0x0a67_726f,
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
        let wired = Wired::new(views());
        let (to, from) = &wired.pages[0];
        let turn = Cell::new(0u32);
        let mut frame = [0; MSIZE];
        let wait = patient(|| {
            litter(&wired.pages[1].0, turn.get());
            turn.set(turn.get() + 1);
            wired.poll();
        });
        let mut caller = Caller::new(&to[..], &from[..], wait, &mut frame);
        assert_eq!(client(&mut caller, &mut [0; MSIZE], b'b'), Ok(()));
        assert_eq!(String::from_utf8_lossy(&wired.out.borrow()), marked(0));
        assert!(turn.get() > 10, "each kind of litter came round");
        // The console did answer c where there was a header to answer: with an error, for what
        // is no message and for the one that is a write.
        for (n, said) in [(3, &b"not a 9P2000 message"[..]), (4, b"no version agreed")] {
            let wired = Wired::new(views());
            let (c_s, its) = &wired.pages[1];
            litter(c_s, 5 + n);
            if n == 4 {
                let mut request = [0; MSIZE];
                let (_, frame) = page::take(&&c_s[..], 0, &mut request).unwrap();
                let write = Message::Twrite {
                    fid: 1,
                    offset: 0,
                    data: b"forg\n",
                };
                assert_eq!(Message::read(frame), Ok((1, write)));
            }
            wired.poll();
            let mut reply = [0; MSIZE];
            let (_, frame) = page::take(&&its[..], 0, &mut reply).unwrap();
            let (_, answer) = Message::read(frame).unwrap();
            assert_eq!(answer, Message::Rerror { ename: said }, "{n}");
            assert_eq!(*wired.out.borrow(), b"");
        }
    }

    /// Fills `page` with the longest write a page carries, the `n`th time, of one byte again
    /// and again, through a fid never opened: a request that fills the console's scratch.
    fn longest(page: &Page, n: u32) {
        let mut frame = [0; MSIZE];
        let write = Message::Twrite {
            fid: 1,
            offset: u64::MAX,
            data: &[b'Z'; MSIZE - WRITE_REQUEST],
        };
        let len = write.write(0x5a5a, &mut frame).unwrap();
        assert_eq!(len, MSIZE);
        page[0].set(2 * n);
        page::send(&mut &page[..], &frame).unwrap();
    }

    /// What the console tells a client is the same whatever the other does: the client's
    /// page from the console, every word of it, each time it changes, is the same when the
    /// other does nothing, when it runs the script first, when it runs it in the middle of
    /// the client's own, when it fills its page with what is no request, and when it fills it
    /// with the longest request a page carries, which fills the scratch. So nothing of
    /// the other's reaches a client through the console's answers, the scratch they are
    /// written in among them, which is one for both.
    #[test]
    fn what_the_console_tells_a_client_is_the_same_whatever_the_other_does() {
        let told = |index: usize, other: &dyn Fn(&Wired<2>, u32)| -> Vec<Vec<u32>> {
            let wired = Wired::new(views());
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
            let name = wired.views.each()[index].mark();
            assert_eq!(client(&mut caller, &mut [0; MSIZE], name), Ok(()));
            seen.take()
        };
        for (index, calls) in [(0, 23), (1, 20)] {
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
            let filled = told(index, &|wired, turn| longest(&wired.pages[other].0, turn));
            assert!(alone == filled, "{index}: the other filled the scratch");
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
                    let mut console = Console::of(views()).unwrap();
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
                            let name = views().each()[index].mark();
                            client(&mut caller, &mut [0; MSIZE], name)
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
            for (index, view) in views().each().iter().enumerate() {
                let mark = format!("{}| ", view.mark() as char);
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
        let wired = Wired::new(views());
        wired.poll();
        assert_eq!(*wired.heard.borrow(), [Heard::Nothing; 2]);
        assert_eq!(*wired.out.borrow(), b"");
    }
}
