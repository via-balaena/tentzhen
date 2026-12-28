//! A 9P server's side of one client's channel: what the client's fids name, and the reply to
//! each request, by the Plan 9 manual's section 5 (plan9foundation/plan9 at ed1a9c21,
//! `sys/man/5`: `version`, `attach`, `flush`, `walk`, `open`, `read`, `clunk`, `remove`,
//! `stat`). It is for a partition that serves files to another (`docs/riscv-computer.md`,
//! step 4).
//!
//! What the channel shows is fixed when the session is made: a root directory and the files in
//! it ([`File`]), one level deep. That list is the client's whole view of the server: a name
//! not on it is not found, and nothing is created, removed or renamed. A file holds bytes
//! fixed when the server was built, to be read, or holds nothing and takes what is written to
//! it, which goes to the partition ([`Sink`]).
//!
//! What it doesn't do: authenticate (an auth is refused, as the manual has it for a server
//! that requires none), tell users apart (what a file allows is what this channel's client
//! may do), keep more than one request at a time (a flush has nothing to flush), or serve a
//! tree deeper than its root.

use crate::{HEADER, Message, NOFID, QID, Qid, Qids, READ_REPLY, STAT, Stat, VERSION, WALK};

/// The root directory's number, which no file's is.
pub const ROOT: u64 = 0;
/// A directory's bit in a qid's type, and an append-only file's (`stat`, in the manual).
pub const QTDIR: u8 = 0x80;
pub const QTAPPEND: u8 = 0x40;
/// The same two in a mode.
pub const DMDIR: u32 = 0x8000_0000;
pub const DMAPPEND: u32 = 0x4000_0000;
/// An open's modes (`open`, in the manual): to read, to write, both, to execute; and its two
/// flags, to truncate and to remove on close.
pub const OREAD: u8 = 0;
pub const OWRITE: u8 = 1;
pub const ORDWR: u8 = 2;
pub const OEXEC: u8 = 3;
pub const OTRUNC: u8 = 0x10;
pub const ORCLOSE: u8 = 0x40;
/// The smallest message size a session is made with: every reply but a read's and an error's
/// fits in it, the longest being a walk's of sixteen qids, 217 bytes. A read's is cut to the
/// size agreed, and so is an error's text.
pub const MSIZE_LEAST: u32 = 256;
const MSIZE_LEAST_BYTES: usize = MSIZE_LEAST as usize;
/// The longest name a file may have.
pub const NAME_MOST: usize = 28;
/// The owner, the group and the last changer every stat names.
pub const OWNER: &[u8] = b"sys";
/// The longest stat the server writes.
const STAT_MOST: usize = STAT + NAME_MOST + 3 * OWNER.len();

/// What an error's reply says.
pub mod said {
    pub const NOT_A_MESSAGE: &[u8] = b"not a 9P2000 message";
    pub const NOT_A_REQUEST: &[u8] = b"not a request";
    pub const NO_SESSION: &[u8] = b"no version agreed";
    pub const TOO_LONG: &[u8] = b"message longer than the size agreed";
    pub const MSIZE_SMALL: &[u8] = b"message size too small";
    pub const NO_AUTH: &[u8] = b"no authentication";
    pub const UNKNOWN_FID: &[u8] = b"unknown fid";
    pub const FID_IN_USE: &[u8] = b"fid in use";
    pub const NO_FREE_FID: &[u8] = b"no free fid";
    pub const FID_OPEN: &[u8] = b"fid is open";
    pub const NOT_OPEN: &[u8] = b"fid is not open for that";
    pub const NOT_FOUND: &[u8] = b"file not found";
    pub const NOT_A_DIRECTORY: &[u8] = b"not a directory";
    pub const IS_A_DIRECTORY: &[u8] = b"is a directory";
    pub const PERMISSION: &[u8] = b"permission denied";
    pub const BAD_MODE: &[u8] = b"bad open mode";
    pub const BAD_OFFSET: &[u8] = b"bad offset in a directory";
    pub const SMALL_COUNT: &[u8] = b"count too small for a directory entry";
    pub const NO_ROOM: &[u8] = b"reply too long";
}

/// A file in the root, as this channel's client sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct File {
    /// Its name: text, with no `/` in it, not `.` or `..`, of [`NAME_MOST`] bytes or fewer.
    pub name: &'static [u8],
    /// Its number, which no other file of the root has, and which is not [`ROOT`].
    pub path: u64,
    pub holds: Holds,
}

/// What a file holds, which is also what the client may do with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    /// Bytes fixed when the server was built. The client may read them, and not write.
    Bytes(&'static [u8]),
    /// Nothing. The client may write, and not read; what it writes goes to the partition, in
    /// order, wherever the write says: the file is append-only, so an open that truncates it
    /// leaves it as it is.
    Writes,
}

impl File {
    fn qid(&self) -> Qid {
        let kind = match self.holds {
            Holds::Bytes(_) => 0,
            Holds::Writes => QTAPPEND,
        };
        Qid {
            kind,
            version: 0,
            path: self.path,
        }
    }
}

/// Where the partition takes what is written to a file that holds nothing.
pub trait Sink {
    /// Takes `data`, written to the file at place `file` in the list the session was made
    /// with, and gives how many bytes of it were taken, or what an error's reply is to say.
    fn write(&mut self, file: usize, data: &[u8]) -> Result<usize, &'static [u8]>;

    /// A fid that was open to write to the file at place `file` is let go: by a clunk, by a
    /// remove, or by a version, which ends the session before it.
    fn clunked(&mut self, _file: usize) {}
}

/// Why there is no session.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoSession {
    /// A name is empty, too long, not text, `.` or `..`, or has a `/` in it.
    Name,
    /// Two files have one name.
    SameName,
    /// A file's number is the root's, or another file's.
    Path,
    /// The server's longest message is shorter than [`MSIZE_LEAST`].
    Small,
}

/// Where a fid is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum At {
    Root,
    /// The file at this place in the list.
    File(usize),
}

/// What an open made of a fid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Open {
    read: bool,
    write: bool,
    /// For the root: the offset its next read may have besides 0, and the file that read is
    /// to begin with.
    offset: u64,
    entry: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Fid {
    fid: u32,
    at: At,
    open: Option<Open>,
}

/// One client's session: the message size agreed, and its fids, `FIDS` at the most.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Session<'a, const FIDS: usize> {
    files: &'a [File],
    /// The longest message the server takes or gives.
    most: u32,
    /// The message size agreed, or 0 before a version is.
    msize: u32,
    fids: [Option<Fid>; FIDS],
}

impl<'a, const FIDS: usize> Session<'a, FIDS> {
    /// A session over `files`, for a server whose longest message is `most` bytes, with no
    /// version agreed yet.
    pub fn new(files: &'a [File], most: u32) -> Result<Self, NoSession> {
        if most < MSIZE_LEAST {
            return Err(NoSession::Small);
        }
        for (index, file) in files.iter().enumerate() {
            let named = match crate::text(file.name) {
                Some(name) => {
                    !name.is_empty()
                        && name.len() <= NAME_MOST
                        && name != "."
                        && name != ".."
                        && !name.contains('/')
                }
                None => false,
            };
            if !named {
                return Err(NoSession::Name);
            }
            if file.path == ROOT {
                return Err(NoSession::Path);
            }
            for other in files.iter().take(index) {
                if other.name == file.name {
                    return Err(NoSession::SameName);
                }
                if other.path == file.path {
                    return Err(NoSession::Path);
                }
            }
        }
        Ok(Self {
            files,
            most,
            msize: 0,
            fids: [None; FIDS],
        })
    }

    /// The message size agreed, or 0 before a version is.
    pub fn msize(&self) -> u32 {
        self.msize
    }

    /// Answers `request`, a frame as it came: writes the reply at the start of `reply` and
    /// gives its length. A frame that is no message is answered with an error under the tag
    /// its header gives, and one too short for a header with nothing. With `reply` shorter
    /// than [`MSIZE_LEAST`] a request is not done, and gets nothing: so none is done and then
    /// answered with an error for want of room.
    pub fn handle(
        &mut self,
        sink: &mut impl Sink,
        request: &[u8],
        reply: &mut [u8],
    ) -> Option<usize> {
        match Message::read(request) {
            Ok((tag, message)) => self.respond(sink, request.len(), tag, message, reply),
            Err(_) => refuse(request, reply),
        }
    }

    /// Answers `message`, which came under `tag` in a frame of `length` bytes: with its reply,
    /// or an error, or nothing when `reply` is shorter than [`MSIZE_LEAST`].
    fn respond(
        &mut self,
        sink: &mut impl Sink,
        length: usize,
        tag: u16,
        message: Message,
        reply: &mut [u8],
    ) -> Option<usize> {
        if reply.len() < MSIZE_LEAST_BYTES {
            return None;
        }
        // Once a size is agreed, no request longer than it is answered but with an error, and
        // no reply is longer. A version agrees it anew.
        let agreed = usize::try_from(self.msize).unwrap_or(usize::MAX);
        let unbound = self.msize == 0 || matches!(message, Message::Tversion { .. });
        let limit = if unbound {
            reply.len()
        } else {
            reply.len().min(agreed)
        };
        let reply = reply.get_mut(..limit)?;
        let answered = if !unbound && length > agreed {
            Err(said::TOO_LONG)
        } else {
            self.answer(sink, tag, message, reply)
        };
        match answered {
            Ok(len) => Some(len),
            Err(ename) => {
                let ename = cut(ename, reply.len().saturating_sub(HEADER + 2));
                Message::Rerror { ename }.write(tag, reply).ok()
            }
        }
    }

