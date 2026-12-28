//! 9P2000's messages as bytes: reading one from a frame, and writing one into a buffer, with no
//! allocation and no `unsafe`. It is for the RISC-V computer's partitions, whose services are to
//! be 9P servers (`docs/riscv-computer.md`, step 4). No partition speaks it yet.
//!
//! The format is the Plan 9 manual's, section 5 (plan9foundation/plan9 at ed1a9c21,
//! `sys/man/5/0intro`, `stat` and `walk`, with the message numbers of `sys/include/fcall.h`): a
//! message is `size[4] type[1] tag[2]` and then its type's fields, integers least byte first, a
//! string a two-byte count and that many bytes. What is read borrows from the frame.
//!
//! A frame is read as a message only when:
//!
//! - its size field is its length, and its type is one of 9P2000's twenty-seven;
//! - every field is there, and nothing is left after the last;
//! - a walk has sixteen names at the most, and its reply sixteen qids;
//! - the count of a read's reply, or of a write, is the data that follows it.
//!
//! So a frame that is read has one writing, the bytes it was read from. Verus proves that of the
//! function [`Message::read`] is one call of, for every frame: it gives a tag and a message exactly
//! when the message can be written, the frame is no longer than a size field can say, and the frame
//! is that message's with that tag, by the layout that `layout.rs` writes out from the manual
//! (below). That [`Message::write`] gives those bytes back, the tests hold of Plan 9's frames and
//! Kani to a bound; nothing holds it of every message. That is narrower than Plan 9's own reader,
//! which takes a buffer with more after the message (`sys/src/libc/9sys/convM2S.c`); here the
//! transport is to cut the frame ([`size`]).
//!
//! What it doesn't do: check a string's text, which is any bytes here ([`text`] is the check, for
//! a server to make of the names it acts on); look inside the stat of a stat's reply or of a
//! wstat, which [`Stat::read`] does; keep a session's tags, fids or its message size; or carry a
//! frame anywhere.
//!
//! Its rules are the tests below. They read and write Plan 9's own bytes: each frame in them is
//! what Plan 9's `convS2M` or `convD2M` writes for those fields, at that commit, which the test
//! `the_frames_are_what_plan_9_s_own_c_writes` builds to see (`plan9/driver.c`). Kani checks,
//! to a bound, that no frame makes it panic, that a message is written into room for it and
//! refused any less, and that what is written is read back as the message (`checks`, below).
//!
//! The reader of a frame is proved, with Verus: the function [`Message::read`] is one call
//! of, [`size`] and the cursor under them each return what their contract says, for a frame of
//! any length. `Message::read` itself carries no contract. A contract is the attributes on its
//! function, which only Verus sees (`cfg(verus_keep_ghost)`): the compilers that build this
//! crate read the functions and nothing more, and the crate depends on nothing. What the
//! contracts hold the reader to is written after the cursor (`s_read`), and `layout.rs` proves
//! that it is the layout written there and nothing else. That the layout there is the manual's
//! is read, not proved. Not in the proof: the writer; what the iterators over a walk's names
//! and its reply's qids give; [`Stat`]; a server's side of a channel ([`serve`]); the page
//! ([`page`]) and the channel ([`channel`]).

#![no_std]
#![forbid(unsafe_code)]

#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

pub mod channel;
#[cfg(verus_keep_ghost)]
mod layout;
pub mod page;
pub mod serve;

/// The protocol's name, in a version message.
pub const VERSION: &[u8] = b"9P2000";
/// The tag of a version message, which no request's is (`NOTAG`).
pub const NOTAG: u16 = 0xffff;
/// The fid that is none: an attach's `afid` where nothing was authenticated (`NOFID`).
pub const NOFID: u32 = 0xffff_ffff;
/// The most names in a walk, and the most qids in its reply (`MAXWELEM`).
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const WALK: usize = 16;
/// The bytes every message begins with: size\[4\], type\[1\], tag\[2\].
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const HEADER: usize = 7;
/// A qid's bytes: type\[1\], version\[4\], path\[8\].
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const QID: usize = 13;
/// The bytes a read's reply has before its data: a header and count\[4\].
pub const READ_REPLY: usize = HEADER + 4;
/// A stat's bytes when its four strings are empty (`STATFIXLEN`).
pub const STAT: usize = 49;

/// Why a frame is not read, or a message not written.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The bytes end before a field does.
    Short,
    /// The size field is not the frame's length, or is under a header's.
    Size,
    /// Bytes are left after the last field.
    Long,
    /// The type is none of 9P2000's.
    Kind,
    /// More than sixteen names in a walk, or qids in its reply.
    Many,
    /// Writing: a string or a stat is past 65,535 bytes, or data or the message past a
    /// four-byte count.
    Big,
    /// Writing: the buffer is too small for the message.
    Room,
}

/// The server's name for a file: two files of one server are the same when their qids are.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Qid {
    /// The file's type: a directory, append-only and so on, the top byte of its mode.
    pub kind: u8,
    /// The file's version, which a server raises when the file changes.
    pub version: u32,
    /// The file's number, which no other file of the server has.
    pub path: u64,
}

/// The message numbers (`fcall.h`). A request's is even, and its reply's one more. 106 would be
/// a request of `Rerror`'s, and is no message.
mod kind {
    #[cfg(verus_keep_ghost)]
    use vstd::prelude::*;

    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TVERSION: u8 = 100;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RVERSION: u8 = 101;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TAUTH: u8 = 102;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RAUTH: u8 = 103;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TATTACH: u8 = 104;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RATTACH: u8 = 105;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RERROR: u8 = 107;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TFLUSH: u8 = 108;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RFLUSH: u8 = 109;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TWALK: u8 = 110;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RWALK: u8 = 111;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TOPEN: u8 = 112;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const ROPEN: u8 = 113;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TCREATE: u8 = 114;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RCREATE: u8 = 115;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TREAD: u8 = 116;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RREAD: u8 = 117;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TWRITE: u8 = 118;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RWRITE: u8 = 119;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TCLUNK: u8 = 120;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RCLUNK: u8 = 121;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TREMOVE: u8 = 122;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RREMOVE: u8 = 123;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TSTAT: u8 = 124;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RSTAT: u8 = 125;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const TWSTAT: u8 = 126;
    #[cfg_attr(verus_keep_ghost, verus_verify)]
    pub const RWSTAT: u8 = 127;
}

/// One message, without its tag. A string or data is the frame's own bytes.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Message<'a> {
    Tversion {
        msize: u32,
        version: &'a [u8],
    },
    Rversion {
        msize: u32,
        version: &'a [u8],
    },
    Tauth {
        afid: u32,
        uname: &'a [u8],
        aname: &'a [u8],
    },
    Rauth {
        aqid: Qid,
    },
    Rerror {
        ename: &'a [u8],
    },
    Tflush {
        oldtag: u16,
    },
    Rflush,
    Tattach {
        fid: u32,
        afid: u32,
        uname: &'a [u8],
        aname: &'a [u8],
    },
    Rattach {
        qid: Qid,
    },
    Twalk {
        fid: u32,
        newfid: u32,
        names: Names<'a>,
    },
    Rwalk {
        qids: Qids<'a>,
    },
    Topen {
        fid: u32,
        mode: u8,
    },
    Ropen {
        qid: Qid,
        iounit: u32,
    },
    Tcreate {
        fid: u32,
        name: &'a [u8],
        perm: u32,
        mode: u8,
    },
    Rcreate {
        qid: Qid,
        iounit: u32,
    },
    Tread {
        fid: u32,
        offset: u64,
        count: u32,
    },
    Rread {
        data: &'a [u8],
    },
    Twrite {
        fid: u32,
        offset: u64,
        data: &'a [u8],
    },
    Rwrite {
        count: u32,
    },
    Tclunk {
        fid: u32,
    },
    Rclunk,
    Tremove {
        fid: u32,
    },
    Rremove,
    Tstat {
        fid: u32,
    },
    /// The stat is the bytes as they came: [`Stat::read`] reads them.
    Rstat {
        stat: &'a [u8],
    },
    /// The stat is the bytes as they came: [`Stat::read`] reads them.
    Twstat {
        fid: u32,
        stat: &'a [u8],
    },
    Rwstat,
}

impl<'a> Message<'a> {
    /// Reads the message that `frame` is, and its tag. It is one call of the function Verus
    /// proves, `read`, and carries no contract itself.
    pub fn read(frame: &'a [u8]) -> Result<(u16, Self), Refused> {
        read(frame)
    }

    /// Writes the message with `tag` at the start of `out`, and gives its length. A message
    /// that is refused may have left its first bytes in `out`.
    pub fn write(&self, tag: u16, out: &mut [u8]) -> Result<usize, Refused> {
        let mut w = Writer { out, at: 0 };
        // The size, which is written when it is known.
        w.u32(0)?;
        w.u8(self.kind())?;
        w.u16(tag)?;
        match *self {
            Message::Tversion { msize, version } | Message::Rversion { msize, version } => {
                w.u32(msize)?;
                w.string(version)?;
            }
            Message::Tauth { afid, uname, aname } => {
                w.u32(afid)?;
                w.string(uname)?;
                w.string(aname)?;
            }
            Message::Rauth { aqid: qid } | Message::Rattach { qid } => w.qid(qid)?,
            Message::Rerror { ename } => w.string(ename)?,
            Message::Tflush { oldtag } => w.u16(oldtag)?,
            Message::Tattach {
                fid,
                afid,
                uname,
                aname,
            } => {
                w.u32(fid)?;
                w.u32(afid)?;
                w.string(uname)?;
                w.string(aname)?;
            }
            Message::Twalk { fid, newfid, names } => {
                w.u32(fid)?;
                w.u32(newfid)?;
                w.u16(names.count)?;
                w.put(names.bytes)?;
            }
            Message::Rwalk { qids } => {
                w.u16(qids.count)?;
                w.put(qids.bytes)?;
            }
            Message::Topen { fid, mode } => {
                w.u32(fid)?;
                w.u8(mode)?;
            }
            Message::Ropen { qid, iounit } | Message::Rcreate { qid, iounit } => {
                w.qid(qid)?;
                w.u32(iounit)?;
            }
            Message::Tcreate {
                fid,
                name,
                perm,
                mode,
            } => {
                w.u32(fid)?;
                w.string(name)?;
                w.u32(perm)?;
                w.u8(mode)?;
            }
            Message::Tread { fid, offset, count } => {
                w.u32(fid)?;
                w.u64(offset)?;
                w.u32(count)?;
            }
            Message::Rread { data } => w.data(data)?,
            Message::Twrite { fid, offset, data } => {
                w.u32(fid)?;
                w.u64(offset)?;
                w.data(data)?;
            }
            Message::Rwrite { count } => w.u32(count)?,
            Message::Tclunk { fid } | Message::Tremove { fid } | Message::Tstat { fid } => {
                w.u32(fid)?;
            }
            Message::Rstat { stat } => w.string(stat)?,
            Message::Twstat { fid, stat } => {
                w.u32(fid)?;
                w.string(stat)?;
            }
            Message::Rflush | Message::Rclunk | Message::Rremove | Message::Rwstat => {}
        }
        let size = u32::try_from(w.at).map_err(|_| Refused::Big)?;
        let at = w.at;
        w.at = 0;
        w.u32(size)?;
        Ok(at)
    }

    /// Writes a read's reply around data that is already in `out`: `count` bytes, from
    /// [`READ_REPLY`] on, where a server put them to save a copy. Gives the reply's length.
    pub fn write_read_reply(tag: u16, out: &mut [u8], count: usize) -> Result<usize, Refused> {
        let length = READ_REPLY.checked_add(count).ok_or(Refused::Big)?;
        if length > out.len() {
            return Err(Refused::Room);
        }
        let size = u32::try_from(length).map_err(|_| Refused::Big)?;
        let data = u32::try_from(count).map_err(|_| Refused::Big)?;
        let mut w = Writer { out, at: 0 };
        w.u32(size)?;
        w.u8(kind::RREAD)?;
        w.u16(tag)?;
        w.u32(data)?;
        Ok(length)
    }

    /// The message's number.
    pub fn kind(&self) -> u8 {
        match self {
            Message::Tversion { .. } => kind::TVERSION,
            Message::Rversion { .. } => kind::RVERSION,
            Message::Tauth { .. } => kind::TAUTH,
            Message::Rauth { .. } => kind::RAUTH,
            Message::Rerror { .. } => kind::RERROR,
            Message::Tflush { .. } => kind::TFLUSH,
            Message::Rflush => kind::RFLUSH,
            Message::Tattach { .. } => kind::TATTACH,
            Message::Rattach { .. } => kind::RATTACH,
            Message::Twalk { .. } => kind::TWALK,
            Message::Rwalk { .. } => kind::RWALK,
            Message::Topen { .. } => kind::TOPEN,
            Message::Ropen { .. } => kind::ROPEN,
            Message::Tcreate { .. } => kind::TCREATE,
            Message::Rcreate { .. } => kind::RCREATE,
            Message::Tread { .. } => kind::TREAD,
            Message::Rread { .. } => kind::RREAD,
            Message::Twrite { .. } => kind::TWRITE,
            Message::Rwrite { .. } => kind::RWRITE,
            Message::Tclunk { .. } => kind::TCLUNK,
            Message::Rclunk => kind::RCLUNK,
            Message::Tremove { .. } => kind::TREMOVE,
            Message::Rremove => kind::RREMOVE,
            Message::Tstat { .. } => kind::TSTAT,
            Message::Rstat { .. } => kind::RSTAT,
            Message::Twstat { .. } => kind::TWSTAT,
            Message::Rwstat => kind::RWSTAT,
        }
    }

    /// Whether it is a client's request and not a server's reply: a request's number is even.
    pub fn is_request(&self) -> bool {
        self.kind().is_multiple_of(2)
    }
}

/// Reads a frame's header: its type, its tag, and a reader of the fields after them. The size
/// field is to be the frame's length.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        match s_header(frame@) {
            Ok((kind, tag, rest)) => r is Ok && r->Ok_0.0 == kind && r->Ok_0.1 == tag && r->Ok_0.2.0@ == rest,
            Err(e) => r is Err && r->Err_0 == e,
        },
))]
fn header(frame: &[u8]) -> Result<(u8, u16, Reader<'_>), Refused> {
    let mut r = Reader(frame);
    let size = r.u32()?;
    let kind = r.u8()?;
    let tag = r.u16()?;
    match usize::try_from(size) {
        Ok(size) if size == frame.len() => Ok((kind, tag, r)),
        _ => Err(Refused::Size),
    }
}

/// Reads the message that `frame` is, and its tag: [`Message::read`].
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        match s_read(frame@) {
            Ok((tag, message)) => r is Ok && r->Ok_0.0 == tag && message_view(r->Ok_0.1) == message,
            Err(e) => r is Err && r->Err_0 == e,
        },
))]
fn read<'a>(frame: &'a [u8]) -> Result<(u16, Message<'a>), Refused> {
    let (kind, tag, mut r) = header(frame)?;
    let message = fields(kind, &mut r)?;
    r.end()?;
    Ok((tag, message))
}

/// Reads the fields of the message whose type is `kind`: what follows the header.
#[cfg_attr(verus_keep_ghost, verus_verify)]
// Every type's fields are in this one function, and Verus's usual allowance for a function
// ran out on it: it stops a function at 30 million of its prover's units, and this one took
// 42.5 to 46.6 million over six of the prover's seeds (2026-12-28). So it is allowed ten times
// the usual.
#[cfg_attr(verus_keep_ghost, verifier::rlimit(100))]
#[cfg_attr(verus_keep_ghost, verus_spec(res =>
    ensures
        match s_fields(kind, old(r).0@) {
            Ok((message, rest)) => res is Ok && message_view(res->Ok_0) == message && final(r).0@ == rest,
            Err(e) => res is Err && res->Err_0 == e,
        },
))]
fn fields<'a>(kind: u8, r: &mut Reader<'a>) -> Result<Message<'a>, Refused> {
    Ok(match kind {
        kind::TVERSION => Message::Tversion {
            msize: r.u32()?,
            version: r.string()?,
        },
        kind::RVERSION => Message::Rversion {
            msize: r.u32()?,
            version: r.string()?,
        },
        kind::TAUTH => Message::Tauth {
            afid: r.u32()?,
            uname: r.string()?,
            aname: r.string()?,
        },
        kind::RAUTH => Message::Rauth { aqid: r.qid()? },
        kind::RERROR => Message::Rerror { ename: r.string()? },
        kind::TFLUSH => Message::Tflush { oldtag: r.u16()? },
        kind::RFLUSH => Message::Rflush,
        kind::TATTACH => Message::Tattach {
            fid: r.u32()?,
            afid: r.u32()?,
            uname: r.string()?,
            aname: r.string()?,
        },
        kind::RATTACH => Message::Rattach { qid: r.qid()? },
        kind::TWALK => Message::Twalk {
            fid: r.u32()?,
            newfid: r.u32()?,
            names: names(r)?,
        },
        kind::RWALK => Message::Rwalk { qids: qids(r)? },
        kind::TOPEN => Message::Topen {
            fid: r.u32()?,
            mode: r.u8()?,
        },
        kind::ROPEN => Message::Ropen {
            qid: r.qid()?,
            iounit: r.u32()?,
        },
        kind::TCREATE => Message::Tcreate {
            fid: r.u32()?,
            name: r.string()?,
            perm: r.u32()?,
            mode: r.u8()?,
        },
        kind::RCREATE => Message::Rcreate {
            qid: r.qid()?,
            iounit: r.u32()?,
        },
        kind::TREAD => Message::Tread {
            fid: r.u32()?,
            offset: r.u64()?,
            count: r.u32()?,
        },
        kind::RREAD => Message::Rread { data: r.data()? },
        kind::TWRITE => Message::Twrite {
            fid: r.u32()?,
            offset: r.u64()?,
            data: r.data()?,
        },
        kind::RWRITE => Message::Rwrite { count: r.u32()? },
        kind::TCLUNK => Message::Tclunk { fid: r.u32()? },
        kind::RCLUNK => Message::Rclunk,
        kind::TREMOVE => Message::Tremove { fid: r.u32()? },
        kind::RREMOVE => Message::Rremove,
        kind::TSTAT => Message::Tstat { fid: r.u32()? },
        kind::RSTAT => Message::Rstat { stat: r.string()? },
        kind::TWSTAT => Message::Twstat {
            fid: r.u32()?,
            stat: r.string()?,
        },
        kind::RWSTAT => Message::Rwstat,
        _ => return Err(Refused::Kind),
    })
}

/// Reads a walk's names: a count of sixteen at the most, and that many strings.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(res =>
    ensures
        match s_names(old(r).0@) {
            Ok((names, rest)) => res is Ok && names_view(res->Ok_0) == names && final(r).0@ == rest,
            Err(e) => res is Err && res->Err_0 == e,
        },
))]
fn names<'a>(r: &mut Reader<'a>) -> Result<Names<'a>, Refused> {
    let count = r.u16()?;
    if count as usize > WALK {
        return Err(Refused::Many);
    }
    let mut names = *r;
    r.strings(count)?;
    let bytes = names.bytes(names.0.len() - r.0.len())?;
    Ok(Names { count, bytes })
}

/// Reads a walk's reply's qids: a count of sixteen at the most, and that many qids.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(res =>
    ensures
        match s_qids(old(r).0@) {
            Ok((qids, rest)) => res is Ok && qids_view(res->Ok_0) == qids && final(r).0@ == rest,
            Err(e) => res is Err && res->Err_0 == e,
        },
))]
fn qids<'a>(r: &mut Reader<'a>) -> Result<Qids<'a>, Refused> {
    let count = r.u16()?;
    if count as usize > WALK {
        return Err(Refused::Many);
    }
    let bytes = r.bytes(count as usize * QID)?;
    Ok(Qids { count, bytes })
}

/// The length of the message that begins with `start`, by its size field: where a transport is
/// to cut the frame. Refused before the field's four bytes are there, and under a header's
/// length, which no message is.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        match s_u32(start@) {
            Ok((size, _)) => if size >= HEADER { r == Ok::<usize, Refused>(size as usize) } else { r == Err::<usize, Refused>(Refused::Size) },
            Err(e) => r == Err::<usize, Refused>(e),
        },
))]
pub fn size(start: &[u8]) -> Result<usize, Refused> {
    let mut r = Reader(start);
    let size = r.u32()?;
    match usize::try_from(size) {
        Ok(size) if size >= HEADER => Ok(size),
        _ => Err(Refused::Size),
    }
}

/// A message's string as text: UTF-8 with no NUL in it, which 9P allows in no string (`intro`:
/// "The NUL character is illegal in all text strings in 9P"). None when it is not that.
pub fn text(string: &[u8]) -> Option<&str> {
    match core::str::from_utf8(string) {
        Ok(text) if !string.contains(&0) => Some(text),
        _ => None,
    }
}

/// The names of a walk, as they are in its message: sixteen at the most.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Names<'a> {
    count: u16,
    /// `count` strings, and nothing more.
    bytes: &'a [u8],
}

impl<'a> Names<'a> {
    /// No names: a walk to where the fid is.
    pub const NONE: Names<'static> = Names {
        count: 0,
        bytes: &[],
    };

    /// Writes `names` into `out` as a walk carries them, for [`Message::Twalk`].
    pub fn pack(names: &[&[u8]], out: &'a mut [u8]) -> Result<Self, Refused> {
        let count = match u16::try_from(names.len()) {
            Ok(count) if names.len() <= WALK => count,
            _ => return Err(Refused::Many),
        };
        let mut w = Writer { out, at: 0 };
        for name in names {
            w.string(name)?;
        }
        let Writer { out, at } = w;
        let bytes: &'a [u8] = out;
        Ok(Self {
            count,
            bytes: bytes.get(..at).ok_or(Refused::Room)?,
        })
    }

    /// How many names.
    pub fn len(&self) -> usize {
        usize::from(self.count)
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The names, in the walk's order.
    pub fn iter(&self) -> NamesIter<'a> {
        NamesIter(Reader(self.bytes))
    }
}

/// The names of a walk, one after another ([`Names::iter`]).
#[derive(Clone, Debug)]
pub struct NamesIter<'a>(Reader<'a>);

impl<'a> Iterator for NamesIter<'a> {
    type Item = &'a [u8];

    fn next(&mut self) -> Option<&'a [u8]> {
        self.0.string().ok()
    }
}

/// The qids of a walk's reply, as they are in its message: sixteen at the most.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Qids<'a> {
    count: u16,
    /// `count` qids, and nothing more.
    bytes: &'a [u8],
}

impl<'a> Qids<'a> {
    /// No qids: the reply to a walk of no names.
    pub const NONE: Qids<'static> = Qids {
        count: 0,
        bytes: &[],
    };

    /// Writes `qids` into `out` as a walk's reply carries them, for [`Message::Rwalk`].
    pub fn pack(qids: &[Qid], out: &'a mut [u8]) -> Result<Self, Refused> {
        let count = match u16::try_from(qids.len()) {
            Ok(count) if qids.len() <= WALK => count,
            _ => return Err(Refused::Many),
        };
        let mut w = Writer { out, at: 0 };
        for qid in qids {
            w.qid(*qid)?;
        }
        let Writer { out, at } = w;
        let bytes: &'a [u8] = out;
        Ok(Self {
            count,
            bytes: bytes.get(..at).ok_or(Refused::Room)?,
        })
    }

    /// How many qids.
    pub fn len(&self) -> usize {
        usize::from(self.count)
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// The qids, in the walk's order.
    pub fn iter(&self) -> QidsIter<'a> {
        QidsIter(Reader(self.bytes))
    }
}

/// The qids of a walk's reply, one after another ([`Qids::iter`]).
#[derive(Clone, Debug)]
pub struct QidsIter<'a>(Reader<'a>);

impl Iterator for QidsIter<'_> {
    type Item = Qid;

    fn next(&mut self) -> Option<Qid> {
        self.0.qid().ok()
    }
}

/// What a server says of a file: a stat's reply, a wstat's request, and each entry of a
/// directory that is read (`stat`, in the manual's section 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stat<'a> {
    /// "For kernel use": the manual's `type`.
    pub kind: u16,
    /// "For kernel use".
    pub dev: u32,
    pub qid: Qid,
    /// Permissions and flags.
    pub mode: u32,
    /// The last access, in seconds since 1970.
    pub atime: u32,
    /// The last change, in seconds since 1970.
    pub mtime: u32,
    /// The file's length in bytes.
    pub length: u64,
    /// The file's name: `/` for a server's root.
    pub name: &'a [u8],
    /// The owner's name.
    pub uid: &'a [u8],
    /// The group's name.
    pub gid: &'a [u8],
    /// The name of who last changed the file.
    pub muid: &'a [u8],
}

impl<'a> Stat<'a> {
    /// Reads the stat that `bytes` begin with, and gives what follows it: what is read from a
    /// directory is stats one after another. The stat's own size field is to be its fields'
    /// length exactly.
    pub fn first(bytes: &'a [u8]) -> Result<(Self, &'a [u8]), Refused> {
        let mut all = Reader(bytes);
        let mut r = Reader(all.string()?);
        let stat = Self {
            kind: r.u16()?,
            dev: r.u32()?,
            qid: r.qid()?,
            mode: r.u32()?,
            atime: r.u32()?,
            mtime: r.u32()?,
            length: r.u64()?,
            name: r.string()?,
            uid: r.string()?,
            gid: r.string()?,
            muid: r.string()?,
        };
        r.end()?;
        Ok((stat, all.0))
    }