    fn find(&self, fid: u32) -> Result<(usize, Fid), &'static [u8]> {
        self.fids
            .iter()
            .enumerate()
            .find_map(|(slot, held)| match held {
                Some(held) if held.fid == fid => Some((slot, *held)),
                _ => None,
            })
            .ok_or(said::UNKNOWN_FID)
    }

    /// A slot for `fid`, which is to be in none.
    fn free(&self, fid: u32) -> Result<usize, &'static [u8]> {
        if self.find(fid).is_ok() {
            return Err(said::FID_IN_USE);
        }
        self.fids
            .iter()
            .position(Option::is_none)
            .ok_or(said::NO_FREE_FID)
    }

    fn set(&mut self, slot: usize, fid: Option<Fid>) {
        if let Some(held) = self.fids.get_mut(slot) {
            *held = fid;
        }
    }

    /// Lets the fid in `slot` go, if there is one, and tells the partition when it was open to
    /// write.
    fn let_go(&mut self, sink: &mut impl Sink, slot: usize) {
        let held = self.fids.get_mut(slot).and_then(Option::take);
        if let Some(Fid {
            at: At::File(file),
            open: Some(Open { write: true, .. }),
            ..
        }) = held
        {
            sink.clunked(file);
        }
    }

    fn file(&self, index: usize) -> Result<&'a File, &'static [u8]> {
        self.files.get(index).ok_or(said::NOT_FOUND)
    }

    fn qid(&self, at: At) -> Result<Qid, &'static [u8]> {
        Ok(match at {
            At::Root => Qid {
                kind: QTDIR,
                version: 0,
                path: ROOT,
            },
            At::File(index) => self.file(index)?.qid(),
        })
    }

    fn stat(&self, at: At) -> Result<Stat<'a>, &'static [u8]> {
        let (mode, length, name): (u32, usize, &[u8]) = match at {
            At::Root => (DMDIR | 0o555, 0, b"/"),
            At::File(index) => {
                let file = self.file(index)?;
                match file.holds {
                    Holds::Bytes(bytes) => (0o444, bytes.len(), file.name),
                    Holds::Writes => (DMAPPEND | 0o222, 0, file.name),
                }
            }
        };
        Ok(Stat {
            kind: 0,
            dev: 0,
            qid: self.qid(at)?,
            mode,
            atime: 0,
            mtime: 0,
            length: u64::try_from(length).unwrap_or(u64::MAX),
            name,
            uid: OWNER,
            gid: OWNER,
            muid: OWNER,
        })
    }

    /// Writes the reply to `message`, or gives what an error's reply is to say.
    fn answer(
        &mut self,
        sink: &mut impl Sink,
        tag: u16,
        message: Message,
        reply: &mut [u8],
    ) -> Result<usize, &'static [u8]> {
        if !message.is_request() {
            return Err(said::NOT_A_REQUEST);
        }
        // A flush is never answered with an error (`flush`, in the manual).
        let begun = matches!(message, Message::Tversion { .. } | Message::Tflush { .. });
        if self.msize == 0 && !begun {
            return Err(said::NO_SESSION);
        }
        let answer = match message {
            Message::Tversion { msize, version } => {
                // Whatever comes of it, the session before is over.
                self.msize = 0;
                for slot in 0..FIDS {
                    self.let_go(sink, slot);
                }
                let ours = self.most.min(msize);
                let known = version == VERSION
                    || version
                        .strip_prefix(VERSION)
                        .is_some_and(|rest| rest.first() == Some(&b'.'));
                if !known {
                    Message::Rversion {
                        msize: ours,
                        version: b"unknown",
                    }
                } else if ours < MSIZE_LEAST {
                    return Err(said::MSIZE_SMALL);
                } else {
                    self.msize = ours;
                    Message::Rversion {
                        msize: ours,
                        version: VERSION,
                    }
                }
            }
            Message::Tauth { .. } => return Err(said::NO_AUTH),
            Message::Tattach { fid, afid, .. } => {
                if afid != NOFID {
                    return Err(said::NO_AUTH);
                }
                let slot = self.free(fid)?;
                let at = At::Root;
                let open = None;
                self.set(slot, Some(Fid { fid, at, open }));
                Message::Rattach { qid: self.qid(at)? }
            }
            Message::Tflush { .. } => Message::Rflush,
            Message::Twalk { fid, newfid, names } => {
                let (from, start) = self.find(fid)?;
                if start.open.is_some() {
                    return Err(said::FID_OPEN);
                }
                let to = if newfid == fid {
                    from
                } else {
                    self.free(newfid)?
                };
                let mut at = start.at;
                let mut visited = [self.qid(at)?; WALK];
                let mut walked = 0;
                for name in names.iter() {
                    at = match at {
                        // The root's parent is the root.
                        At::Root if name == b".." => At::Root,
                        At::Root => match self.files.iter().position(|file| file.name == name) {
                            Some(index) => At::File(index),
                            None => break,
                        },
                        At::File(_) => break,
                    };
                    *visited.get_mut(walked).ok_or(said::NO_ROOM)? = self.qid(at)?;
                    walked += 1;
                }
                if walked == names.len() {
                    let (fid, open) = (newfid, None);
                    self.set(to, Some(Fid { fid, at, open }));
                } else if walked == 0 {
                    return Err(match start.at {
                        At::Root => said::NOT_FOUND,
                        At::File(_) => said::NOT_A_DIRECTORY,
                    });
                }
                let mut packed = [0; WALK * QID];
                let visited = visited.get(..walked).ok_or(said::NO_ROOM)?;
                let qids = Qids::pack(visited, &mut packed).map_err(|_| said::NO_ROOM)?;
                return Message::Rwalk { qids }
                    .write(tag, reply)
                    .map_err(|_| said::NO_ROOM);
            }
            Message::Topen { fid, mode } => {
                let (slot, held) = self.find(fid)?;
                if held.open.is_some() {
                    return Err(said::FID_OPEN);
                }
                if mode & !(OEXEC | OTRUNC | ORCLOSE) != 0 {
                    return Err(said::BAD_MODE);
                }
                // To truncate is to write, and nothing here is executed or removed.
                let (read, write) = match mode & OEXEC {
                    OREAD => (true, false),
                    OWRITE => (false, true),
                    ORDWR => (true, true),
                    _ => return Err(said::PERMISSION),
                };
                let writes = write || mode & OTRUNC != 0;
                if mode & ORCLOSE != 0 {
                    return Err(said::PERMISSION);
                }
                match held.at {
                    At::Root if writes => return Err(said::IS_A_DIRECTORY),
                    At::Root => {}
                    At::File(index) => {
                        let allowed = match self.file(index)?.holds {
                            Holds::Bytes(_) => !writes,
                            Holds::Writes => !read,
                        };
                        if !allowed {
                            return Err(said::PERMISSION);
                        }
                    }
                }
                let open = Some(Open {
                    read,
                    write,
                    offset: 0,
                    entry: 0,
                });
                self.set(slot, Some(Fid { open, ..held }));
                Message::Ropen {
                    qid: self.qid(held.at)?,
                    iounit: 0,
                }
            }
            Message::Tcreate { fid, .. } => {
                self.find(fid)?;
                return Err(said::PERMISSION);
            }
            Message::Tread { fid, offset, count } => {
                let (slot, held) = self.find(fid)?;
                let open = match held.open {
                    Some(open) if open.read => open,
                    _ => return Err(said::NOT_OPEN),
                };
                let room = reply.get_mut(READ_REPLY..).ok_or(said::NO_ROOM)?;
                let most = usize::try_from(count).unwrap_or(usize::MAX).min(room.len());
                let data = room.get_mut(..most).ok_or(said::NO_ROOM)?;
                let used = match held.at {
                    At::File(index) => {
                        let Holds::Bytes(bytes) = self.file(index)?.holds else {
                            return Err(said::NOT_OPEN);
                        };
                        let rest = usize::try_from(offset)
                            .ok()
                            .and_then(|from| bytes.get(from..))
                            .unwrap_or(&[]);
                        let used = rest.len().min(most);
                        if let (Some(to), Some(from)) = (data.get_mut(..used), rest.get(..used)) {
                            to.copy_from_slice(from);
                        }
                        used
                    }
                    At::Root => {
                        // A directory is read from its start, or from where its last read
                        // ended, and in whole entries.
                        let first = match offset {
                            0 => 0,
                            next if next == open.offset => open.entry,
                            _ => return Err(said::BAD_OFFSET),
                        };
                        let (mut entry, mut used) = (first, 0usize);
                        // As many turns as there are files, whichever is the first to go.
                        for index in 0..self.files.len() {
                            if index < first {
                                continue;
                            }
                            // An entry is written apart, and goes in whole or not at all.
                            let mut stat = [0; STAT_MOST];
                            let len = self
                                .stat(At::File(index))?
                                .write(&mut stat)
                                .map_err(|_| said::NO_ROOM)?;
                            let end = used.saturating_add(len);
                            let (Some(from), Some(to)) = (stat.get(..len), data.get_mut(used..end))
                            else {
                                break;
                            };
                            to.copy_from_slice(from);
                            used = end;
                            entry = index + 1;
                        }
                        if entry == first && entry < self.files.len() {
                            return Err(said::SMALL_COUNT);
                        }
                        let offset = offset.saturating_add(u64::try_from(used).unwrap_or(0));
                        let open = Some(Open {
                            offset,
                            entry,
                            ..open
                        });
                        self.set(slot, Some(Fid { open, ..held }));
                        used
                    }
                };
                return Message::write_read_reply(tag, reply, used).map_err(|_| said::NO_ROOM);
            }
            Message::Twrite { fid, data, .. } => {
                let (_, held) = self.find(fid)?;
                if !matches!(held.open, Some(open) if open.write) {
                    return Err(said::NOT_OPEN);
                }
                let At::File(index) = held.at else {
                    return Err(said::IS_A_DIRECTORY);
                };
                let took = sink.write(index, data)?.min(data.len());
                Message::Rwrite {
                    count: u32::try_from(took).unwrap_or(u32::MAX),
                }
            }
            Message::Tclunk { fid } => {
                let (slot, _) = self.find(fid)?;
                self.let_go(sink, slot);
                Message::Rclunk
            }
            Message::Tremove { fid } => {
                // A remove clunks its fid, though nothing is removed.
                let (slot, _) = self.find(fid)?;
                self.let_go(sink, slot);
                return Err(said::PERMISSION);
            }
            Message::Tstat { fid } => {
                let (_, held) = self.find(fid)?;
                let mut stat = [0; STAT_MOST];
                let len = self
                    .stat(held.at)?
                    .write(&mut stat)
                    .map_err(|_| said::NO_ROOM)?;
                let stat = stat.get(..len).ok_or(said::NO_ROOM)?;
                return Message::Rstat { stat }
                    .write(tag, reply)
                    .map_err(|_| said::NO_ROOM);
            }
            Message::Twstat { fid, .. } => {
                self.find(fid)?;
                return Err(said::PERMISSION);
            }
            Message::Rversion { .. }
            | Message::Rauth { .. }
            | Message::Rerror { .. }
            | Message::Rflush
            | Message::Rattach { .. }
            | Message::Rwalk { .. }
            | Message::Ropen { .. }
            | Message::Rcreate { .. }
            | Message::Rread { .. }
            | Message::Rwrite { .. }
            | Message::Rclunk
            | Message::Rremove
            | Message::Rstat { .. }
            | Message::Rwstat => return Err(said::NOT_A_REQUEST),
        };
        answer.write(tag, reply).map_err(|_| said::NO_ROOM)
    }
}