    /// Reads the stat that `bytes` are: the stat of a stat's reply, or of a wstat.
    pub fn read(bytes: &'a [u8]) -> Result<Self, Refused> {
        let (stat, rest) = Self::first(bytes)?;
        Reader(rest).end()?;
        Ok(stat)
    }

    /// Writes the stat at the start of `out`, and gives its length.
    pub fn write(&self, out: &mut [u8]) -> Result<usize, Refused> {
        let mut w = Writer { out, at: 0 };
        // The size, which is written when it is known.
        w.u16(0)?;
        w.u16(self.kind)?;
        w.u32(self.dev)?;
        w.qid(self.qid)?;
        w.u32(self.mode)?;
        w.u32(self.atime)?;
        w.u32(self.mtime)?;
        w.u64(self.length)?;
        w.string(self.name)?;
        w.string(self.uid)?;
        w.string(self.gid)?;
        w.string(self.muid)?;
        // The size doesn't count its own two bytes.
        let size =
            w.at.checked_sub(2)
                .and_then(|size| u16::try_from(size).ok());
        let at = w.at;
        w.at = 0;
        w.u16(size.ok_or(Refused::Big)?)?;
        Ok(at)
    }
}

/// The bytes not yet read.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug)]
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_bytes(old(self).0@, count as int) {
                Ok((bytes, rest)) => r is Ok && r->Ok_0@ == bytes && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    fn bytes(&mut self, count: usize) -> Result<&'a [u8], Refused> {
        if self.0.len() < count {
            return Err(Refused::Short);
        }
        let (bytes, rest) = self.0.split_at(count);
        self.0 = rest;
        Ok(bytes)
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_u8(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    fn u8(&mut self) -> Result<u8, Refused> {
        let b = self.bytes(1)?;
        Ok(b[0])
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_u16(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    fn u16(&mut self) -> Result<u16, Refused> {
        let b = self.bytes(2)?;
        Ok((b[0] as u16) | ((b[1] as u16) << 8))
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_u32(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    fn u32(&mut self) -> Result<u32, Refused> {
        let b = self.bytes(4)?;
        Ok((b[0] as u32) | ((b[1] as u32) << 8) | ((b[2] as u32) << 16) | ((b[3] as u32) << 24))
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_u64(old(self).0@) {
                Ok((value, rest)) => r is Ok && r->Ok_0 == value && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    fn u64(&mut self) -> Result<u64, Refused> {
        let b = self.bytes(8)?;
        Ok((b[0] as u64)
            | ((b[1] as u64) << 8)
            | ((b[2] as u64) << 16)
            | ((b[3] as u64) << 24)
            | ((b[4] as u64) << 32)
            | ((b[5] as u64) << 40)
            | ((b[6] as u64) << 48)
            | ((b[7] as u64) << 56))
    }

    /// A two-byte count and that many bytes: a string, or a stat.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_string(old(self).0@) {
                Ok((bytes, rest)) => r is Ok && r->Ok_0@ == bytes && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    fn string(&mut self) -> Result<&'a [u8], Refused> {
        let count = self.u16()?;
        self.bytes(count as usize)
    }

    /// A four-byte count and that many bytes: what is read or written.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_data(old(self).0@) {
                Ok((bytes, rest)) => r is Ok && r->Ok_0@ == bytes && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    fn data(&mut self) -> Result<&'a [u8], Refused> {
        let count = self.u32()?;
        match usize::try_from(count) {
            Ok(count) => self.bytes(count),
            Err(_) => Err(Refused::Short),
        }
    }

    /// `count` strings, one after another: a walk's names.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_strings(count as nat, old(self).0@) {
                Ok(rest) => r is Ok && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
            r is Ok ==> final(self).0@.len() <= old(self).0@.len()
                && final(self).0@ =~= old(self).0@.subrange(
                    old(self).0@.len() - final(self).0@.len(),
                    old(self).0@.len() as int,
                ),
        decreases count
    ))]
    fn strings(&mut self, count: u16) -> Result<(), Refused> {
        if count == 0 {
            return Ok(());
        }
        self.string()?;
        self.strings(count - 1)
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_qid(old(self).0@) {
                Ok((qid, rest)) => r is Ok && r->Ok_0 == qid && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    fn qid(&mut self) -> Result<Qid, Refused> {
        Ok(Qid {
            kind: self.u8()?,
            version: self.u32()?,
            path: self.u64()?,
        })
    }

    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            self.0@.len() == 0 ==> r is Ok,
            self.0@.len() != 0 ==> r is Err && r->Err_0 == Refused::Long,
    ))]
    fn end(self) -> Result<(), Refused> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Refused::Long)
        }
    }
}

// What the reader is held to, for Verus alone: no other compiler sees this block.
#[cfg(verus_keep_ghost)]
verus! {

/// Two bytes as a number, the low byte first.
pub open spec fn le16(s: Seq<u8>) -> u16 {
    (s[0] as u16) | ((s[1] as u16) << 8)
}

/// Four bytes as a number, the low byte first.
pub open spec fn le32(s: Seq<u8>) -> u32 {
    (s[0] as u32) | ((s[1] as u32) << 8) | ((s[2] as u32) << 16) | ((s[3] as u32) << 24)
}

/// Eight bytes as a number, the low byte first.
pub open spec fn le64(s: Seq<u8>) -> u64 {
    (s[0] as u64) | ((s[1] as u64) << 8) | ((s[2] as u64) << 16) | ((s[3] as u64) << 24)
        | ((s[4] as u64) << 32) | ((s[5] as u64) << 40) | ((s[6] as u64) << 48)
        | ((s[7] as u64) << 56)
}

/// The first `n` bytes and what is left.
pub open spec fn s_bytes(s: Seq<u8>, n: int) -> Result<(Seq<u8>, Seq<u8>), Refused> {
    if s.len() < n {
        Err(Refused::Short)
    } else {
        Ok((s.subrange(0, n), s.subrange(n, s.len() as int)))
    }
}

pub open spec fn s_u8(s: Seq<u8>) -> Result<(u8, Seq<u8>), Refused> {
    if s.len() < 1 {
        Err(Refused::Short)
    } else {
        Ok((s[0], s.subrange(1, s.len() as int)))
    }
}

pub open spec fn s_u16(s: Seq<u8>) -> Result<(u16, Seq<u8>), Refused> {
    if s.len() < 2 {
        Err(Refused::Short)
    } else {
        Ok((le16(s), s.subrange(2, s.len() as int)))
    }
}

pub open spec fn s_u32(s: Seq<u8>) -> Result<(u32, Seq<u8>), Refused> {
    if s.len() < 4 {
        Err(Refused::Short)
    } else {
        Ok((le32(s), s.subrange(4, s.len() as int)))
    }
}

pub open spec fn s_u64(s: Seq<u8>) -> Result<(u64, Seq<u8>), Refused> {
    if s.len() < 8 {
        Err(Refused::Short)
    } else {
        Ok((le64(s), s.subrange(8, s.len() as int)))
    }
}

/// One field and then the rest: what `?` is in the reader.
pub open spec fn then<A, B>(
    r: Result<(A, Seq<u8>), Refused>,
    f: spec_fn(A, Seq<u8>) -> Result<(B, Seq<u8>), Refused>,
) -> Result<(B, Seq<u8>), Refused> {
    match r {
        Ok((a, rest)) => f(a, rest),
        Err(e) => Err(e),
    }
}

/// A two-byte count and that many bytes.
pub open spec fn s_string(s: Seq<u8>) -> Result<(Seq<u8>, Seq<u8>), Refused> {
    then(s_u16(s), |count: u16, s: Seq<u8>| s_bytes(s, count as int))
}

/// A four-byte count and that many bytes.
pub open spec fn s_data(s: Seq<u8>) -> Result<(Seq<u8>, Seq<u8>), Refused> {
    then(s_u32(s), |count: u32, s: Seq<u8>| s_bytes(s, count as int))
}

pub open spec fn s_qid(s: Seq<u8>) -> Result<(Qid, Seq<u8>), Refused> {
    then(s_u8(s), |kind: u8, s: Seq<u8>|
        then(s_u32(s), |version: u32, s: Seq<u8>|
            then(s_u64(s), |path: u64, s: Seq<u8>| Ok((Qid { kind, version, path }, s)))))
}

/// What is left after `n` strings.
pub open spec fn s_strings(n: nat, s: Seq<u8>) -> Result<Seq<u8>, Refused>
    decreases n,
{
    if n == 0 {
        Ok(s)
    } else {
        match s_string(s) {
            Ok((_, rest)) => s_strings((n - 1) as nat, rest),
            Err(e) => Err(e),
        }
    }
}

/// A walk's names as they are in its message.
pub struct NamesV {
    pub count: u16,
    pub bytes: Seq<u8>,
}

/// A walk's reply's qids as they are in its message.
pub struct QidsV {
    pub count: u16,
    pub bytes: Seq<u8>,
}

pub closed spec fn names_view(names: Names) -> NamesV {
    NamesV { count: names.count, bytes: names.bytes@ }
}

pub closed spec fn qids_view(qids: Qids) -> QidsV {
    QidsV { count: qids.count, bytes: qids.bytes@ }
}

/// A count of sixteen at the most, and that many strings.
pub open spec fn s_names(s: Seq<u8>) -> Result<(NamesV, Seq<u8>), Refused> {
    then(s_u16(s), |count: u16, s: Seq<u8>|
        if count > 16 {
            Err(Refused::Many)
        } else {
            match s_strings(count as nat, s) {
                Ok(rest) => Ok((NamesV { count, bytes: s.subrange(0, s.len() - rest.len()) }, rest)),
                Err(e) => Err(e),
            }
        })
}

/// A count of sixteen at the most, and that many qids, of thirteen bytes each.
pub open spec fn s_qids(s: Seq<u8>) -> Result<(QidsV, Seq<u8>), Refused> {
    then(s_u16(s), |count: u16, s: Seq<u8>|
        if count > 16 {
            Err(Refused::Many)
        } else {
            then(s_bytes(s, count * 13), |bytes: Seq<u8>, s: Seq<u8>| Ok((QidsV { count, bytes }, s)))
        })
}

/// A message, with its strings and data as the bytes they are.
pub enum MessageV {
    Tversion { msize: u32, version: Seq<u8> },
    Rversion { msize: u32, version: Seq<u8> },
    Tauth { afid: u32, uname: Seq<u8>, aname: Seq<u8> },
    Rauth { aqid: Qid },
    Rerror { ename: Seq<u8> },
    Tflush { oldtag: u16 },
    Rflush,
    Tattach { fid: u32, afid: u32, uname: Seq<u8>, aname: Seq<u8> },
    Rattach { qid: Qid },
    Twalk { fid: u32, newfid: u32, names: NamesV },
    Rwalk { qids: QidsV },
    Topen { fid: u32, mode: u8 },
    Ropen { qid: Qid, iounit: u32 },
    Tcreate { fid: u32, name: Seq<u8>, perm: u32, mode: u8 },
    Rcreate { qid: Qid, iounit: u32 },
    Tread { fid: u32, offset: u64, count: u32 },
    Rread { data: Seq<u8> },
    Twrite { fid: u32, offset: u64, data: Seq<u8> },
    Rwrite { count: u32 },
    Tclunk { fid: u32 },
    Rclunk,
    Tremove { fid: u32 },
    Rremove,
    Tstat { fid: u32 },
    Rstat { stat: Seq<u8> },
    Twstat { fid: u32, stat: Seq<u8> },
    Rwstat,
}

pub open spec fn message_view(m: Message) -> MessageV {
    match m {
        Message::Tversion { msize, version } => MessageV::Tversion { msize, version: version@ },
        Message::Rversion { msize, version } => MessageV::Rversion { msize, version: version@ },
        Message::Tauth { afid, uname, aname } => MessageV::Tauth { afid, uname: uname@, aname: aname@ },
        Message::Rauth { aqid } => MessageV::Rauth { aqid },
        Message::Rerror { ename } => MessageV::Rerror { ename: ename@ },
        Message::Tflush { oldtag } => MessageV::Tflush { oldtag },
        Message::Rflush => MessageV::Rflush,
        Message::Tattach { fid, afid, uname, aname } => MessageV::Tattach { fid, afid, uname: uname@, aname: aname@ },
        Message::Rattach { qid } => MessageV::Rattach { qid },
        Message::Twalk { fid, newfid, names } => MessageV::Twalk { fid, newfid, names: names_view(names) },
        Message::Rwalk { qids } => MessageV::Rwalk { qids: qids_view(qids) },
        Message::Topen { fid, mode } => MessageV::Topen { fid, mode },
        Message::Ropen { qid, iounit } => MessageV::Ropen { qid, iounit },
        Message::Tcreate { fid, name, perm, mode } => MessageV::Tcreate { fid, name: name@, perm, mode },
        Message::Rcreate { qid, iounit } => MessageV::Rcreate { qid, iounit },
        Message::Tread { fid, offset, count } => MessageV::Tread { fid, offset, count },
        Message::Rread { data } => MessageV::Rread { data: data@ },
        Message::Twrite { fid, offset, data } => MessageV::Twrite { fid, offset, data: data@ },
        Message::Rwrite { count } => MessageV::Rwrite { count },
        Message::Tclunk { fid } => MessageV::Tclunk { fid },
        Message::Rclunk => MessageV::Rclunk,
        Message::Tremove { fid } => MessageV::Tremove { fid },
        Message::Rremove => MessageV::Rremove,
        Message::Tstat { fid } => MessageV::Tstat { fid },
        Message::Rstat { stat } => MessageV::Rstat { stat: stat@ },
        Message::Twstat { fid, stat } => MessageV::Twstat { fid, stat: stat@ },
        Message::Rwstat => MessageV::Rwstat,
    }
}


/// `Tversion`'s fields.
pub open spec fn s_tversion(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |msize: u32, s: Seq<u8>|
        then(s_string(s), |version: Seq<u8>, s: Seq<u8>| Ok((MessageV::Tversion { msize, version }, s))))
}

/// `Rversion`'s fields.
pub open spec fn s_rversion(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |msize: u32, s: Seq<u8>|
        then(s_string(s), |version: Seq<u8>, s: Seq<u8>| Ok((MessageV::Rversion { msize, version }, s))))
}

/// `Tauth`'s fields.
pub open spec fn s_tauth(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |afid: u32, s: Seq<u8>|
        then(s_string(s), |uname: Seq<u8>, s: Seq<u8>|
            then(s_string(s), |aname: Seq<u8>, s: Seq<u8>| Ok((MessageV::Tauth { afid, uname, aname }, s)))))
}

/// `Rauth`'s fields.
pub open spec fn s_rauth(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_qid(s), |aqid: Qid, s: Seq<u8>| Ok((MessageV::Rauth { aqid }, s)))
}

/// `Tattach`'s fields.
pub open spec fn s_tattach(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |fid: u32, s: Seq<u8>|
        then(s_u32(s), |afid: u32, s: Seq<u8>|
            then(s_string(s), |uname: Seq<u8>, s: Seq<u8>|
                then(s_string(s), |aname: Seq<u8>, s: Seq<u8>| Ok((MessageV::Tattach { fid, afid, uname, aname }, s))))))
}

/// `Rattach`'s fields.
pub open spec fn s_rattach(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_qid(s), |qid: Qid, s: Seq<u8>| Ok((MessageV::Rattach { qid }, s)))
}

/// `Rerror`'s fields.
pub open spec fn s_rerror(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_string(s), |ename: Seq<u8>, s: Seq<u8>| Ok((MessageV::Rerror { ename }, s)))
}

/// `Tflush`'s fields.
pub open spec fn s_tflush(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u16(s), |oldtag: u16, s: Seq<u8>| Ok((MessageV::Tflush { oldtag }, s)))
}

/// `Twalk`'s fields.
pub open spec fn s_twalk(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |fid: u32, s: Seq<u8>|
        then(s_u32(s), |newfid: u32, s: Seq<u8>|
            then(s_names(s), |names: NamesV, s: Seq<u8>| Ok((MessageV::Twalk { fid, newfid, names }, s)))))
}

/// `Rwalk`'s fields.
pub open spec fn s_rwalk(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_qids(s), |qids: QidsV, s: Seq<u8>| Ok((MessageV::Rwalk { qids }, s)))
}

/// `Topen`'s fields.
pub open spec fn s_topen(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |fid: u32, s: Seq<u8>|
        then(s_u8(s), |mode: u8, s: Seq<u8>| Ok((MessageV::Topen { fid, mode }, s))))
}

/// `Ropen`'s fields.
pub open spec fn s_ropen(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_qid(s), |qid: Qid, s: Seq<u8>|
        then(s_u32(s), |iounit: u32, s: Seq<u8>| Ok((MessageV::Ropen { qid, iounit }, s))))
}

/// `Tcreate`'s fields.
pub open spec fn s_tcreate(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |fid: u32, s: Seq<u8>|
        then(s_string(s), |name: Seq<u8>, s: Seq<u8>|
            then(s_u32(s), |perm: u32, s: Seq<u8>|
                then(s_u8(s), |mode: u8, s: Seq<u8>| Ok((MessageV::Tcreate { fid, name, perm, mode }, s))))))
}

/// `Rcreate`'s fields.
pub open spec fn s_rcreate(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_qid(s), |qid: Qid, s: Seq<u8>|
        then(s_u32(s), |iounit: u32, s: Seq<u8>| Ok((MessageV::Rcreate { qid, iounit }, s))))
}

/// `Tread`'s fields.
pub open spec fn s_tread(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |fid: u32, s: Seq<u8>|
        then(s_u64(s), |offset: u64, s: Seq<u8>|
            then(s_u32(s), |count: u32, s: Seq<u8>| Ok((MessageV::Tread { fid, offset, count }, s)))))
}

/// `Rread`'s fields.
pub open spec fn s_rread(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_data(s), |data: Seq<u8>, s: Seq<u8>| Ok((MessageV::Rread { data }, s)))
}

/// `Twrite`'s fields.
pub open spec fn s_twrite(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |fid: u32, s: Seq<u8>|
        then(s_u64(s), |offset: u64, s: Seq<u8>|
            then(s_data(s), |data: Seq<u8>, s: Seq<u8>| Ok((MessageV::Twrite { fid, offset, data }, s)))))
}

/// `Rwrite`'s fields.
pub open spec fn s_rwrite(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |count: u32, s: Seq<u8>| Ok((MessageV::Rwrite { count }, s)))
}

/// `Tclunk`'s fields.
pub open spec fn s_tclunk(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |fid: u32, s: Seq<u8>| Ok((MessageV::Tclunk { fid }, s)))
}

/// `Tremove`'s fields.
pub open spec fn s_tremove(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |fid: u32, s: Seq<u8>| Ok((MessageV::Tremove { fid }, s)))
}

/// `Tstat`'s fields.
pub open spec fn s_tstat(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |fid: u32, s: Seq<u8>| Ok((MessageV::Tstat { fid }, s)))
}

/// `Rstat`'s fields.
pub open spec fn s_rstat(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_string(s), |stat: Seq<u8>, s: Seq<u8>| Ok((MessageV::Rstat { stat }, s)))
}

/// `Twstat`'s fields.
pub open spec fn s_twstat(s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    then(s_u32(s), |fid: u32, s: Seq<u8>|
        then(s_string(s), |stat: Seq<u8>, s: Seq<u8>| Ok((MessageV::Twstat { fid, stat }, s))))
}

/// A message's fields, by its type's number (`fcall.h`).
pub open spec fn s_fields(kind: u8, s: Seq<u8>) -> Result<(MessageV, Seq<u8>), Refused> {
    if kind == 100 {
        s_tversion(s)
    } else if kind == 101 {
        s_rversion(s)
    } else if kind == 102 {
        s_tauth(s)
    } else if kind == 103 {
        s_rauth(s)
    } else if kind == 104 {
        s_tattach(s)
    } else if kind == 105 {
        s_rattach(s)
    } else if kind == 107 {
        s_rerror(s)
    } else if kind == 108 {
        s_tflush(s)
    } else if kind == 109 {
        Ok((MessageV::Rflush, s))
    } else if kind == 110 {
        s_twalk(s)
    } else if kind == 111 {
        s_rwalk(s)
    } else if kind == 112 {
        s_topen(s)
    } else if kind == 113 {
        s_ropen(s)
    } else if kind == 114 {
        s_tcreate(s)
    } else if kind == 115 {
        s_rcreate(s)
    } else if kind == 116 {
        s_tread(s)
    } else if kind == 117 {
        s_rread(s)
    } else if kind == 118 {
        s_twrite(s)
    } else if kind == 119 {
        s_rwrite(s)
    } else if kind == 120 {
        s_tclunk(s)
    } else if kind == 121 {
        Ok((MessageV::Rclunk, s))
    } else if kind == 122 {
        s_tremove(s)
    } else if kind == 123 {
        Ok((MessageV::Rremove, s))
    } else if kind == 124 {
        s_tstat(s)
    } else if kind == 125 {
        s_rstat(s)
    } else if kind == 126 {
        s_twstat(s)
    } else if kind == 127 {
        Ok((MessageV::Rwstat, s))
    } else {
        Err(Refused::Kind)
    }
}

/// A frame's header: its size, which is to be the frame's length, its type and its tag.
pub open spec fn s_header(f: Seq<u8>) -> Result<(u8, u16, Seq<u8>), Refused> {
    match s_u32(f) {
        Err(e) => Err(e),
        Ok((size, s)) => match s_u8(s) {
            Err(e) => Err(e),
            Ok((kind, s)) => match s_u16(s) {
                Err(e) => Err(e),
                Ok((tag, s)) => if size as int == f.len() {
                    Ok((kind, tag, s))
                } else {
                    Err(Refused::Size)
                },
            },
        },
    }
}

/// The message a frame is, and its tag: a header, the fields of its type, and nothing more.
pub open spec fn s_read(f: Seq<u8>) -> Result<(u16, MessageV), Refused> {
    match s_header(f) {
        Err(e) => Err(e),
        Ok((kind, tag, s)) => match s_fields(kind, s) {
            Err(e) => Err(e),
            Ok((message, rest)) => if rest.len() == 0 {
                Ok((tag, message))
            } else {
                Err(Refused::Long)
            },
        },
    }
}

} // verus!

/// A buffer, and how much of it is written.
struct Writer<'a> {
    out: &'a mut [u8],
    at: usize,
}

impl Writer<'_> {
    fn put(&mut self, bytes: &[u8]) -> Result<(), Refused> {
        let end = self.at.checked_add(bytes.len()).ok_or(Refused::Room)?;
        self.out
            .get_mut(self.at..end)
            .ok_or(Refused::Room)?
            .copy_from_slice(bytes);
        self.at = end;
        Ok(())
    }

    fn u8(&mut self, value: u8) -> Result<(), Refused> {
        self.put(&value.to_le_bytes())
    }

    fn u16(&mut self, value: u16) -> Result<(), Refused> {
        self.put(&value.to_le_bytes())
    }

    fn u32(&mut self, value: u32) -> Result<(), Refused> {
        self.put(&value.to_le_bytes())
    }

    fn u64(&mut self, value: u64) -> Result<(), Refused> {
        self.put(&value.to_le_bytes())
    }

    fn string(&mut self, string: &[u8]) -> Result<(), Refused> {
        self.u16(u16::try_from(string.len()).map_err(|_| Refused::Big)?)?;
        self.put(string)
    }

    fn data(&mut self, data: &[u8]) -> Result<(), Refused> {
        self.u32(u32::try_from(data.len()).map_err(|_| Refused::Big)?)?;
        self.put(data)
    }

    fn qid(&mut self, qid: Qid) -> Result<(), Refused> {
        self.u8(qid.kind)?;
        self.u32(qid.version)?;
        self.u64(qid.path)
    }
}

/// Kani's harnesses. Each says its bound: the frames, strings and counts it tries are no longer
/// than that, and it shows nothing of longer ones.
#[cfg(kani)]
mod checks {
    use super::*;

    /// Any bytes, and any length of them up to all.
    fn any_bytes<const N: usize>() -> ([u8; N], usize) {
        let len: usize = kani::any();
        kani::assume(len <= N);
        (kani::any(), len)
    }

    /// The first bytes of `bytes`, any number of them: a string, or data.
    pub(crate) fn any_start<const N: usize>(bytes: &[u8; N]) -> &[u8] {
        let len: usize = kani::any();
        kani::assume(len <= N);
        &bytes[..len]
    }

    /// Writes `message` into any room in `out`. It is to be written when the room is `len` or
    /// more, as `len` bytes, and refused for the room when it is less. Gives whether it was
    /// written.
    fn into_any_room<const N: usize>(message: Message, len: usize, out: &mut [u8; N]) -> bool {
        let room: usize = kani::any();
        kani::assume(room <= N);
        let written = message.write(kani::any(), &mut out[..room]);
        if room < len {
            assert!(written == Err(Refused::Room));
        } else {
            assert!(written == Ok(len));
        }
        written.is_ok()
    }

    /// Writes `message` into `out`, which is to be room for it, and gives its length. The
    /// frame's type is to be the message's.
    fn written<const N: usize>(message: Message, tag: u16, out: &mut [u8; N]) -> usize {
        let Ok(len) = message.write(tag, out) else {
            panic!("no room in the harness's buffer");
        };
        assert!(out[4] == message.kind());
        len
    }