/// The start of `ename` that `room` bytes hold, which ends where a character of its text does:
/// "a long error string in an Rerror message should be truncated if necessary" (`intro`, in the
/// manual).
fn cut(ename: &[u8], room: usize) -> &[u8] {
    let mut most = ename.len().min(room);
    // A character's bytes after its first, three at the most, each begin with the bits 10.
    for _ in 0..3 {
        if ename.get(most).is_some_and(|byte| byte & 0xc0 == 0x80) {
            most = most.saturating_sub(1);
        }
    }
    ename.get(..most).unwrap_or(&[])
}

/// Answers a frame that is no message: with an error under the tag its header gives, or with
/// nothing when it is too short for a header, or `reply` has no room for the error.
fn refuse(request: &[u8], reply: &mut [u8]) -> Option<usize> {
    let [_, _, _, _, _, low, high, ..] = request else {
        return None;
    };
    let ename = said::NOT_A_MESSAGE;
    let tag = u16::from_le_bytes([*low, *high]);
    Message::Rerror { ename }.write(tag, reply).ok()
}

/// A session of five fids over `files`, with a version agreed at 256 bytes: fid 0 at the root,
/// fid 1 at the root and open to read, fid 2 at the first file and open to write, fid 3 at the
/// second and open to read, and one fid free. Kani's harnesses start from it, so that a request
/// of any type has a fid it can do something with; a test holds it to what the requests that
/// make it leave of a new session.
#[cfg(any(test, kani))]
fn begun(files: &'static [File]) -> Session<'static, 5> {
    let open = |read: bool| {
        Some(Open {
            read,
            write: !read,
            offset: 0,
            entry: 0,
        })
    };
    let (root, first, second) = (At::Root, At::File(0), At::File(1));
    let fids = [
        Some(Fid {
            fid: 0,
            at: root,
            open: None,
        }),
        Some(Fid {
            fid: 1,
            at: root,
            open: open(true),
        }),
        Some(Fid {
            fid: 2,
            at: first,
            open: open(false),
        }),
        Some(Fid {
            fid: 3,
            at: second,
            open: open(true),
        }),
        None,
    ];
    Session {
        files,
        most: 256,
        msize: 256,
        fids,
    }
}

#[cfg(kani)]
mod checks {
    use super::*;
    use crate::checks::{any_message_of, any_start};
    use crate::{Names, kind, size};

    /// A file to write to, and one of more bytes than the size the session agreed: a read
    /// of it is the reply that the size is to cut.
    const FILES: &[File] = &[
        File {
            name: b"cons",
            path: 1,
            holds: Holds::Writes,
        },
        File {
            name: b"hello",
            path: 2,
            holds: Holds::Bytes(&[b'x'; 300]),
        },
    ];

    /// Takes any number of the bytes written, or refuses them.
    struct Any;

    impl Sink for Any {
        fn write(&mut self, _file: usize, _data: &[u8]) -> Result<usize, &'static [u8]> {
            if kani::any() {
                Ok(kani::any())
            } else {
                Err(b"refused")
            }
        }
    }

    /// Whether no two of the session's fids are the same.
    fn distinct(session: &Session<'_, 5>) -> bool {
        let mut first = 0;
        while first < 5 {
            let mut second = first + 1;
            while second < 5 {
                if let (Some(a), Some(b)) = (session.fids[first], session.fids[second]) {
                    if a.fid == b.fid {
                        return false;
                    }
                }
                second += 1;
            }
            first += 1;
        }
        true
    }

    /// What an answer from the session that has begun is held to, with room of 300 bytes for
    /// it: there is one, and it is one message, no longer than the 256 bytes agreed, under the
    /// request's tag, and an error or the reply to the request's type. The session's fids are
    /// still each its own. That a reply's fields are all there is not held here: the tests read
    /// each reply back, and with that asked here too the harness of an attach, an open and a
    /// create took 426 s (once, an arm64 Mac, 2026-12-28).
    fn held(
        session: &Session<'_, 5>,
        answered: Option<usize>,
        tag: u16,
        asked: u8,
        reply: &[u8; 300],
    ) {
        let Some(answered) = answered else {
            panic!("no answer, with room for one");
        };
        assert!((HEADER..=256).contains(&answered));
        assert!(size(&reply[..answered]) == Ok(answered));
        assert!(reply[5..7] == tag.to_le_bytes());
        assert!(reply[4] == kind::RERROR || reply[4] == asked.wrapping_add(1));
        assert!(distinct(session));
    }

    /// The fids the harnesses below ask about: the session's four, and two it does not hold,
    /// the next number and the one that 9P keeps for no fid.
    const ASKED: [u32; 6] = [0, 1, 2, 3, 4, NOFID];

    /// A read's place in [`any_message_of`]'s list.
    const READ: u8 = 13;

    /// Sends a session that has begun ([`begun`]) any message of the type that `which` is the
    /// place of in [`any_message_of`]'s list, about `fid`, with any other fields, a first
    /// string of eight bytes or fewer and a second of two or fewer, as if it came under any
    /// tag in a frame of any length; the partition takes any number of the bytes written or
    /// refuses them. The answer is held as [`held`] says, after `covers` has seen it.
    ///
    /// It is of [`Session::respond`], which is given the message and not its frame: a
    /// frame's reading has harnesses of its own, and given any frame of 24 bytes or fewer to
    /// read and answer in one, Kani was stopped after ten minutes. And it is of one type and
    /// one fid at a time. One harness of every type but a walk, about any fid, passed in
    /// 220 s, in a run of the crate's harnesses that took 17 GB of memory at the most; one of
    /// every request but a walk and a read, about these six fids, was stopped after nine
    /// minutes. A read of the root with any count took more than 300 s, and was stopped,
    /// while each entry was written into what room the reply had left; with each written
    /// apart first, 13 s. Each was measured once, on an arm64 Mac, 2026-12-27, by harnesses
    /// that are not kept.
    fn of(
        which: u8,
        fid: u32,
        covers: impl Fn(&Session<'_, 5>, Option<usize>, &[u8; 300], Message),
    ) {
        let (first, second): ([u8; 8], [u8; 2]) = (kani::any(), kani::any());
        let (tag, length): (u16, usize) = (kani::any(), kani::any());
        any_message_of(
            which,
            fid,
            any_start(&first),
            any_start(&second),
            |message, _| {
                let mut session = begun(FILES);
                if which == READ {
                    let entry: usize = kani::any();
                    kani::assume(entry <= FILES.len());
                    session.fids[1] = Some(Fid {
                        fid: 1,
                        at: At::Root,
                        open: Some(Open {
                            read: true,
                            write: false,
                            offset: kani::any(),
                            entry,
                        }),
                    });
                }
                let mut reply = [0; 300];
                let answered = session.respond(&mut Any, length, tag, message, &mut reply);
                covers(&session, answered, &reply, message);
                held(&session, answered, tag, message.kind(), &reply);
            },
        );
    }

    /// Any version, auth or flush, and any reply sent as if it were a request, is answered
    /// without a panic, as [`held`] says ([`of`]): none of them names a fid of the session's.
    /// A reply is answered with an error. The longest loop is the harness's own, over the
    /// sixteen types.
    #[kani::proof]
    #[kani::unwind(18)]
    fn a_message_that_names_no_fid_is_answered_under_its_tag_within_the_size_agreed() {
        for which in [0, 2, 5, 1, 3, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22, 24] {
            of(which, kani::any(), |session, _, reply, message| {
                kani::cover!(reply[4] == kind::RVERSION && session.msize == 256);
                kani::cover!(reply[4] == kind::RVERSION && session.msize == 0);
                kani::cover!(reply[4] == kind::RFLUSH);
                kani::cover!(reply[4] == kind::RERROR && matches!(message, Message::Tauth { .. }));
                kani::cover!(reply[4] == kind::RERROR && matches!(message, Message::Rclunk));
                assert!(message.is_request() || reply[4] == kind::RERROR);
            });
        }
    }

    /// Any attach, open or create about each of six fids ([`ASKED`]) is answered without a
    /// panic, as [`held`] says ([`of`]). The longest loop is the comparing of eight bytes.
    #[kani::proof]
    #[kani::unwind(10)]
    fn an_attach_an_open_or_a_create_is_answered_under_its_tag_within_the_size_agreed() {
        for which in [7, 9, 11] {
            for fid in ASKED {
                of(which, fid, |_, _, reply, message| {
                    kani::cover!(reply[4] == kind::RATTACH);
                    kani::cover!(reply[4] == kind::ROPEN);
                    kani::cover!(
                        reply[4] == kind::RERROR && matches!(message, Message::Tattach { .. })
                    );
                    kani::cover!(
                        reply[4] == kind::RERROR && matches!(message, Message::Tcreate { .. })
                    );
                });
            }
        }
    }

    /// Any write, clunk or remove about each of six fids ([`ASKED`]) is answered without a
    /// panic, as [`held`] says ([`of`]). The longest loop is the comparing of eight bytes.
    #[kani::proof]
    #[kani::unwind(10)]
    fn a_write_a_clunk_or_a_remove_is_answered_under_its_tag_within_the_size_agreed() {
        for which in [15, 17, 19] {
            for fid in ASKED {
                of(which, fid, |_, _, reply, message| {
                    kani::cover!(reply[4] == kind::RWRITE);
                    kani::cover!(reply[4] == kind::RCLUNK);
                    kani::cover!(
                        reply[4] == kind::RERROR && matches!(message, Message::Twrite { .. })
                    );
                    kani::cover!(
                        reply[4] == kind::RERROR && matches!(message, Message::Tremove { .. })
                    );
                });
            }
        }
    }

    /// Any stat or wstat about each of six fids ([`ASKED`]) is answered without a panic, as
    /// [`held`] says ([`of`]). The longest loop is the comparing of eight bytes.
    #[kani::proof]
    #[kani::unwind(10)]
    fn a_stat_or_a_wstat_is_answered_under_its_tag_within_the_size_agreed() {
        for which in [21, 23] {
            for fid in ASKED {
                of(which, fid, |_, _, reply, message| {
                    kani::cover!(reply[4] == kind::RSTAT);
                    kani::cover!(
                        reply[4] == kind::RERROR && matches!(message, Message::Tstat { .. })
                    );
                    kani::cover!(
                        reply[4] == kind::RERROR && matches!(message, Message::Twstat { .. })
                    );
                });
            }
        }
    }

    /// Any read, from any offset and of any count, about each of six fids ([`ASKED`]) is
    /// answered without a panic, as [`held`] says ([`of`]). One of them is of a file of more
    /// bytes than the size agreed, which is what cuts its reply. The root's last read may have
    /// ended at any offset and before any of its files, or after the last. The longest loop is
    /// the comparing of eight bytes.
    #[kani::proof]
    #[kani::unwind(10)]
    fn a_read_is_answered_under_its_tag_within_the_size_agreed() {
        for fid in ASKED {
            of(READ, fid, |_, answered, reply, message| {
                // The root read on from its second file: that one's stat, and no more.
                kani::cover!(
                    answered == Some(crate::READ_REPLY + STAT + 5 + 9)
                        && matches!(message, Message::Tread { offset, .. } if offset != 0)
                );
                kani::cover!(answered == Some(256) && reply[4] == kind::RREAD);
                kani::cover!(answered == Some(crate::READ_REPLY + 1) && reply[4] == kind::RREAD);
                kani::cover!(
                    answered.is_some_and(|len| len > 100 && len < 200) && reply[4] == kind::RREAD
                );
                kani::cover!(reply[4] == kind::RERROR);
            });
        }
    }

    /// Any walk of three names or fewer, the first two of five bytes or fewer and the third of
    /// two or fewer, from any fid to any, that came under any tag in a frame of any length to
    /// a session that has begun ([`begun`]), given to [`Session::respond`], is answered
    /// without a panic, as [`held`] says, and a reply to it has no more qids than the walk
    /// had names. The longest loop is the comparing of a name of five bytes.
    #[kani::proof]
    #[kani::unwind(8)]
    fn any_walk_of_three_names_is_answered_under_its_tag_within_the_size_agreed() {
        let (a, b, c): ([u8; 5], [u8; 5], [u8; 2]) = (kani::any(), kani::any(), kani::any());
        let all = [any_start(&a), any_start(&b), any_start(&c)];
        let count: usize = kani::any();
        kani::assume(count <= 3);
        let mut scratch = [0; 18];
        let Ok(names) = Names::pack(&all[..count], &mut scratch) else {
            panic!("no room in the harness's buffer");
        };
        let (fid, newfid, tag, length): (u32, u32, u16, usize) =
            (kani::any(), kani::any(), kani::any(), kani::any());
        let walk = Message::Twalk { fid, newfid, names };
        let mut session = begun(FILES);
        let mut reply = [0; 300];
        let answered = session.respond(&mut Any, length, tag, walk, &mut reply);
        kani::cover!(reply[4] == kind::RWALK && reply[7] == 0);
        kani::cover!(reply[4] == kind::RWALK && reply[7] == 1 && count == 3);
        kani::cover!(reply[4] == kind::RWALK && reply[7] == 2);
        kani::cover!(reply[4] == kind::RWALK && reply[7] == 3);
        kani::cover!(reply[4] == kind::RERROR);
        held(&session, answered, tag, kind::TWALK, &reply);
        if reply[4] == kind::RWALK {
            assert!(usize::from(reply[7]) <= count);
        }
    }

    /// Any frame of 24 bytes or fewer that [`refuse`] is given, with any room of 64 bytes or
    /// fewer for the answer, gets the one error, whole, under the tag its sixth and seventh
    /// bytes are, or nothing: nothing, only if it is shorter than a header or the room is less
    /// than the error. There is no loop but the copying of bytes.
    #[kani::proof]
    #[kani::unwind(4)]
    fn what_is_no_message_gets_an_error_under_its_tag_or_nothing() {
        let request: [u8; 24] = kani::any();
        let (len, room): (usize, usize) = (kani::any(), kani::any());
        kani::assume(len <= 24 && room <= 64);
        let mut reply = [0; 64];
        let error = HEADER + 2 + said::NOT_A_MESSAGE.len();
        let answered = refuse(&request[..len], &mut reply[..room]);
        kani::cover!(answered.is_none() && len == 24);
        kani::cover!(answered.is_none() && room == 64);
        kani::cover!(answered.is_some() && len == HEADER && room == error);
        match answered {
            None => assert!(len < HEADER || room < error),
            Some(answered) => {
                assert!(len >= HEADER && answered == error);
                assert!(size(&reply[..answered]) == Ok(answered));
                assert!(reply[4] == kind::RERROR);
                assert!(reply[5] == request[5] && reply[6] == request[6]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use crate::Names;
    use std::vec;
    use std::vec::Vec;

    const TEXT: &[u8] = b"hello, from the server\n";
    const CONS: File = File {
        name: b"cons",
        path: 1,
        holds: Holds::Writes,
    };
    const HELLO: File = File {
        name: b"hello",
        path: 2,
        holds: Holds::Bytes(TEXT),
    };
    const FILES: &[File] = &[CONS, HELLO];

    const ROOT_QID: Qid = Qid {
        kind: QTDIR,
        version: 0,
        path: ROOT,
    };
    const CONS_QID: Qid = Qid {
        kind: QTAPPEND,
        version: 0,
        path: 1,
    };
    const HELLO_QID: Qid = Qid {
        kind: 0,
        version: 0,
        path: 2,
    };

    /// A stat as the server is to write it, made here field by field.
    fn stat(qid: Qid, mode: u32, length: u64, name: &[u8]) -> Vec<u8> {
        let mut out = [0; 128];
        let len = Stat {
            kind: 0,
            dev: 0,
            qid,
            mode,
            atime: 0,
            mtime: 0,
            length,
            name,
            uid: b"sys",
            gid: b"sys",
            muid: b"sys",
        }
        .write(&mut out)
        .unwrap();
        out[..len].to_vec()
    }

    fn root_stat() -> Vec<u8> {
        stat(ROOT_QID, 0x8000_0000 | 0o555, 0, b"/")
    }
    fn cons_stat() -> Vec<u8> {
        stat(CONS_QID, 0x4000_0000 | 0o222, 0, b"cons")
    }
    fn hello_stat() -> Vec<u8> {
        stat(HELLO_QID, 0o444, 23, b"hello")
    }

    /// What the partition took, and what it is to say instead of taking.
    #[derive(Default)]
    struct Taken {
        writes: Vec<(usize, Vec<u8>)>,
        clunked: Vec<usize>,
        fails: Option<&'static [u8]>,
        says: Option<usize>,
    }

    impl Sink for Taken {
        fn write(&mut self, file: usize, data: &[u8]) -> Result<usize, &'static [u8]> {
            if let Some(said) = self.fails {
                return Err(said);
            }
            self.writes.push((file, data.to_vec()));
            Ok(self.says.unwrap_or(data.len()))
        }
        fn clunked(&mut self, file: usize) {
            self.clunked.push(file);
        }
    }

    /// A session with four fids, what its partition took, the tag of its last request, and
    /// the room its replies have.
    struct Served {
        session: Session<'static, 4>,
        taken: Taken,
        tag: u16,
        room: usize,
    }

    impl Served {
        fn new(files: &'static [File]) -> Self {
            Self {
                session: Session::new(files, 4096).unwrap(),
                taken: Taken::default(),
                tag: 0,
                room: 4096,
            }
        }

        /// A session with 4096 bytes agreed, and fid 0 the root.
        fn started(files: &'static [File]) -> Self {
            let mut served = Self::new(files);
            served.expect(
                Message::Tversion {
                    msize: 8192,
                    version: b"9P2000",
                },
                Message::Rversion {
                    msize: 4096,
                    version: b"9P2000",
                },
            );
            served.attach(0);
            served
        }

        /// Sends `request` under a tag of its own, and gives the reply's bytes, which are a
        /// message under that tag.
        #[track_caller]
        fn ask(&mut self, request: Message) -> Vec<u8> {
            self.tag = self.tag.wrapping_add(7);
            let mut frame = vec![0; 16384];
            let len = request.write(self.tag, &mut frame).unwrap();
            let mut reply = vec![0xee; self.room];
            let len = self
                .session
                .handle(&mut self.taken, &frame[..len], &mut reply)
                .unwrap();
            reply.truncate(len);
            let (tag, _) = Message::read(&reply).unwrap();
            assert_eq!(tag, self.tag, "{request:?}");
            reply
        }

        #[track_caller]
        fn expect(&mut self, request: Message, reply: Message) {
            let got = self.ask(request);
            assert_eq!(
                Message::read(&got).map(|(_, message)| message),
                Ok(reply),
                "{request:?}"
            );
        }

        #[track_caller]
        fn refused(&mut self, request: Message, ename: &[u8]) {
            self.expect(request, Message::Rerror { ename });
        }

        #[track_caller]
        fn attach(&mut self, fid: u32) {
            self.expect(
                Message::Tattach {
                    fid,
                    afid: NOFID,
                    uname: b"b",
                    aname: b"",
                },
                Message::Rattach { qid: ROOT_QID },
            );
        }

        /// Walks from `fid` to `newfid` by `names`, and is answered with `qids`.
        #[track_caller]
        fn walk(&mut self, fid: u32, newfid: u32, names: &[&[u8]], qids: &[Qid]) {
            let (mut n, mut q) = ([0; 512], [0; 256]);
            self.expect(
                Message::Twalk {
                    fid,
                    newfid,
                    names: Names::pack(names, &mut n).unwrap(),
                },
                Message::Rwalk {
                    qids: Qids::pack(qids, &mut q).unwrap(),
                },
            );
        }

        /// Walks from `fid` to `newfid` by `names`, and is answered with an error.
        #[track_caller]
        fn no_walk(&mut self, fid: u32, newfid: u32, names: &[&[u8]], ename: &[u8]) {
            let mut n = [0; 512];
            let names = Names::pack(names, &mut n).unwrap();
            self.refused(Message::Twalk { fid, newfid, names }, ename);
        }

        /// The fid is where this stat says, by a stat request.
        #[track_caller]
        fn is_at(&mut self, fid: u32, stat: &[u8]) {
            self.expect(Message::Tstat { fid }, Message::Rstat { stat });
        }

        #[track_caller]
        fn unknown(&mut self, fid: u32) {
            self.refused(Message::Tstat { fid }, b"unknown fid");
        }

        #[track_caller]
        fn open(&mut self, fid: u32, mode: u8, qid: Qid) {
            self.expect(
                Message::Topen { fid, mode },
                Message::Ropen { qid, iounit: 0 },
            );
        }

        #[track_caller]
        fn read(&mut self, fid: u32, offset: u64, count: u32, data: &[u8]) {
            self.expect(
                Message::Tread { fid, offset, count },
                Message::Rread { data },
            );
        }
    }

    /// One request of each of the thirteen kinds, about `fid`.
    fn requests(fid: u32) -> [Message<'static>; 13] {
        [
            Message::Tversion {
                msize: 4096,
                version: b"9P2000",
            },
            Message::Tflush { oldtag: 1 },
            Message::Tauth {
                afid: 9,
                uname: b"b",
                aname: b"",
            },
            Message::Tattach {
                fid: 9,
                afid: NOFID,
                uname: b"b",
                aname: b"",
            },
            Message::Twalk {
                fid,
                newfid: fid,
                names: Names::NONE,
            },
            Message::Topen { fid, mode: OREAD },
            Message::Tcreate {
                fid,
                name: b"new",
                perm: 0o666,
                mode: OWRITE,
            },
            Message::Tread {
                fid,
                offset: 0,
                count: 100,
            },
            Message::Twrite {
                fid,
                offset: 0,
                data: b"abc",
            },
            Message::Tclunk { fid },
            Message::Tremove { fid },
            Message::Tstat { fid },
            Message::Twstat { fid, stat: &[] },
        ]
    }

    /// One reply of each of the fourteen kinds.
    fn replies() -> [Message<'static>; 14] {
        [
            Message::Rversion {
                msize: 4096,
                version: b"9P2000",
            },
            Message::Rauth { aqid: ROOT_QID },
            Message::Rerror { ename: b"no" },
            Message::Rflush,
            Message::Rattach { qid: ROOT_QID },
            Message::Rwalk { qids: Qids::NONE },
            Message::Ropen {
                qid: ROOT_QID,
                iounit: 0,
            },
            Message::Rcreate {
                qid: ROOT_QID,
                iounit: 0,
            },
            Message::Rread { data: b"abc" },
            Message::Rwrite { count: 3 },
            Message::Rclunk,
            Message::Rremove,
            Message::Rstat { stat: &[] },
            Message::Rwstat,
        ]
    }

    /// The session Kani's harness starts from ([`begun`]) is what these requests leave of a
    /// new one: a version, an attach, and three walks from the root, each opened: to the root
    /// itself, to read, to the first file, to write, and to the second, to read.
    #[test]
    fn the_session_kani_starts_from_is_what_its_requests_make() {
        let mut session: Session<5> = Session::new(FILES, 256).unwrap();
        assert_ne!(session, begun(FILES));
        let mut packed = [[0; 8]; 2];
        let [cons, hello] = &mut packed;
        let none = Names::pack(&[], &mut []).unwrap();
        let cons = Names::pack(&[b"cons"], cons).unwrap();
        let hello = Names::pack(&[b"hello"], hello).unwrap();
        let (version, uname) = (VERSION, &b""[..]);
        let walk = |newfid, names| Message::Twalk {
            fid: 0,
            newfid,
            names,
        };
        let open = |fid, mode| Message::Topen { fid, mode };
        let requests = [
            Message::Tversion {
                msize: 256,
                version,
            },
            Message::Tattach {
                fid: 0,
                afid: NOFID,
                uname,
                aname: uname,
            },
            walk(1, none),
            open(1, OREAD),
            walk(2, cons),
            open(2, OWRITE),
            walk(3, hello),
            open(3, OREAD),
        ];
        let (mut frame, mut reply) = ([0; 64], [0; 256]);
        for (index, request) in requests.iter().enumerate() {
            let len = request.write(1, &mut frame).unwrap();
            let answered = session.handle(&mut Taken::default(), &frame[..len], &mut reply);
            let (_, read) = Message::read(&reply[..answered.unwrap()]).unwrap();
            assert_eq!(read.kind(), request.kind() + 1, "{index}: {read:?}");
            assert_eq!(session == begun(FILES), index == requests.len() - 1);
        }
    }

    /// A root is files with names that a walk can carry, each with a name and a number of its
    /// own, for a server whose messages can be 256 bytes.
    #[test]
    fn a_root_is_files_each_with_a_name_and_a_number_of_its_own() {
        fn made(files: &[File]) -> Result<(), NoSession> {
            Session::<4>::new(files, 4096).map(|_| ())
        }
        let named = |name: &'static [u8]| File { name, ..CONS };
        assert_eq!(made(&[]), Ok(()));
        assert_eq!(made(FILES), Ok(()));
        for name in [
            &b""[..],
            b".",
            b"..",
            b"a/b",
            b"/",
            b"\xff",
            b"a\0",
            &[b'a'; 29],
        ] {
            assert_eq!(
                made(&[HELLO, named(name)]),
                Err(NoSession::Name),
                "{name:?}"
            );
        }
        for name in [&b"..."[..], b"a.b", b" ", &[b'a'; 28], "é".as_bytes()] {
            assert_eq!(made(&[HELLO, named(name)]), Ok(()), "{name:?}");
        }
        let same_name = File { path: 3, ..CONS };
        assert_eq!(made(&[CONS, HELLO, same_name]), Err(NoSession::SameName));
        let same_path = File { path: 1, ..HELLO };
        assert_eq!(made(&[CONS, same_path]), Err(NoSession::Path));
        let root_s = File {
            path: ROOT,
            ..HELLO
        };
        assert_eq!(made(&[CONS, root_s]), Err(NoSession::Path));
        assert_eq!(
            Session::<4>::new(FILES, 255).map(|_| ()),
            Err(NoSession::Small)
        );
        assert_eq!(Session::<4>::new(FILES, 256).map(|_| ()), Ok(()));
    }

    /// Before a version is agreed, every request but a version and a flush is answered with
    /// an error; and a reply is no request, before one or after.
    #[test]
    fn nothing_is_answered_before_a_version_but_a_version_and_a_flush() {
        let mut served = Served::new(FILES);
        for request in requests(0).into_iter().skip(2) {
            served.refused(request, b"no version agreed");
        }
        served.expect(Message::Tflush { oldtag: 1 }, Message::Rflush);
        assert_eq!(served.session.msize(), 0);
        for reply in replies() {
            served.refused(reply, b"not a request");
        }
        // None of them did anything: the session is a new one's.
        assert_eq!(served.session, Session::new(FILES, 4096).unwrap());
        assert!(served.taken.writes.is_empty());
        let mut served = Served::started(FILES);
        for reply in replies() {
            served.refused(reply, b"not a request");
        }
        // Fid 0 is still the root, and nothing was written.
        served.is_at(0, &root_stat());
        assert!(served.taken.writes.is_empty());
    }

    /// A version agrees the smaller of the two sizes, for 9P2000 or a 9P2000 with a suffix
    /// after a period, and starts the session again: the fids before it are gone. Another
    /// version is answered `unknown`, and a size under 256 with an error, and after either
    /// there is no session.
    #[test]
    fn a_version_agrees_the_smaller_size_and_starts_the_session_again() {
        let mut served = Served::new(FILES);
        for (msize, version, agreed) in [
            (8192, &b"9P2000"[..], 4096),
            (4096, b"9P2000", 4096),
            (4095, b"9P2000", 4095),
            (256, b"9P2000", 256),
            (u32::MAX, b"9P2000.u", 4096),
            (300, b"9P2000.", 300),
        ] {
            served.expect(
                Message::Tversion { msize, version },
                Message::Rversion {
                    msize: agreed,
                    version: b"9P2000",
                },
            );
            assert_eq!(served.session.msize(), agreed);
            served.attach(0);
            served.attach(1);
        }
        for version in [
            &b""[..],
            b"9P",
            b"9P2001",
            b"9P20000",
            b"9P2000u",
            b"9p2000",
            b"9P1999.9P2000",
        ] {
            served.attach(2);
            served.expect(
                Message::Tversion {
                    msize: 8192,
                    version,
                },
                Message::Rversion {
                    msize: 4096,
                    version: b"unknown",
                },
            );
            assert_eq!(served.session.msize(), 0, "{version:?}");
            served.refused(Message::Tstat { fid: 2 }, b"no version agreed");
            // The session that comes next has none of the fids of the one before.
            served.expect(
                Message::Tversion {
                    msize: 8192,
                    version: b"9P2000",
                },
                Message::Rversion {
                    msize: 4096,
                    version: b"9P2000",
                },
            );
            for fid in 0..3 {
                served.unknown(fid);
            }
        }
        served.attach(2);
        for msize in [0, 1, 255] {
            let version = b"9P2000";
            served.refused(
                Message::Tversion { msize, version },
                b"message size too small",
            );
            assert_eq!(served.session.msize(), 0);
            served.refused(Message::Tstat { fid: 2 }, b"no version agreed");
        }
    }

    /// An attach makes its fid the root, with no authentication: an auth is refused, and so
    /// is an attach that names an auth's fid, or a fid in use.
    #[test]
    fn an_attach_makes_its_fid_the_root_and_there_is_no_auth() {
        let mut served = Served::started(FILES);
        served.is_at(0, &root_stat());
        let (uname, aname) = (&b"b"[..], &b""[..]);
        served.refused(
            Message::Tattach {
                fid: 0,
                afid: NOFID,
                uname,
                aname,
            },
            b"fid in use",
        );
        for afid in [0, 1, NOFID - 1] {
            served.refused(
                Message::Tattach {
                    fid: 1,
                    afid,
                    uname,
                    aname,
                },
                b"no authentication",
            );
        }
        served.refused(
            Message::Tauth {
                afid: 1,
                uname,
                aname,
            },
            b"no authentication",
        );
        served.unknown(1);
        // Whoever attaches, and to whatever tree it names, gets this channel's root.
        served.expect(
            Message::Tattach {
                fid: NOFID,
                afid: NOFID,
                uname: b"someone else",
                aname: b"another tree",
            },
            Message::Rattach { qid: ROOT_QID },
        );
        served.is_at(NOFID, &root_stat());
    }

    /// A walk goes from the root to a file by its name, whole, and the new fid is there; a
    /// name that is not in the root stops it, with an error if it is the first and the qids
    /// before it if not, and the new fid is as it was. No walk leaves a file, and none goes
    /// by a fid that is open, or to one in use.
    #[test]
    fn a_walk_goes_by_the_names_in_the_root_and_stops_at_one_that_is_not() {
        let mut served = Served::started(FILES);
        // No names: the new fid is where the old is.
        served.walk(0, 1, &[], &[]);
        served.is_at(1, &root_stat());
        served.walk(0, 2, &[b"cons"], &[CONS_QID]);
        served.is_at(2, &cons_stat());
        served.walk(0, 3, &[b"hello"], &[HELLO_QID]);
        served.is_at(3, &hello_stat());
        // The table is full, and a clunk makes room.
        served.no_walk(0, 4, &[], b"no free fid");
        served.expect(Message::Tclunk { fid: 1 }, Message::Rclunk);
        // A name that is not there, first: an error. Later: the qids up to it. Either way no
        // new fid.
        for name in [
            &b"nope"[..],
            b"con",
            b"CONS",
            b"cons ",
            b"hello\0",
            b"",
            b".",
        ] {
            served.no_walk(0, 1, &[name], b"file not found");
            served.unknown(1);
            served.walk(0, 1, &[b"..", name], &[ROOT_QID]);
            served.unknown(1);
        }
        served.walk(0, 1, &[b"cons", b"nope"], &[CONS_QID]);
        served.unknown(1);
        served.walk(0, 1, &[b"hello", b".."], &[HELLO_QID]);
        served.unknown(1);
        // The root's parent is the root.
        served.walk(
            0,
            1,
            &[b"..", b"..", b"hello"],
            &[ROOT_QID, ROOT_QID, HELLO_QID],
        );
        served.is_at(1, &hello_stat());
        served.expect(Message::Tclunk { fid: 1 }, Message::Rclunk);
        served.walk(0, 1, &[&b".."[..]; 16], &[ROOT_QID; 16]);
        served.is_at(1, &root_stat());
        // A fid walked onto itself moves only by a whole walk.
        served.walk(1, 1, &[b"hello", b"nope"], &[HELLO_QID]);
        served.is_at(1, &root_stat());
        served.no_walk(1, 1, &[b"nope"], b"file not found");
        served.is_at(1, &root_stat());
        served.walk(1, 1, &[b"hello"], &[HELLO_QID]);
        served.is_at(1, &hello_stat());
        served.walk(1, 1, &[], &[]);
        served.is_at(1, &hello_stat());
        // From a file there is no walk but the one of no names.
        served.expect(Message::Tclunk { fid: 3 }, Message::Rclunk);
        for name in [&b".."[..], b"cons", b"hello"] {
            served.no_walk(1, 1, &[name], b"not a directory");
            served.is_at(1, &hello_stat());
            served.no_walk(2, 9, &[name], b"not a directory");
            served.unknown(9);
        }
        served.walk(2, 3, &[], &[]);
        served.is_at(3, &cons_stat());
        // A fid in use is no new fid, an unknown one no start, and an open one neither.
        served.no_walk(0, 2, &[], b"fid in use");
        served.no_walk(0, 2, &[b"hello"], b"fid in use");
        served.is_at(2, &cons_stat());
        served.no_walk(9, 9, &[], b"unknown fid");
        served.expect(Message::Tclunk { fid: 3 }, Message::Rclunk);
        served.no_walk(9, 3, &[], b"unknown fid");
        served.unknown(3);
        served.open(1, OREAD, HELLO_QID);
        served.no_walk(1, 3, &[], b"fid is open");
        served.no_walk(1, 1, &[], b"fid is open");
        served.unknown(3);
    }

    /// An open is for what the file holds: bytes are opened to read, a file that takes writes
    /// to write, with or without truncating, and the root to read. Nothing is opened to
    /// execute or to be removed on its close, or twice, or with a mode bit there is not.
    #[test]
    fn an_open_is_for_what_the_file_holds() {
        const MODES: [u8; 12] = [
            OREAD,
            OWRITE,
            ORDWR,
            OEXEC,
            OREAD | OTRUNC,
            OWRITE | OTRUNC,
            ORDWR | OTRUNC,
            OEXEC | OTRUNC,
            OREAD | ORCLOSE,
            OWRITE | ORCLOSE,
            ORDWR | ORCLOSE,
            OWRITE | OTRUNC | ORCLOSE,
        ];
        let is_a_directory = [
            OWRITE,
            ORDWR,
            OREAD | OTRUNC,
            OWRITE | OTRUNC,
            ORDWR | OTRUNC,
        ];
        type Case<'a> = (&'a [&'a [u8]], Qid, &'a [u8]);
        let cases: [Case; 3] = [
            (&[], ROOT_QID, &[OREAD]),
            (&[b"hello"], HELLO_QID, &[OREAD]),
            (&[b"cons"], CONS_QID, &[OWRITE, OWRITE | OTRUNC]),
        ];
        for (names, qid, allowed) in cases {
            for mode in MODES {
                let mut served = Served::started(FILES);
                served.walk(0, 1, names, &[qid][..names.len()]);
                let request = Message::Topen { fid: 1, mode };
                if allowed.contains(&mode) {
                    served.open(1, mode, qid);
                    served.refused(request, b"fid is open");
                    continue;
                }
                let directory = names.is_empty() && is_a_directory.contains(&mode);
                served.refused(
                    request,
                    if directory {
                        b"is a directory"
                    } else {
                        b"permission denied"
                    },
                );
                // The fid is not open: it can still be walked, and nothing is read or written
                // through it.
                served.refused(
                    Message::Tread {
                        fid: 1,
                        offset: 0,
                        count: 1,
                    },
                    b"fid is not open for that",
                );
                served.refused(
                    Message::Twrite {
                        fid: 1,
                        offset: 0,
                        data: b"x",
                    },
                    b"fid is not open for that",
                );
                served.walk(1, 1, &[], &[]);
            }
            for mode in [4, 8, 0x20, 0x80, 0xff, OREAD | 0x24] {
                let mut served = Served::started(FILES);
                served.walk(0, 1, names, &[qid][..names.len()]);
                served.refused(Message::Topen { fid: 1, mode }, b"bad open mode");
                served.walk(1, 1, &[], &[]);
            }
        }
        let mut served = Served::started(FILES);
        served.refused(
            Message::Topen {
                fid: 1,
                mode: OREAD,
            },
            b"unknown fid",
        );
        assert!(served.taken.writes.is_empty());
    }

    /// A file's bytes are read from the offset asked, as many as are asked for and are there,
    /// through a fid open to read, and through no other.
    #[test]
    fn a_file_s_bytes_are_read_from_the_offset_asked() {
        let mut served = Served::started(FILES);
        served.walk(0, 1, &[b"hello"], &[HELLO_QID]);
        served.refused(
            Message::Tread {
                fid: 1,
                offset: 0,
                count: 100,
            },
            b"fid is not open for that",
        );
        served.open(1, OREAD, HELLO_QID);
        assert_eq!(TEXT.len(), 23);
        served.read(1, 0, 100, TEXT);
        served.read(1, 0, 23, TEXT);
        served.read(1, 0, 22, &TEXT[..22]);
        served.read(1, 7, 4, b"from");
        served.read(1, 22, 100, b"\n");
        served.read(1, 0, 0, b"");
        // The same again: a file's read moves nothing.
        served.read(1, 7, 4, b"from");
        for offset in [23, 24, 1 << 32, u64::MAX] {
            served.read(1, offset, 100, b"");
        }
        served.refused(
            Message::Tread {
                fid: 9,
                offset: 0,
                count: 100,
            },
            b"unknown fid",
        );
        // A file that takes writes is not read, open or not.
        served.walk(0, 2, &[b"cons"], &[CONS_QID]);
        served.open(2, OWRITE, CONS_QID);
        served.refused(
            Message::Tread {
                fid: 2,
                offset: 0,
                count: 100,
            },
            b"fid is not open for that",
        );
        assert!(served.taken.writes.is_empty());
    }

    /// The root is read as its files' stats, whole and in order: from its start, or from where
    /// its last read ended, as many as fit in the count.
    #[test]
    fn the_root_is_read_as_its_files_stats_whole_and_in_order() {
        let (cons, hello) = (cons_stat(), hello_stat());
        let both = [&cons[..], &hello[..]].concat();
        let (one, two) = (cons.len() as u64, both.len() as u64);
        assert_eq!((one, two), (49 + 4 + 9, 2 * 49 + 4 + 5 + 18));
        let mut served = Served::started(FILES);
        served.refused(
            Message::Tread {
                fid: 0,
                offset: 0,
                count: 4096,
            },
            b"fid is not open for that",
        );
        served.open(0, OREAD, ROOT_QID);
        served.read(0, 0, 4096, &both);
        served.read(0, two, 4096, b"");
        served.read(0, two, 4096, b"");
        // From the start again, an entry at a time: a count with no room for the next entry
        // gets the ones before it.
        served.read(0, 0, two as u32 - 1, &cons);
        served.read(0, one, 4096, &hello);
        served.read(0, two, 4096, b"");
        served.read(0, 0, one as u32, &cons);
        served.read(0, one, hello.len() as u32, &hello);
        // An offset that is neither is refused, and so is a count with no room for an entry;
        // and neither moves where the next read may be.
        served.read(0, 0, one as u32, &cons);
        for offset in [1, one - 1, one + 1, two, u64::MAX] {
            served.refused(
                Message::Tread {
                    fid: 0,
                    offset,
                    count: 4096,
                },
                b"bad offset in a directory",
            );
        }
        for count in [0, 1, hello.len() as u32 - 1] {
            served.refused(
                Message::Tread {
                    fid: 0,
                    offset: one,
                    count,
                },
                b"count too small for a directory entry",
            );
        }
        served.read(0, one, 4096, &hello);
        // At the end there is nothing to read, whatever the count.
        served.read(0, two, 0, b"");
        // An entry there is no room for is not passed over for a shorter one after it.
        let mut served = Served::started(&[HELLO, CONS]);
        served.open(0, OREAD, ROOT_QID);
        served.refused(
            Message::Tread {
                fid: 0,
                offset: 0,
                count: cons.len() as u32,
            },
            b"count too small for a directory entry",
        );
        served.read(0, 0, both.len() as u32 - 1, &hello);
        served.read(0, hello.len() as u64, cons.len() as u32, &cons);
        // A root with no files reads as nothing.
        let mut served = Served::started(&[]);
        served.open(0, OREAD, ROOT_QID);
        served.read(0, 0, 4096, b"");
        served.read(0, 0, 0, b"");
    }

    /// What is written through a fid open to write goes to the partition, with the file's
    /// place in the list, in order and wherever the write says; and the reply says how much
    /// the partition took, or what it said. Nothing is written through another fid.
    #[test]
    fn what_is_written_goes_to_the_partition_through_a_fid_open_to_write() {
        let mut served = Served::started(FILES);
        let write = |fid, offset, data| Message::Twrite { fid, offset, data };
        served.walk(0, 1, &[b"cons"], &[CONS_QID]);
        served.refused(write(1, 0, b"no"), b"fid is not open for that");
        served.open(1, OWRITE, CONS_QID);
        served.expect(write(1, 0, b"abc"), Message::Rwrite { count: 3 });
        served.expect(write(1, 999, b"de"), Message::Rwrite { count: 2 });
        served.expect(write(1, 0, b""), Message::Rwrite { count: 0 });
        let all = [(0, b"abc".to_vec()), (0, b"de".to_vec()), (0, vec![])];
        assert_eq!(served.taken.writes, all);
        // The partition says how much it took, and no more than there was is believed.
        served.taken.says = Some(1);
        served.expect(write(1, 0, b"fgh"), Message::Rwrite { count: 1 });
        served.taken.says = Some(4);
        served.expect(write(1, 0, b"ijk"), Message::Rwrite { count: 3 });
        served.taken.says = None;
        served.taken.fails = Some(b"the line is down");
        served.refused(write(1, 0, b"lmn"), b"the line is down");
        served.taken.fails = None;
        assert_eq!(served.taken.writes.len(), 5);
        // Not through the root, a file of bytes, a fid that is not there, or one clunked.
        served.open(0, OREAD, ROOT_QID);
        served.refused(write(0, 0, b"no"), b"fid is not open for that");
        served.attach(2);
        served.walk(2, 2, &[b"hello"], &[HELLO_QID]);
        served.open(2, OREAD, HELLO_QID);
        served.refused(write(2, 0, b"no"), b"fid is not open for that");
        served.refused(write(9, 0, b"no"), b"unknown fid");
        served.expect(Message::Tclunk { fid: 1 }, Message::Rclunk);
        served.refused(write(1, 0, b"no"), b"unknown fid");
        assert_eq!(served.taken.writes.len(), 5);
        // The second file of a root is the partition's second.
        const OTHER: &[File] = &[
            HELLO,
            File {
                name: b"log",
                path: 7,
                holds: Holds::Writes,
            },
        ];
        let mut served = Served::started(OTHER);
        let log = Qid {
            kind: QTAPPEND,
            version: 0,
            path: 7,
        };
        served.walk(0, 1, &[b"log"], &[log]);
        served.open(1, OWRITE | OTRUNC, log);
        served.expect(write(1, 5, b"xyz"), Message::Rwrite { count: 3 });
        assert_eq!(served.taken.writes, [(1, b"xyz".to_vec())]);
    }

    /// A clunk frees its fid, open or not, for another use; a remove does too, and removes
    /// nothing.
    #[test]
    fn a_clunk_frees_its_fid_and_a_remove_does_and_removes_nothing() {
        for remove in [false, true] {
            let mut served = Served::started(FILES);
            let gone = |served: &mut Served, fid| {
                if remove {
                    served.refused(Message::Tremove { fid }, b"permission denied");
                    served.refused(Message::Tremove { fid }, b"unknown fid");
                } else {
                    served.expect(Message::Tclunk { fid }, Message::Rclunk);
                    served.refused(Message::Tclunk { fid }, b"unknown fid");
                }
                served.unknown(fid);
            };
            served.walk(0, 1, &[b"hello"], &[HELLO_QID]);
            served.walk(0, 2, &[b"cons"], &[CONS_QID]);
            served.open(2, OWRITE, CONS_QID);
            gone(&mut served, 1);
            gone(&mut served, 2);
            // The files are still there, and a fid used again is not open.
            served.walk(0, 2, &[b"hello"], &[HELLO_QID]);
            served.walk(0, 1, &[b"cons"], &[CONS_QID]);
            served.refused(
                Message::Twrite {
                    fid: 1,
                    offset: 0,
                    data: b"x",
                },
                b"fid is not open for that",
            );
            served.attach(3);
            gone(&mut served, 3);
            gone(&mut served, 0);
            served.attach(0);
            served.is_at(1, &cons_stat());
            served.is_at(2, &hello_stat());
            assert!(served.taken.writes.is_empty());
        }
    }

    /// The partition is told when a fid open to write is let go, with the file's place in the
    /// list, once: by a clunk, by a remove, and by a version, whatever comes of it, each fid of
    /// the session it ends. It is told of no fid that is not open, or is open to read.
    #[test]
    fn the_partition_is_told_when_a_fid_open_to_write_is_let_go() {
        const OTHERS: &[File] = &[
            HELLO,
            CONS,
            File {
                name: b"log",
                path: 7,
                holds: Holds::Writes,
            },
        ];
        let log = Qid {
            kind: QTAPPEND,
            version: 0,
            path: 7,
        };
        let version = |msize, version| Message::Tversion { msize, version };
        let ends: [&[Message]; 5] = [
            &[
                Message::Tclunk { fid: 1 },
                Message::Tclunk { fid: 2 },
                Message::Tclunk { fid: 3 },
            ],
            &[
                Message::Tremove { fid: 1 },
                Message::Tremove { fid: 2 },
                Message::Tremove { fid: 3 },
            ],
            &[version(4096, b"9P2000")],
            &[version(4096, b"9P1")],
            &[version(1, b"9P2000")],
        ];
        for end in ends {
            let mut served = Served::started(OTHERS);
            // A walk to a file, open to nothing, is let go in silence.
            served.walk(0, 1, &[b"cons"], &[CONS_QID]);
            served.expect(Message::Tclunk { fid: 1 }, Message::Rclunk);
            served.walk(0, 1, &[b"log"], &[log]);
            served.open(1, OWRITE, log);
            served.walk(0, 2, &[b"hello"], &[HELLO_QID]);
            served.open(2, OREAD, HELLO_QID);
            served.walk(0, 3, &[b"cons"], &[CONS_QID]);
            served.open(3, OWRITE, CONS_QID);
            assert!(served.taken.clunked.is_empty());
            for request in end {
                served.ask(*request);
            }
            assert_eq!(served.taken.clunked, [2, 1], "{end:?}");
            // Each is told of once.
            served.ask(version(4096, b"9P2000"));
            assert_eq!(served.taken.clunked, [2, 1], "{end:?}");
        }
    }

    /// An error's text is cut to what the size agreed has room for, where a character ends;
    /// and with less room than the smallest size a session is made with, a request is not done
    /// and gets no answer, so none is done and then answered with an error for want of room.
    #[test]
    fn a_long_error_is_cut_and_no_request_is_done_without_room_for_its_reply() {
        const LONG: &[u8] = &[b'x'; 300];
        // A character of three bytes that begins one, two and three bytes before the room ends.
        const TEXTS: [&str; 3] = [
            concat!("0123456789", "\u{20ac}"),
            concat!("012345678", "\u{20ac}"),
            concat!("01234567", "\u{20ac}"),
        ];
        assert_eq!(cut(TEXTS[0].as_bytes(), 11), b"0123456789");
        assert_eq!(cut(TEXTS[1].as_bytes(), 11), b"012345678");
        assert_eq!(cut(TEXTS[2].as_bytes(), 11), TEXTS[2].as_bytes());
        assert_eq!(cut("\u{1f600}".as_bytes(), 3), b"");
        assert_eq!(cut(b"abc", 0), b"");
        assert_eq!(cut(b"", 4), b"");
        let write = Message::Twrite {
            fid: 1,
            offset: 0,
            data: b"abc",
        };
        let mut served = Served::new(FILES);
        served.expect(
            Message::Tversion {
                msize: 256,
                version: b"9P2000",
            },
            Message::Rversion {
                msize: 256,
                version: b"9P2000",
            },
        );
        served.attach(0);
        served.walk(0, 1, &[b"cons"], &[CONS_QID]);
        served.open(1, OWRITE, CONS_QID);
        served.taken.fails = Some(LONG);
        let reply = served.ask(write);
        assert_eq!(reply.len(), 256);
        let ename = &LONG[..256 - 9];
        assert_eq!(
            Message::read(&reply),
            Ok((served.tag, Message::Rerror { ename }))
        );
        // Every request, with a byte less than the room for a reply that a session needs.
        served.taken.fails = None;
        let mut requests = requests(0).to_vec();
        requests.extend([write, Message::Tclunk { fid: 1 }]);
        let mut names = [0; 64];
        let up = Names::pack(&[&b".."[..]; 8], &mut names).unwrap();
        requests.push(Message::Twalk {
            fid: 0,
            newfid: 9,
            names: up,
        });
        let before = served.session.clone();
        for request in requests {
            let (mut frame, mut reply) = ([0; 256], [0; 255]);
            let len = request.write(3, &mut frame).unwrap();
            let session = &mut served.session;
            let answered = session.handle(&mut served.taken, &frame[..len], &mut reply);
            assert_eq!(answered, None, "{request:?}");
            assert_eq!(served.session, before, "{request:?}");
        }
        assert!(served.taken.writes.is_empty() && served.taken.clunked.is_empty());
    }

    /// A stat says what the file is: the root a directory named `/`, a file of bytes its
    /// length and that it is read, a file that takes writes that it is append-only and
    /// written. Nothing is created, and no stat is changed; and a flush is answered.
    #[test]
    fn a_stat_says_what_the_file_is_and_nothing_is_created_or_changed() {
        let mut served = Served::started(FILES);
        served.walk(0, 1, &[b"cons"], &[CONS_QID]);
        served.walk(0, 2, &[b"hello"], &[HELLO_QID]);
        let (root, cons, hello) = (root_stat(), cons_stat(), hello_stat());
        // The bytes themselves, for the root: the stat made here is not all that says them.
        // Its size is of what follows the size: 59 bytes less 2.
        let bytes = [
            // The size, the type and the device.
            &[57, 0, 0, 0, 0, 0, 0, 0][..],
            // The qid: a directory, version 0, path 0.
            &[0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
            // The mode, a directory that all may read and search, and the two times.
            &[0x6d, 0x01, 0, 0x80, 0, 0, 0, 0, 0, 0, 0, 0],
            // The length.
            &[0, 0, 0, 0, 0, 0, 0, 0],
            // The name, and the three owners.
            b"\x01\x00/\x03\x00sys\x03\x00sys\x03\x00sys",
        ]
        .concat();
        assert_eq!(bytes.len(), 59);
        assert_eq!(root, bytes);
        for _ in 0..2 {
            served.is_at(0, &root);
            served.is_at(1, &cons);
            served.is_at(2, &hello);
            for fid in 0..3 {
                served.refused(
                    Message::Tcreate {
                        fid,
                        name: b"new",
                        perm: 0o666,
                        mode: OWRITE,
                    },
                    b"permission denied",
                );
                served.refused(Message::Twstat { fid, stat: &root }, b"permission denied");
                served.refused(Message::Twstat { fid, stat: &[] }, b"permission denied");
            }
            served.no_walk(0, 3, &[b"new"], b"file not found");
        }
        let create = Message::Tcreate {
            fid: 9,
            name: b"new",
            perm: 0o666,
            mode: OWRITE,
        };
        served.refused(create, b"unknown fid");
        served.refused(Message::Twstat { fid: 9, stat: &[] }, b"unknown fid");
        // An open fid has its stat too, and a flush is answered whatever it names.
        served.open(2, OREAD, HELLO_QID);
        served.is_at(2, &hello);
        for oldtag in [0, 7, 0xffff] {
            served.expect(Message::Tflush { oldtag }, Message::Rflush);
        }
    }

    /// A frame that is no message is answered with an error under the tag its header gives,
    /// and changes nothing; one too short for a header gets no answer.
    #[test]
    fn a_frame_that_is_no_message_is_answered_with_an_error_under_its_tag() {
        let mut served = Served::started(FILES);
        let before = served.session.clone();
        let mut reply = [0; 64];
        let mut ask = |frame: &[u8]| {
            let len = served
                .session
                .handle(&mut served.taken, frame, &mut reply)?;
            let (tag, message) = Message::read(&reply[..len]).unwrap();
            assert_eq!(
                message,
                Message::Rerror {
                    ename: b"not a 9P2000 message"
                }
            );
            Some(tag)
        };
        // A clunk with a byte too many, a size that is not the frame's length, a type that is
        // no message's, and a header alone.
        assert_eq!(
            ask(&[12, 0, 0, 0, 120, 0x34, 0x12, 0, 0, 0, 0, 0]),
            Some(0x1234)
        );
        assert_eq!(
            ask(&[12, 0, 0, 0, 120, 0x34, 0x12, 0, 0, 0, 0]),
            Some(0x1234)
        );
        assert_eq!(ask(&[7, 0, 0, 0, 99, 0xfe, 0xca]), Some(0xcafe));
        assert_eq!(ask(&[7, 0, 0, 0, 120, 1, 0]), Some(1));
        assert_eq!(ask(&[0xff; 7]), Some(0xffff));
        for short in 0..7 {
            assert_eq!(ask(&[7, 0, 0, 0, 120, 1, 0][..short]), None, "{short}");
        }
        assert_eq!(served.session, before);
        assert!(served.taken.writes.is_empty());
        // With no room for the error, there is no answer.
        let frame = [7, 0, 0, 0, 99, 0xfe, 0xca];
        let mut small = [0; 28];
        let session = &mut served.session;
        assert_eq!(session.handle(&mut served.taken, &frame, &mut small), None);
        let mut enough = [0; 29];
        assert_eq!(
            session.handle(&mut served.taken, &frame, &mut enough),
            Some(29)
        );
    }

    /// No reply is longer than the size agreed, though more was asked for and there is room
    /// for more; and a request longer than it is answered with an error, and does nothing.
    #[test]
    fn no_reply_is_longer_than_the_size_agreed_and_no_request_longer_is_answered() {
        const LONG: &[File] = &[
            File {
                name: b"long",
                path: 5,
                holds: Holds::Bytes(&[b'x'; 600]),
            },
            CONS,
        ];
        let long = Qid {
            kind: 0,
            version: 0,
            path: 5,
        };
        for msize in [256, 300, 500] {
            let mut served = Served::new(LONG);
            let version = b"9P2000";
            served.expect(
                Message::Tversion { msize, version },
                Message::Rversion { msize, version },
            );
            served.attach(0);
            served.walk(0, 1, &[b"long"], &[long]);
            served.open(1, OREAD, long);
            for count in [u32::MAX, 4096, msize, msize - 10] {
                let reply = served.ask(Message::Tread {
                    fid: 1,
                    offset: 0,
                    count,
                });
                assert_eq!(reply.len(), msize as usize, "{count}");
                let data = &[b'x'; 600][..msize as usize - 11];
                assert_eq!(
                    Message::read(&reply),
                    Ok((served.tag, Message::Rread { data }))
                );
            }
            let reply = served.ask(Message::Tread {
                fid: 1,
                offset: 0,
                count: msize - 12,
            });
            assert_eq!(reply.len(), msize as usize - 1);
            // The root's read gives the entries that fit: each here is 62 bytes.
            served.walk(0, 2, &[b"cons"], &[CONS_QID]);
            served.open(0, OREAD, ROOT_QID);
            let reply = served.ask(Message::Tread {
                fid: 0,
                offset: 0,
                count: 4096,
            });
            assert_eq!(reply.len(), 11 + 62 + 62);
            // A write of the size agreed is taken, and one a byte longer is not.
            served.open(2, OWRITE, CONS_QID);
            let data = &[b'y'; 600][..msize as usize - 23];
            served.expect(
                Message::Twrite {
                    fid: 2,
                    offset: 0,
                    data,
                },
                Message::Rwrite { count: msize - 23 },
            );
            let data = &[b'z'; 600][..msize as usize - 22];
            served.refused(
                Message::Twrite {
                    fid: 2,
                    offset: 0,
                    data,
                },
                b"message longer than the size agreed",
            );
            assert_eq!(served.taken.writes.len(), 1);
            // A version is the one request that may be longer: it agrees the size anew.
            let padded = [b"9P2000."[..].to_vec(), vec![b'u'; 600]].concat();
            served.expect(
                Message::Tversion {
                    msize: 4096,
                    version: &padded,
                },
                Message::Rversion {
                    msize: 4096,
                    version: b"9P2000",
                },
            );
        }
        // The reply's room bounds it too, when it is the smaller; and a root's read then
        // gives the entries that fit: of four with the longest names there are, 86 bytes each,
        // three.
        const fn named(name: &'static [u8], path: u64) -> File {
            File {
                name,
                path,
                holds: Holds::Bytes(&[b'x'; 600]),
            }
        }
        const NAMES: [&[u8]; 4] = [
            &[b'a'; NAME_MOST],
            &[b'b'; NAME_MOST],
            &[b'c'; NAME_MOST],
            &[b'd'; NAME_MOST],
        ];
        const FOUR: &[File] = &[
            named(NAMES[0], 5),
            named(NAMES[1], 6),
            named(NAMES[2], 7),
            named(NAMES[3], 8),
        ];
        let mut served = Served::started(FOUR);
        served.walk(0, 1, &[NAMES[0]], &[long]);
        let entry = |name, path| stat(Qid { path, ..long }, 0o444, 600, name);
        served.is_at(1, &entry(NAMES[0], 5));
        served.open(1, OREAD, long);
        served.open(0, OREAD, ROOT_QID);
        served.room = 300;
        let reply = served.ask(Message::Tread {
            fid: 1,
            offset: 0,
            count: 4096,
        });
        assert_eq!(reply.len(), 300);
        let three = [entry(NAMES[0], 5), entry(NAMES[1], 6), entry(NAMES[2], 7)].concat();
        assert_eq!(three.len(), 3 * 86);
        served.read(0, 0, 4096, &three);
        served.read(0, 3 * 86, 4096, &entry(NAMES[3], 8));
        served.read(0, 4 * 86, 4096, b"");
    }

    /// Whatever the request and whatever its fid is, the reply is the request's own kind, one
    /// more than its number, or an error.
    #[test]
    fn a_reply_is_its_request_s_own_or_an_error() {
        type Setup = fn(&mut Served);
        let setups: [Setup; 6] = [
            |_| {},
            |served| served.walk(0, 1, &[], &[]),
            |served| served.walk(0, 1, &[b"hello"], &[HELLO_QID]),
            |served| {
                served.walk(0, 1, &[b"hello"], &[HELLO_QID]);
                served.open(1, OREAD, HELLO_QID);
            },
            |served| {
                served.walk(0, 1, &[b"cons"], &[CONS_QID]);
                served.open(1, OWRITE, CONS_QID);
            },
            |served| {
                served.walk(0, 1, &[], &[]);
                served.open(1, OREAD, ROOT_QID);
            },
        ];
        let (mut own, mut errors) = (0, 0);
        for setup in setups {
            for request in requests(1) {
                let mut served = Served::started(FILES);
                setup(&mut served);
                let reply = served.ask(request);
                let (_, message) = Message::read(&reply).unwrap();
                if message.kind() == request.kind() + 1 {
                    own += 1;
                } else {
                    assert!(matches!(message, Message::Rerror { .. }), "{request:?}");
                    errors += 1;
                }
            }
        }
        assert_eq!(own + errors, 6 * 13);
        assert!(own >= 20 && errors >= 20, "{own} {errors}");
    }
}