    /// Reads `frame` as [`Message::read`] does, by the same three steps, for a harness that
    /// knows the frame's type: `kind` is to be that type, and is what the fields are read by.
    /// It is here for what Kani takes. A frame of 40 bytes with its type byte set to a clunk's
    /// reply took Kani 21 s and 2.5 GB down [`Message::read`], and 1 s and 0.3 GB this way:
    /// each measured once, on an arm64 Mac, 2026-12-27, by two harnesses that are not kept.
    fn read_as(kind: u8, frame: &[u8]) -> Result<(u16, Message<'_>), Refused> {
        let (said, tag, mut r) = header(frame)?;
        assert!(said == kind);
        let message = fields(kind, &mut r)?;
        r.end()?;
        Ok((tag, message))
    }

    /// Gives `each` any message but a walk and its reply, with strings that are `s` and `t`,
    /// and the bytes of its fields after the header, by the manual's layout. `each` is called
    /// where the message's type is known, one call for each type, so that Kani writes and
    /// reads one message's fields in each.
    pub(crate) fn any_message(s: &[u8], t: &[u8], each: impl Fn(Message, usize)) {
        any_message_of(kani::any(), kani::any(), s, t, each)
    }

    /// As [`any_message`], of the one type that `which` is the place of in its list, with
    /// `fid` for its fid: a harness that gives both as numbers has Kani follow one type's
    /// fields, about one fid.
    pub(crate) fn any_message_of(
        which: u8,
        fid: u32,
        s: &[u8],
        t: &[u8],
        each: impl Fn(Message, usize),
    ) {
        let (other, offset, qid): (u32, u64, Qid) = (kani::any(), kani::any(), kani::any());
        let (mode, oldtag): (u8, u16) = (kani::any(), kani::any());
        match which {
            0 => each(
                Message::Tversion {
                    msize: fid,
                    version: s,
                },
                4 + 2 + s.len(),
            ),
            1 => each(
                Message::Rversion {
                    msize: fid,
                    version: s,
                },
                4 + 2 + s.len(),
            ),
            2 => each(
                Message::Tauth {
                    afid: fid,
                    uname: s,
                    aname: t,
                },
                4 + 2 + s.len() + 2 + t.len(),
            ),
            3 => each(Message::Rauth { aqid: qid }, QID),
            4 => each(Message::Rerror { ename: s }, 2 + s.len()),
            5 => each(Message::Tflush { oldtag }, 2),
            6 => each(Message::Rflush, 0),
            7 => each(
                Message::Tattach {
                    fid,
                    afid: other,
                    uname: s,
                    aname: t,
                },
                4 + 4 + 2 + s.len() + 2 + t.len(),
            ),
            8 => each(Message::Rattach { qid }, QID),
            9 => each(Message::Topen { fid, mode }, 4 + 1),
            10 => each(Message::Ropen { qid, iounit: other }, QID + 4),
            11 => each(
                Message::Tcreate {
                    fid,
                    name: s,
                    perm: other,
                    mode,
                },
                4 + 2 + s.len() + 4 + 1,
            ),
            12 => each(Message::Rcreate { qid, iounit: other }, QID + 4),
            13 => each(
                Message::Tread {
                    fid,
                    offset,
                    count: other,
                },
                4 + 8 + 4,
            ),
            14 => each(Message::Rread { data: s }, 4 + s.len()),
            15 => each(
                Message::Twrite {
                    fid,
                    offset,
                    data: s,
                },
                4 + 8 + 4 + s.len(),
            ),
            16 => each(Message::Rwrite { count: other }, 4),
            17 => each(Message::Tclunk { fid }, 4),
            18 => each(Message::Rclunk, 0),
            19 => each(Message::Tremove { fid }, 4),
            20 => each(Message::Rremove, 0),
            21 => each(Message::Tstat { fid }, 4),
            22 => each(Message::Rstat { stat: s }, 2 + s.len()),
            23 => each(Message::Twstat { fid, stat: s }, 4 + 2 + s.len()),
            _ => each(Message::Rwstat, 0),
        }
    }

    /// Any frame of 40 bytes or fewer, whatever is in it, is read or refused without a panic.
    /// One that is read has the type its fifth byte says and the length its size field says,
    /// and is written back at that length; whether as the same bytes is not checked here. The
    /// longest loop is a walk's, over sixteen names.
    #[kani::proof]
    #[kani::unwind(18)]
    fn a_frame_is_read_or_refused() {
        let (bytes, len) = any_bytes::<40>();
        let read = Message::read(&bytes[..len]);
        kani::cover!(
            matches!(read, Ok((_, Message::Tattach { uname, aname, .. })) if uname.len() == 6 && aname.len() == 1)
        );
        kani::cover!(matches!(read, Ok((_, Message::Twrite { data, .. })) if data.len() == 4));
        kani::cover!(matches!(read, Ok((_, Message::Rstat { stat })) if stat.len() == 31));
        kani::cover!(matches!(read, Ok((_, Message::Twalk { names, .. })) if names.len() == 2));
        kani::cover!(matches!(read, Ok((_, Message::Rwalk { qids })) if qids.len() == 2));
        kani::cover!(matches!(read, Ok((_, Message::Rclunk))));
        kani::cover!(matches!(read, Err(Refused::Short)));
        kani::cover!(matches!(read, Err(Refused::Size)));
        kani::cover!(matches!(read, Err(Refused::Long)));
        kani::cover!(matches!(read, Err(Refused::Kind)));
        kani::cover!(matches!(read, Err(Refused::Many)));
        match read {
            Ok((tag, message)) => {
                assert!(len >= HEADER && size(&bytes[..len]) == Ok(len));
                assert!(message.kind() == bytes[4]);
                let mut out = [0; 40];
                assert!(message.write(tag, &mut out) == Ok(len));
            }
            Err(refused) => assert!(!matches!(refused, Refused::Big | Refused::Room)),
        }
    }

    /// Any walk of 36 bytes or fewer, in which nine names can be, is read or refused without a
    /// panic ([`read_as`]). One that is read gives its names one by one, as many as it says,
    /// and they and their counts are all that follows the walk's fixed fields. A walk of
    /// sixteen names, and of seventeen, is longer than this tries: the tests hold those.
    #[kani::proof]
    #[kani::unwind(19)]
    fn a_walk_is_read_or_refused_and_gives_its_names() {
        let (mut bytes, len) = any_bytes::<36>();
        bytes[4] = kind::TWALK;
        let read = read_as(kind::TWALK, &bytes[..len]);
        kani::cover!(matches!(read, Ok((_, Message::Twalk { names, .. })) if names.len() == 9));
        kani::cover!(matches!(read, Ok((_, Message::Twalk { names, .. })) if names.is_empty()));
        kani::cover!(matches!(read, Err(Refused::Many)) && bytes[15] == 17);
        kani::cover!(matches!(read, Err(Refused::Short)) && len > HEADER);
        kani::cover!(matches!(read, Err(Refused::Long)));
        match read {
            Ok((_, Message::Twalk { names, .. })) => {
                let (mut count, mut held) = (0, 0);
                for name in names.iter() {
                    count += 1;
                    held += 2 + name.len();
                }
                assert!(count == names.len() && count <= WALK);
                assert!(held == len - (HEADER + 4 + 4 + 2));
            }
            Ok(_) => panic!("a walk was read as another message"),
            Err(refused) => assert!(!matches!(
                refused,
                Refused::Kind | Refused::Big | Refused::Room
            )),
        }
    }

    /// Any reply to a walk of 232 bytes or fewer, in which sixteen qids can be, and seventeen,
    /// is read or refused without a panic ([`read_as`]). One that is read gives as many qids
    /// as it says, which are all that follows their count.
    #[kani::proof]
    #[kani::unwind(19)]
    fn a_walk_s_reply_is_read_or_refused_and_gives_its_qids() {
        let (mut bytes, len) = any_bytes::<232>();
        bytes[4] = kind::RWALK;
        let read = read_as(kind::RWALK, &bytes[..len]);
        kani::cover!(matches!(read, Ok((_, Message::Rwalk { qids })) if qids.len() == 16));
        kani::cover!(matches!(read, Ok((_, Message::Rwalk { qids })) if qids.is_empty()));
        kani::cover!(matches!(read, Err(Refused::Many)) && len == 230 && bytes[7] == 17);
        kani::cover!(matches!(read, Err(Refused::Short)) && len > HEADER);
        kani::cover!(matches!(read, Err(Refused::Long)));
        match read {
            Ok((_, Message::Rwalk { qids })) => {
                let mut count = 0;
                for _ in qids.iter() {
                    count += 1;
                }
                assert!(count == qids.len() && count <= WALK);
                assert!(count * QID == len - (HEADER + 2));
            }
            Ok(_) => panic!("a walk's reply was read as another message"),
            Err(refused) => assert!(!matches!(
                refused,
                Refused::Kind | Refused::Big | Refused::Room
            )),
        }
    }

    /// Any message but a walk and its reply, with any fields and strings of four bytes or
    /// fewer, is as long as the manual's layout of it: it is written into any room that long,
    /// and refused less ([`into_any_room`]).
    #[kani::proof]
    fn a_message_is_written_into_room_for_it_or_refused() {
        let (first, second): ([u8; 4], [u8; 4]) = (kani::any(), kani::any());
        any_message(any_start(&first), any_start(&second), |message, fields| {
            // The longest are a write of four bytes and an attach with two strings of four: 27.
            let mut out = [0; 27];
            let written = into_any_room(message, HEADER + fields, &mut out);
            kani::cover!(written && matches!(message, Message::Tattach { .. }) && fields == 20);
            kani::cover!(written && matches!(message, Message::Twrite { .. }) && fields == 20);
            kani::cover!(written && fields == 0);
            kani::cover!(!written && fields == 0);
        });
    }

    /// Any message but a walk and its reply, with any fields and strings of four bytes or
    /// fewer, is read back from what is written as the message, with its tag ([`written`],
    /// [`read_as`]). The longest loop is the comparing of a string, of four bytes.
    #[kani::proof]
    #[kani::unwind(6)]
    fn a_message_that_is_written_is_read_back_the_same() {
        let (first, second): ([u8; 4], [u8; 4]) = (kani::any(), kani::any());
        any_message(any_start(&first), any_start(&second), |message, fields| {
            let (tag, mut out): (u16, _) = (kani::any(), [0; 27]);
            let len = written(message, tag, &mut out);
            kani::cover!(
                matches!(message, Message::Tattach { uname, aname, .. } if uname.len() == 4 && aname.len() == 4)
            );
            kani::cover!(matches!(message, Message::Twrite { data, .. } if data.len() == 4));
            kani::cover!(matches!(message, Message::Rwstat));
            assert!(len == HEADER + fields);
            assert!(read_as(message.kind(), &out[..len]) == Ok((tag, message)));
        });
    }

    /// Three names or fewer, each of two bytes or fewer, are packed into any room for them and
    /// refused less, and a walk of them is written into any room for it and refused less.
    #[kani::proof]
    #[kani::unwind(5)]
    fn a_walk_s_names_are_packed_and_written_into_room_for_them_or_refused() {
        let (a, b, c): ([u8; 2], [u8; 2], [u8; 2]) = (kani::any(), kani::any(), kani::any());
        let all = [any_start(&a), any_start(&b), any_start(&c)];
        let count: usize = kani::any();
        kani::assume(count <= 3);
        let given = &all[..count];
        let mut take = 0;
        for name in given {
            take += 2 + name.len();
        }
        let mut scratch = [0; 12];
        let room: usize = kani::any();
        kani::assume(room <= 12);
        let packed = Names::pack(given, &mut scratch[..room]);
        kani::cover!(count == 3 && take == 12 && packed.is_ok());
        kani::cover!(count == 0 && packed.is_ok());
        kani::cover!(packed.is_err());
        let Ok(names) = packed else {
            assert!(packed == Err(Refused::Room) && room < take);
            return;
        };
        assert!(room >= take && names.len() == count);
        let walk = Message::Twalk {
            fid: kani::any(),
            newfid: kani::any(),
            names,
        };
        let mut out = [0; 29];
        let written = into_any_room(walk, HEADER + 4 + 4 + 2 + take, &mut out);
        kani::cover!(written && count == 3);
        kani::cover!(!written);
    }

    /// A walk of three names or fewer, each of two bytes or fewer, is read back from what is
    /// written as a walk of those names, one by one as they went in ([`written`], [`read_as`]).
    #[kani::proof]
    #[kani::unwind(5)]
    fn a_walk_that_is_written_is_read_back_with_its_names() {
        let (a, b, c): ([u8; 2], [u8; 2], [u8; 2]) = (kani::any(), kani::any(), kani::any());
        let all = [any_start(&a), any_start(&b), any_start(&c)];
        let count: usize = kani::any();
        kani::assume(count <= 3);
        let given = &all[..count];
        let mut scratch = [0; 12];
        let Ok(names) = Names::pack(given, &mut scratch) else {
            panic!("no room in the harness's buffer");
        };
        let (fid, newfid, tag): (u32, u32, u16) = (kani::any(), kani::any(), kani::any());
        let mut out = [0; 29];
        let len = written(Message::Twalk { fid, newfid, names }, tag, &mut out);
        let Ok((
            back,
            Message::Twalk {
                fid: f,
                newfid: n,
                names,
            },
        )) = read_as(kind::TWALK, &out[..len])
        else {
            panic!("the walk was not read back as a walk");
        };
        kani::cover!(count == 3 && len == 29);
        kani::cover!(count == 0);
        assert!(back == tag && f == fid && n == newfid && names.len() == count);
        let mut at = 0;
        for name in names.iter() {
            assert!(name == given[at]);
            at += 1;
        }
        assert!(at == count);
    }

    /// Three qids or fewer are packed into any room for them and refused less, and a walk's
    /// reply of them is written into any room for it and refused less.
    #[kani::proof]
    #[kani::unwind(5)]
    fn a_walk_s_qids_are_packed_and_written_into_room_for_them_or_refused() {
        let all: [Qid; 3] = kani::any();
        let count: usize = kani::any();
        kani::assume(count <= 3);
        let given = &all[..count];
        let mut scratch = [0; 3 * QID];
        let room: usize = kani::any();
        kani::assume(room <= 3 * QID);
        let packed = Qids::pack(given, &mut scratch[..room]);
        kani::cover!(count == 3 && packed.is_ok());
        kani::cover!(count == 0 && packed.is_ok());
        kani::cover!(packed.is_err());
        let Ok(qids) = packed else {
            assert!(packed == Err(Refused::Room) && room < count * QID);
            return;
        };
        assert!(room >= count * QID && qids.len() == count);
        let mut out = [0; 48];
        let written = into_any_room(Message::Rwalk { qids }, HEADER + 2 + count * QID, &mut out);
        kani::cover!(written && count == 3);
        kani::cover!(!written);
    }

    /// A walk's reply of three qids or fewer is read back from what is written as a reply of
    /// those qids, one by one as they went in ([`written`], [`read_as`]).
    #[kani::proof]
    #[kani::unwind(5)]
    fn a_walk_s_reply_that_is_written_is_read_back_with_its_qids() {
        let all: [Qid; 3] = kani::any();
        let count: usize = kani::any();
        kani::assume(count <= 3);
        let given = &all[..count];
        let mut scratch = [0; 3 * QID];
        let Ok(qids) = Qids::pack(given, &mut scratch) else {
            panic!("no room in the harness's buffer");
        };
        let (tag, mut out): (u16, _) = (kani::any(), [0; 48]);
        let len = written(Message::Rwalk { qids }, tag, &mut out);
        let Ok((back, Message::Rwalk { qids })) = read_as(kind::RWALK, &out[..len]) else {
            panic!("the reply was not read back as a walk's reply");
        };
        kani::cover!(count == 3 && len == 48);
        kani::cover!(count == 0);
        assert!(back == tag && qids.len() == count);
        let mut at = 0;
        for qid in qids.iter() {
            assert!(qid == given[at]);
            at += 1;
        }
        assert!(at == count);
    }

    /// Any 64 bytes or fewer are read as a stat and what follows it, or refused, without a
    /// panic. A stat that is read is as long as its size field says and two more, and is
    /// written back at that length; and it is the whole of the bytes to [`Stat::read`] when
    /// nothing follows it, and only then. Whether it is written back as the same bytes is not
    /// checked here.
    #[kani::proof]
    fn a_stat_is_read_or_refused() {
        let (bytes, len) = any_bytes::<64>();
        let first = Stat::first(&bytes[..len]);
        let whole = Stat::read(&bytes[..len]);
        kani::cover!(
            matches!(first, Ok((stat, rest)) if stat.name.len() == 3 && stat.muid.len() == 6 && rest.len() == 2)
        );
        kani::cover!(matches!(first, Ok((_, rest)) if rest.is_empty()));
        kani::cover!(matches!(first, Err(Refused::Short)) && len >= STAT);
        kani::cover!(matches!(first, Err(Refused::Long)));
        match first {
            Ok((stat, rest)) => {
                let used = len - rest.len();
                assert!(used >= STAT);
                assert!(used == 2 + usize::from(u16::from_le_bytes([bytes[0], bytes[1]])));
                let mut out = [0; 64];
                assert!(stat.write(&mut out) == Ok(used));
                match whole {
                    Ok(_) => assert!(rest.is_empty()),
                    Err(refused) => assert!(refused == Refused::Long && !rest.is_empty()),
                }
            }
            Err(refused) => {
                assert!(matches!(refused, Refused::Short | Refused::Long));
                assert!(matches!(whole, Err(other) if other == refused));
            }
        }
    }

    /// A stat with any fields and four strings, each the first bytes of two.
    fn any_stat(strings: &[[u8; 2]; 4]) -> Stat<'_> {
        Stat {
            kind: kani::any(),
            dev: kani::any(),
            qid: kani::any(),
            mode: kani::any(),
            atime: kani::any(),
            mtime: kani::any(),
            length: kani::any(),
            name: any_start(&strings[0]),
            uid: any_start(&strings[1]),
            gid: any_start(&strings[2]),
            muid: any_start(&strings[3]),
        }
    }

    /// A stat with any fields and four strings of two bytes or fewer is 49 bytes and its
    /// strings: it is written into any room that long, and refused less. The longest loop is
    /// Kani's own, making four strings.
    #[kani::proof]
    #[kani::unwind(5)]
    fn a_stat_is_written_into_room_for_it_or_refused() {
        let strings = kani::any();
        let stat = any_stat(&strings);
        let len = STAT + stat.name.len() + stat.uid.len() + stat.gid.len() + stat.muid.len();
        let mut out = [0; STAT + 8];
        let room: usize = kani::any();
        kani::assume(room <= STAT + 8);
        let written = stat.write(&mut out[..room]);
        kani::cover!(len == STAT + 8 && written.is_ok());
        kani::cover!(len == STAT && written.is_ok());
        kani::cover!(written.is_err());
        if room < len {
            assert!(written == Err(Refused::Room));
        } else {
            assert!(written == Ok(len));
        }
    }

    /// A stat with any fields and four strings of two bytes or fewer is read back from what is
    /// written as the stat.
    #[kani::proof]
    #[kani::unwind(5)]
    fn a_stat_that_is_written_is_read_back_the_same() {
        let strings = kani::any();
        let stat = any_stat(&strings);
        let mut out = [0; STAT + 8];
        let Ok(len) = stat.write(&mut out) else {
            panic!("no room in the harness's buffer");
        };
        kani::cover!(len == STAT + 8);
        kani::cover!(len == STAT);
        assert!(Stat::read(&out[..len]) == Ok(stat));
    }

    /// The size field says a frame's length once its four bytes are there, whatever follows
    /// them, and is refused when it says less than a header.
    #[kani::proof]
    fn the_size_field_is_a_frame_s_length_or_refused() {
        let (bytes, len) = any_bytes::<9>();
        let said = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let size = size(&bytes[..len]);
        kani::cover!(size == Ok(HEADER));
        kani::cover!(size == Ok(0xffff_ffff));
        if len < 4 {
            assert!(size == Err(Refused::Short));
        } else if said < 7 {
            assert!(size == Err(Refused::Size));
        } else {
            assert!(size == Ok(said as usize));
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use std::vec::Vec;

    fn hex(text: &str) -> Vec<u8> {
        let digits: Vec<u8> = text
            .bytes()
            .map(|b| (b as char).to_digit(16).unwrap() as u8)
            .collect();
        digits
            .chunks(2)
            .map(|pair| pair[0] << 4 | pair[1])
            .collect()
    }

    /// The stat Plan 9's `convD2M` wrote for the fields of [`lib`]: 67 bytes.
    const STAT_LIB: &str = "41004d0003000000800500000011100f0e0d0c0b0aed01008001ca9a3b02ca9a3b00000000000000\
                            0003006c69620600676c656e646103007379730600626f6f746573";
    /// The one it wrote for the fields of [`plain`], whose four strings are empty: 49 bytes.
    const STAT_PLAIN: &str = "2f0000000000000000090000002100000000000000a4010000070000000800000002000000010000\
                              000000000000000000";

    fn lib() -> Stat<'static> {
        Stat {
            kind: 0x4d,
            dev: 3,
            qid: Qid {
                kind: 0x80,
                version: 5,
                path: 0x0a0b_0c0d_0e0f_1011,
            },
            mode: 0x8000_01ed,
            atime: 1_000_000_001,
            mtime: 1_000_000_002,
            length: 0,
            name: b"lib",
            uid: b"glenda",
            gid: b"sys",
            muid: b"bootes",
        }
    }

    fn plain() -> Stat<'static> {
        Stat {
            kind: 0,
            dev: 0,
            qid: Qid {
                kind: 0,
                version: 9,
                path: 0x21,
            },
            mode: 0o644,
            atime: 7,
            mtime: 8,
            length: 0x0000_0001_0000_0002,
            name: b"",
            uid: b"",
            gid: b"",
            muid: b"",
        }
    }

    /// One message of each kind, and three more walks: its name, the frame Plan 9's `convS2M`
    /// writes for it (`the_frames_are_what_plan_9_s_own_c_writes`), its tag, and the fields
    /// `plan9/driver.c` gives. `names` and `qids` are scratch for the walks'.
    fn frames<'a>(
        names: &'a mut [u8; 66],
        qids: &'a mut [u8; 39],
        stat: &'a [u8],
    ) -> Vec<(&'static str, Vec<u8>, u16, Message<'a>)> {
        // Three names of 3, 6 and 3 bytes are 18 with their counts, and sixteen of one are 48.
        let (three, sixteen) = names.split_at_mut(18);
        let usr_glenda_lib = Names::pack(&[b"usr", b"glenda", b"lib"], three).unwrap();
        let letters: Vec<&[u8]> = b"abcdefghijklmnop".chunks(1).collect();
        let a_to_p = Names::pack(&letters, sixteen).unwrap();
        let visited = Qids::pack(
            &[
                Qid {
                    kind: 0x80,
                    version: 1,
                    path: 0x10,
                },
                Qid {
                    kind: 0x80,
                    version: 2,
                    path: 0x20,
                },
                Qid {
                    kind: 0,
                    version: 3,
                    path: 0x30,
                },
            ],
            qids,
        )
        .unwrap();
        let version: &[u8] = b"9P2000";
        Vec::from([
            (
                "Tversion",
                "1300000064ffff002000000600395032303030",
                NOTAG,
                Message::Tversion {
                    msize: 8192,
                    version,
                },
            ),
            (
                "Rversion",
                "1300000065ffff001000000600395032303030",
                NOTAG,
                Message::Rversion {
                    msize: 4096,
                    version,
                },
            ),
            (
                "Tauth",
                "19000000660100040302010600676c656e646104006d61696e",
                1,
                Message::Tauth {
                    afid: 0x0102_0304,
                    uname: b"glenda",
                    aname: b"main",
                },
            ),
            (
                "Rauth",
                "1400000067010008443322110807060504030201",
                1,
                Message::Rauth {
                    aqid: Qid {
                        kind: 8,
                        version: 0x1122_3344,
                        path: 0x0102_0304_0506_0708,
                    },
                },
            ),
            (
                "Rerror",
                "170000006b02000e0066696c65206e6f7420666f756e64",
                2,
                Message::Rerror {
                    ename: b"file not found",
                },
            ),
            (
                "Tflush",
                "090000006c03000b0a",
                3,
                Message::Tflush { oldtag: 0x0a0b },
            ),
            ("Rflush", "070000006d0300", 3, Message::Rflush),
            (
                "Tattach",
                "190000006804000a0b0c0dffffffff0600676c656e64610000",
                4,
                Message::Tattach {
                    fid: 0x0d0c_0b0a,
                    afid: NOFID,
                    uname: b"glenda",
                    aname: b"",
                },
            ),
            (
                "Rattach",
                "1400000069040080000000000100000000000000",
                4,
                Message::Rattach {
                    qid: Qid {
                        kind: 0x80,
                        version: 0,
                        path: 1,
                    },
                },
            ),
            (
                "Twalk",
                "230000006e05000100000002000000030003007573720600676c656e646103006c6962",
                5,
                Message::Twalk {
                    fid: 1,
                    newfid: 2,
                    names: usr_glenda_lib,
                },
            ),
            (
                "Twalk of no names",
                "110000006e050001000000010000000000",
                5,
                Message::Twalk {
                    fid: 1,
                    newfid: 1,
                    names: Names::NONE,
                },
            ),
            (
                "Twalk of sixteen names",
                "410000006e0500010000000200000010000100610100620100630100640100650100660100670100\
                 6801006901006a01006b01006c01006d01006e01006f010070",
                5,
                Message::Twalk {
                    fid: 1,
                    newfid: 2,
                    names: a_to_p,
                },
            ),
            (
                "Rwalk",
                "300000006f0500030080010000001000000000000000800200000020000000000000000003000000\
                 3000000000000000",
                5,
                Message::Rwalk { qids: visited },
            ),
            (
                "Rwalk of no qids",
                "090000006f05000000",
                5,
                Message::Rwalk { qids: Qids::NONE },
            ),
            (
                "Topen",
                "0c0000007006000200000011",
                6,
                Message::Topen { fid: 2, mode: 0x11 },
            ),
            (
                "Ropen",
                "1800000071060000070000009900000000000000e81f0000",
                6,
                Message::Ropen {
                    qid: Qid {
                        kind: 0,
                        version: 7,
                        path: 0x99,
                    },
                    iounit: 8168,
                },
            ),
            (
                "Tcreate",
                "170000007207000200000005006e6f746573ed01008002",
                7,
                Message::Tcreate {
                    fid: 2,
                    name: b"notes",
                    perm: 0x8000_01ed,
                    mode: 2,
                },
            ),
            (
                "Rcreate",
                "1800000073070080000000009a0000000000000000000000",
                7,
                Message::Rcreate {
                    qid: Qid {
                        kind: 0x80,
                        version: 0,
                        path: 0x9a,
                    },
                    iounit: 0,
                },
            ),
            (
                "Tread",
                "1700000074080002000000080706050403020100100000",
                8,
                Message::Tread {
                    fid: 2,
                    offset: 0x0102_0304_0506_0708,
                    count: 4096,
                },
            ),
            (
                "Rread",
                "180000007508000d00000068656c6c6f2c20776f726c640a",
                8,
                Message::Rread {
                    data: b"hello, world\n",
                },
            ),
            (
                "Twrite",
                "1c000000760900020000000d00000000000000050000006d6f72650a",
                9,
                Message::Twrite {
                    fid: 2,
                    offset: 13,
                    data: b"more\n",
                },
            ),
            (
                "Rwrite",
                "0b00000077090005000000",
                9,
                Message::Rwrite { count: 5 },
            ),
            (
                "Tclunk",
                "0b000000780a0002000000",
                10,
                Message::Tclunk { fid: 2 },
            ),
            ("Rclunk", "07000000790a00", 10, Message::Rclunk),
            (
                "Tremove",
                "0b0000007a0b0003000000",
                11,
                Message::Tremove { fid: 3 },
            ),
            ("Rremove", "070000007b0b00", 11, Message::Rremove),
            (
                "Tstat",
                "0b0000007c0c0001000000",
                12,
                Message::Tstat { fid: 1 },
            ),
            (
                "Rstat",
                "4c0000007d0c00430041004d0003000000800500000011100f0e0d0c0b0aed01008001ca9a3b02ca\
                 9a3b000000000000000003006c69620600676c656e646103007379730600626f6f746573",
                12,
                Message::Rstat { stat },
            ),
            (
                "Twstat",
                "500000007e0d0001000000430041004d0003000000800500000011100f0e0d0c0b0aed01008001ca\
                 9a3b02ca9a3b000000000000000003006c69620600676c656e646103007379730600626f6f746573",
                13,
                Message::Twstat { fid: 1, stat },
            ),
            ("Rwstat", "070000007f0d00", 13, Message::Rwstat),
        ])
        .into_iter()
        .map(|(name, frame, tag, message)| (name, hex(frame), tag, message))
        .collect()
    }

    /// Runs `each` over the frames of [`frames`].
    fn for_each_frame(mut each: impl FnMut(&str, &[u8], u16, Message)) {
        let (mut names, mut qids, stat) = ([0; 66], [0; 39], hex(STAT_LIB));
        let frames = frames(&mut names, &mut qids, &stat);
        assert_eq!(frames.len(), 30);
        for (name, frame, tag, message) in frames {
            each(name, &frame, tag, message);
        }
    }

    /// With its size field set to its length: what a frame is after bytes are cut or added.
    fn sized(mut frame: Vec<u8>) -> Vec<u8> {
        let size = (frame.len() as u32).to_le_bytes();
        frame[..4].copy_from_slice(&size);
        frame
    }

    /// Each frame Plan 9 writes is read as the fields Plan 9 is given, and those fields are
    /// written as that frame: all twenty-seven kinds, a walk of no names and of sixteen, and a
    /// walk's reply of no qids.
    #[test]
    fn plan_9_s_frames_are_read_as_their_fields_and_written_back_the_same() {
        let mut kinds = Vec::new();
        for_each_frame(|name, frame, tag, message| {
            assert_eq!(Message::read(frame), Ok((tag, message)), "{name}");
            let mut out = [0xaa; 96];
            assert_eq!(message.write(tag, &mut out), Ok(frame.len()), "{name}");
            assert_eq!(&out[..frame.len()], frame, "{name}");
            // Nothing is written past the message.
            assert!(out[frame.len()..].iter().all(|&b| b == 0xaa), "{name}");
            // The number is the frame's fifth byte, and a request's is even.
            assert_eq!(message.kind(), frame[4], "{name}");
            assert_eq!(message.is_request(), name.starts_with('T'), "{name}");
            kinds.push(message.kind());
        });
        kinds.sort_unstable();
        kinds.dedup();
        let all: Vec<u8> = (100..=127).filter(|&kind| kind != 106).collect();
        assert_eq!(kinds, all);
    }

    /// A walk's names and its reply's qids come out one by one as they went in, and are packed
    /// only sixteen at the most, and only into room for them.
    #[test]
    fn names_and_qids_are_packed_as_a_walk_carries_them() {
        for_each_frame(|name, _, _, message| match (name, message) {
            ("Twalk", Message::Twalk { names, .. }) => {
                let listed: Vec<&[u8]> = names.iter().collect();
                assert_eq!(listed, [&b"usr"[..], b"glenda", b"lib"]);
                assert_eq!((names.len(), names.is_empty()), (3, false));
            }
            ("Twalk of no names", Message::Twalk { names, .. }) => {
                assert_eq!(
                    (names.iter().count(), names.len(), names.is_empty()),
                    (0, 0, true)
                );
            }
            ("Twalk of sixteen names", Message::Twalk { names, .. }) => {
                let listed: Vec<&[u8]> = names.iter().collect();
                let letters: Vec<&[u8]> = b"abcdefghijklmnop".chunks(1).collect();
                assert_eq!((listed, names.len()), (letters, 16));
            }
            ("Rwalk", Message::Rwalk { qids }) => {
                let listed: Vec<Qid> = qids.iter().collect();
                let visited = [(0x80, 1, 0x10), (0x80, 2, 0x20), (0, 3, 0x30)].map(
                    |(kind, version, path)| Qid {
                        kind,
                        version,
                        path,
                    },
                );
                assert_eq!(listed, visited);
                assert_eq!((qids.len(), qids.is_empty()), (3, false));
            }
            ("Rwalk of no qids", Message::Rwalk { qids }) => {
                assert_eq!(
                    (qids.iter().count(), qids.len(), qids.is_empty()),
                    (0, 0, true)
                );
            }
            (_, Message::Twalk { .. } | Message::Rwalk { .. }) => panic!("{name}"),
            _ => {}
        });

        let seventeen = [&b"a"[..]; 17];
        let mut out = [0; 64];
        assert_eq!(Names::pack(&seventeen, &mut out), Err(Refused::Many));
        assert_eq!(
            Names::pack(&seventeen[..16], &mut out).map(|names| names.len()),
            Ok(16)
        );
        // Sixteen names of one byte are 48 bytes, and "usr" is five.
        assert_eq!(
            Names::pack(&seventeen[..16], &mut out[..47]),
            Err(Refused::Room)
        );
        assert_eq!(Names::pack(&[b"usr"], &mut out[..4]), Err(Refused::Room));
        assert_eq!(
            Names::pack(&[b"usr"], &mut out[..5]).map(|names| names.len()),
            Ok(1)
        );
        assert_eq!(Names::pack(&[], &mut []), Ok(Names::NONE));

        let qid = Qid {
            kind: 1,
            version: 2,
            path: 3,
        };
        let mut out = [0; 17 * QID];
        assert_eq!(Qids::pack(&[qid; 17], &mut out), Err(Refused::Many));
        assert_eq!(
            Qids::pack(&[qid; 16], &mut out).map(|qids| qids.len()),
            Ok(16)
        );
        assert_eq!(
            Qids::pack(&[qid; 16], &mut out[..16 * QID - 1]),
            Err(Refused::Room)
        );
        assert_eq!(Qids::pack(&[qid], &mut out[..QID - 1]), Err(Refused::Room));
        assert_eq!(Qids::pack(&[], &mut []), Ok(Qids::NONE));
    }

    /// A frame's size field is to be its length: one more or one less is refused, whatever the
    /// frame. With the size put right, a frame cut by a byte ends before a field does, and one
    /// with a byte more has that byte left over.
    #[test]
    fn a_frame_is_refused_when_its_size_or_its_fields_are_not_its_length() {
        for_each_frame(|name, frame, _, _| {
            for other in [frame.len() as u32 - 1, frame.len() as u32 + 1, 0, u32::MAX] {
                let mut wrong = frame.to_vec();
                wrong[..4].copy_from_slice(&other.to_le_bytes());
                assert_eq!(Message::read(&wrong), Err(Refused::Size), "{name} {other}");
            }
            let cut = &frame[..frame.len() - 1];
            assert_eq!(
                Message::read(cut),
                Err(if cut.len() < HEADER {
                    Refused::Short
                } else {
                    Refused::Size
                }),
                "{name}"
            );
            assert_eq!(
                Message::read(&sized(cut.to_vec())),
                Err(Refused::Short),
                "{name}"
            );
            let mut more = frame.to_vec();
            more.push(0);
            assert_eq!(Message::read(&more), Err(Refused::Size), "{name}");
            assert_eq!(Message::read(&sized(more)), Err(Refused::Long), "{name}");
        });
        // Under a header's seven bytes there is no type or tag to read, whatever the size says.
        for len in 0..HEADER {
            let frame = sized([0, 0, 0, 0, 109, 0, 0].to_vec());
            assert_eq!(Message::read(&frame[..len]), Err(Refused::Short), "{len}");
        }
    }

    /// Of the 256 numbers a type can be, twenty-seven are messages. 106, which would be the
    /// request of an error, is none. Four have no fields, and are whole in a header.
    #[test]
    fn no_other_type_is_a_message() {
        let (mut read, mut short, mut none) = (Vec::new(), 0, Vec::new());
        let frames: Vec<[u8; 7]> = (0..=255)
            .map(|kind| [7, 0, 0, 0, kind, 0x34, 0x12])
            .collect();
        for frame in &frames {
            let kind = frame[4];
            match Message::read(frame) {
                Ok((0x1234, message)) => read.push((kind, message)),
                Err(Refused::Short) => short += 1,
                Err(Refused::Kind) => none.push(kind),
                other => panic!("{kind}: {other:?}"),
            }
        }
        let bare = [
            (109, Message::Rflush),
            (121, Message::Rclunk),
            (123, Message::Rremove),
            (127, Message::Rwstat),
        ];
        assert_eq!(read, bare);
        assert_eq!(short, 23);
        let others: Vec<u8> = (0..=255)
            .filter(|kind| !(100..=127).contains(kind) || *kind == 106)
            .collect();
        assert_eq!((none.len(), none), (229, others));
    }

    /// A walk of seventeen names is refused, and a reply of seventeen qids, though every byte
    /// of them is there.
    #[test]
    fn a_walk_has_sixteen_names_at_the_most_and_its_reply_sixteen_qids() {
        let walk = |count: u16| {
            let mut frame = Vec::from([0, 0, 0, 0, 110, 5, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
            frame.extend(count.to_le_bytes());
            frame.extend((0..count).flat_map(|_| [1, 0, b'a']));
            sized(frame)
        };
        assert_eq!(
            Message::read(&walk(16)).map(|(tag, message)| (tag, message.kind())),
            Ok((5, 110))
        );
        assert_eq!(Message::read(&walk(17)), Err(Refused::Many));
        assert_eq!(Message::read(&walk(u16::MAX)), Err(Refused::Many));

        let walked = |count: u16| {
            let mut frame = Vec::from([0, 0, 0, 0, 111, 5, 0]);
            frame.extend(count.to_le_bytes());
            frame.extend((0..count).flat_map(|_| [0; QID]));
            sized(frame)
        };
        assert_eq!(
            Message::read(&walked(16)).map(|(tag, message)| (tag, message.kind())),
            Ok((5, 111))
        );
        assert_eq!(Message::read(&walked(17)), Err(Refused::Many));
        assert_eq!(Message::read(&walked(u16::MAX)), Err(Refused::Many));
    }

    /// A count that says more than follows it is refused, and one that says less: of the data
    /// read or written, of a walk's names and its reply's qids, of a string, of a stat.
    #[test]
    fn a_count_is_what_follows_it() {
        // (the frame, where its count is, how many bytes the count is)
        let counted = [
            (
                "Rread",
                "180000007508000d00000068656c6c6f2c20776f726c640a",
                7,
                4,
            ),
            (
                "Twrite",
                "1c000000760900020000000d00000000000000050000006d6f72650a",
                19,
                4,
            ),
            (
                "Twalk",
                "230000006e05000100000002000000030003007573720600676c656e646103006c6962",
                15,
                2,
            ),
            (
                "Rwalk of one qid",
                "160000006f0500010080010000001000000000000000",
                7,
                2,
            ),
            (
                "Rerror",
                "170000006b02000e0066696c65206e6f7420666f756e64",
                7,
                2,
            ),
            ("Rstat", "0b0000007d0c0002000000", 7, 2),
        ];
        for (name, frame, at, width) in counted {
            let frame = hex(frame);
            assert!(Message::read(&frame).is_ok(), "{name}");
            let count = frame[at];
            assert!(frame[at + 1..at + width].iter().all(|&b| b == 0), "{name}");
            let with = |count: u8| {
                let mut frame = frame.clone();
                frame[at] = count;
                frame
            };
            assert_eq!(
                Message::read(&with(count + 1)),
                Err(Refused::Short),
                "{name}"
            );
            assert_eq!(
                Message::read(&with(count - 1)),
                Err(Refused::Long),
                "{name}"
            );
        }
    }

    /// A message is written only into a buffer that holds all of it.
    #[test]
    fn a_message_is_written_only_into_room_for_it() {
        for_each_frame(|name, frame, tag, message| {
            for room in 0..frame.len() {
                let mut out = [0; 96];
                assert_eq!(
                    message.write(tag, &mut out[..room]),
                    Err(Refused::Room),
                    "{name} {room}"
                );
            }
            let mut out = [0; 96];
            assert_eq!(
                message.write(tag, &mut out[..frame.len()]),
                Ok(frame.len()),
                "{name}"
            );
        });
    }

    /// A string's count is two bytes, and so is a stat's, in a message and in the stat itself:
    /// one of 65,536 bytes is not written. A message's four-byte counts are not tried: no test
    /// here holds four gigabytes.
    #[test]
    fn what_is_too_long_for_its_count_is_not_written() {
        let long = [b'a'; 65_536];
        let mut out = [0; 65_536 + 128];
        let fits = &long[..65_535];
        for (string, written) in [
            (&long[..], Err(Refused::Big)),
            (fits, Ok(HEADER + 2 + 65_535)),
        ] {
            assert_eq!(
                Message::Rerror { ename: string }.write(1, &mut out),
                written
            );
            assert_eq!(Message::Rstat { stat: string }.write(1, &mut out), written);
            assert_eq!(
                Message::Twstat {
                    fid: 1,
                    stat: string
                }
                .write(1, &mut out),
                written.map(|n| n + 4)
            );
            assert_eq!(
                Message::Tversion {
                    msize: 1,
                    version: string
                }
                .write(1, &mut out),
                written.map(|n| n + 4)
            );
            assert_eq!(
                Names::pack(&[b"a", string], &mut out).map(|names| names.len()),
                written.map(|_| 2)
            );
        }
        // A stat's size counts all but its own two bytes: 47 and its strings.
        let most = 65_535 - (STAT - 2);
        for (name, written) in [
            (&long[..most + 1], Err(Refused::Big)),
            (&long[..most], Ok(65_537)),
        ] {
            assert_eq!(Stat { name, ..plain() }.write(&mut out), written);
            assert_eq!(
                Stat {
                    muid: name,
                    ..plain()
                }
                .write(&mut out),
                written
            );
        }
        assert_eq!(
            Stat {
                name: &long,
                ..plain()
            }
            .write(&mut out),
            Err(Refused::Big)
        );
    }

    /// The size field says where a frame ends, once its four bytes are there, and no message
    /// is shorter than a header.
    #[test]
    fn the_size_field_says_where_a_frame_ends() {
        for_each_frame(|name, frame, _, _| {
            assert_eq!(size(frame), Ok(frame.len()), "{name}");
            assert_eq!(size(&frame[..4]), Ok(frame.len()), "{name}");
            for len in 0..4 {
                assert_eq!(size(&frame[..len]), Err(Refused::Short), "{name} {len}");
            }
        });
        assert_eq!(size(&[6, 0, 0, 0]), Err(Refused::Size));
        assert_eq!(size(&[7, 0, 0, 0]), Ok(7));
        assert_eq!(size(&[0, 0, 0, 0, 0, 0, 0, 0]), Err(Refused::Size));
        assert_eq!(size(&[0x04, 0x03, 0x02, 0x01]), Ok(0x0102_0304));
    }

    /// A stat is read as the fields Plan 9 was given and written back as Plan 9 wrote it, and
    /// a directory's stats are read one after another.
    #[test]
    fn plan_9_s_stats_are_read_as_their_fields_and_written_back_the_same() {
        for (bytes, stat) in [(hex(STAT_LIB), lib()), (hex(STAT_PLAIN), plain())] {
            assert_eq!(Stat::read(&bytes), Ok(stat));
            let mut out = [0xaa; 96];
            assert_eq!(stat.write(&mut out), Ok(bytes.len()));
            assert_eq!(out[..bytes.len()], bytes[..]);
            assert!(out[bytes.len()..].iter().all(|&b| b == 0xaa));
            for room in 0..bytes.len() {
                assert_eq!(stat.write(&mut out[..room]), Err(Refused::Room), "{room}");
            }
        }
        assert_eq!(hex(STAT_PLAIN).len(), STAT);

        // The directory Plan 9's bytes make: the plain file's stat, then lib's.
        let directory = [hex(STAT_PLAIN), hex(STAT_LIB)].concat();
        let (first, rest) = Stat::first(&directory).unwrap();
        let (second, end) = Stat::first(rest).unwrap();
        assert_eq!((first, second, end), (plain(), lib(), &[][..]));
        assert_eq!(Stat::first(end), Err(Refused::Short));
        assert_eq!(Stat::read(&directory), Err(Refused::Long));
    }

    /// A stat's own size is to be its fields' length: with more or less in it, or after it, it
    /// is refused.
    #[test]
    fn a_stat_is_refused_when_its_size_is_not_its_fields_length() {
        let stat = hex(STAT_LIB);
        let size = stat[0];
        assert_eq!((usize::from(size), stat[1]), (stat.len() - 2, 0));
        let with = |size: u8, len: usize| {
            let mut stat = stat.clone();
            stat[0] = size;
            stat.resize(len, 0);
            stat
        };
        // The size says a byte more than there is: the stat is not all there.
        assert_eq!(Stat::read(&with(size + 1, stat.len())), Err(Refused::Short));
        // A byte more is there, and the size counts it: it is left over inside the stat.
        assert_eq!(
            Stat::read(&with(size + 1, stat.len() + 1)),
            Err(Refused::Long)
        );
        // The size says a byte less: the last string runs past it.
        assert_eq!(Stat::read(&with(size - 1, stat.len())), Err(Refused::Short));
        assert_eq!(
            Stat::first(&with(size - 1, stat.len())).map(|_| ()),
            Err(Refused::Short)
        );
        // A byte after a whole stat is the next stat's, to `first`, and too much, to `read`.
        assert_eq!(
            Stat::first(&with(size, stat.len() + 1)),
            Ok((lib(), &[0][..]))
        );
        assert_eq!(Stat::read(&with(size, stat.len() + 1)), Err(Refused::Long));
        // Cut anywhere, it is short.
        for len in 0..stat.len() {
            assert_eq!(Stat::read(&stat[..len]), Err(Refused::Short), "{len}");
        }
    }

    /// Text is UTF-8 with no NUL in it. A message's strings are read whatever they hold.
    #[test]
    fn text_is_utf8_with_no_nul() {
        assert_eq!(text(b"glenda"), Some("glenda"));
        assert_eq!(text(b""), Some(""));
        assert_eq!(
            text("caf\u{e9} \u{4e16}".as_bytes()),
            Some("caf\u{e9} \u{4e16}")
        );
        assert_eq!(text(b"gl\0enda"), None);
        assert_eq!(text(b"\0"), None);
        assert_eq!(text(&[0xff]), None);
        assert_eq!(text(&[b'a', 0xc3]), None);
        let not_text = Message::Rerror { ename: &[0xff, 0] };
        let mut out = [0; 16];
        let len = not_text.write(1, &mut out).unwrap();
        assert_eq!(Message::read(&out[..len]), Ok((1, not_text)));
    }

    /// Where Plan 9's own C is read from: plan9foundation/plan9 on GitHub, at this commit.
    const PLAN9: &str = "ed1a9c21e3297d7497a48053d33683375c75fbb4";
    /// The five files of it the driver is built with, each with the id git gives its bytes at
    /// that commit.
    const PLAN9_FILES: [(&str, &str); 5] = [
        (
            "sys/include/fcall.h",
            "25a73636f5bdb3822688d5b87708dc73eb012da9",
        ),
        (
            "sys/src/libc/9sys/convS2M.c",
            "fb5f596cea0c8f0b22ba0fd8de9074699230a534",
        ),
        (
            "sys/src/libc/9sys/convM2S.c",
            "fcdcd42d60f6f0d533747aab47b01af7651cf926",
        ),
        (
            "sys/src/libc/9sys/convD2M.c",
            "dfc0e5d79f1afdcf0b219a9787e30e4d43d45b70",
        ),
        (
            "sys/src/libc/9sys/convM2D.c",
            "6f4b4bd935bef68910883fe15680609ff24489f0",
        ),
    ];

    /// The frames and the two stats the tests above hold are what Plan 9's own C writes for the
    /// fields `plan9/driver.c` gives it, and what Plan 9's own reader takes back: the test
    /// fetches Plan 9's four converters and `fcall.h`, holds each to its git id, builds the
    /// driver with them and compares what it prints. Plan 9's writer refuses a walk of
    /// seventeen names, a reply of seventeen qids, and type 106. The fields are written twice,
    /// in C there and in Rust in [`frames`], [`lib`] and [`plain`]: nothing compares the two but
    /// the bytes.
    #[test]
    #[ignore = "fetches five files of Plan 9's source and builds them with the host's C compiler"]
    fn the_frames_are_what_plan_9_s_own_c_writes() {
        use std::collections::BTreeMap;
        use std::format;
        use std::path::Path;
        use std::process::Command;
        use std::string::{String, ToString};
        use std::{env, fs};

        fn run(command: &mut Command) -> String {
            let out = command.output().unwrap();
            assert!(
                out.status.success(),
                "{command:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            String::from_utf8(out.stdout).unwrap()
        }

        let ours = Path::new(env!("CARGO_MANIFEST_DIR")).join("plan9");
        let dir = env::temp_dir().join(format!("tentzhen-ninep-plan9-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let mut converters = Vec::new();
        for (path, id) in PLAN9_FILES {
            let file = dir.join(path.rsplit('/').next().unwrap());
            run(Command::new("curl")
                .args(["-sSfL", "--retry", "3", "-o"])
                .arg(&file)
                .arg(format!(
                    "https://raw.githubusercontent.com/plan9foundation/plan9/{PLAN9}/{path}"
                )));
            let is = run(Command::new("git")
                .args(["hash-object", "--no-filters"])
                .arg(&file));
            assert_eq!(is.trim(), id, "{path}");
            if path.ends_with(".c") {
                converters.push(file);
            }
        }
        let driver = dir.join("driver");
        run(Command::new("cc")
            .args(["-std=gnu11", "-w", "-I"])
            .arg(&ours)
            .arg("-I")
            .arg(&dir)
            .arg("-o")
            .arg(&driver)
            .arg(ours.join("driver.c"))
            .args(&converters));
        let printed = run(&mut Command::new(&driver));
        let wrote: BTreeMap<String, String> = printed
            .lines()
            .map(|line| {
                let (name, bytes) = line.split_once(": ").unwrap();
                (name.to_string(), bytes.to_string())
            })
            .collect();
        assert_eq!(
            wrote.len(),
            printed.lines().count(),
            "a name is printed twice"
        );

        let mut held = BTreeMap::new();
        for_each_frame(|name, frame, _, _| {
            let bytes: String = frame.iter().map(|b| format!("{b:02x}")).collect();
            held.insert(name.to_string(), bytes);
        });
        held.insert("stat".to_string(), STAT_LIB.to_string());
        held.insert("stat of no strings".to_string(), STAT_PLAIN.to_string());
        for refused in [
            "Twalk of seventeen names",
            "Rwalk of seventeen qids",
            "Terror",
        ] {
            held.insert(refused.to_string(), "refused".to_string());
        }
        assert_eq!(held.len(), 35);
        assert_eq!(wrote, held);
        fs::remove_dir_all(&dir).unwrap();
    }
}
