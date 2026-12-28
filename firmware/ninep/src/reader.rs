//! The reader of a frame: the functions that read a header, a type's fields and a whole message,
//! and the cursor under them. This is the code Verus proves. Every function here carries a
//! contract, which is an attribute that only Verus sees, and returns what the contract says: what
//! the contracts are written in is in `spec.rs`, and what they come to in `layout.rs`. A test
//! holds this file to have no function without one (`crates/repo`,
//! `a_proved_file_has_no_function_without_a_contract`).

#[cfg(verus_keep_ghost)]
use crate::layout::*;
#[cfg(verus_keep_ghost)]
use crate::spec::*;
use crate::{HEADER, Message, Names, QID, Qid, Qids, Refused, WALK, kind};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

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
pub(crate) fn header(frame: &[u8]) -> Result<(u8, u16, Reader<'_>), Refused> {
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
pub(crate) fn read<'a>(frame: &'a [u8]) -> Result<(u16, Message<'a>), Refused> {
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
pub(crate) fn fields<'a>(kind: u8, r: &mut Reader<'a>) -> Result<Message<'a>, Refused> {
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
pub(crate) fn names<'a>(r: &mut Reader<'a>) -> Result<Names<'a>, Refused> {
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
pub(crate) fn qids<'a>(r: &mut Reader<'a>) -> Result<Qids<'a>, Refused> {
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

/// The bytes not yet read.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reader<'a>(pub(crate) &'a [u8]);

impl<'a> Reader<'a> {
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            match s_bytes(old(self).0@, count as int) {
                Ok((bytes, rest)) => r is Ok && r->Ok_0@ == bytes && final(self).0@ == rest,
                Err(e) => r is Err && r->Err_0 == e,
            },
    ))]
    pub(crate) fn bytes(&mut self, count: usize) -> Result<&'a [u8], Refused> {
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
    pub(crate) fn u8(&mut self) -> Result<u8, Refused> {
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
    pub(crate) fn u16(&mut self) -> Result<u16, Refused> {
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
    pub(crate) fn u32(&mut self) -> Result<u32, Refused> {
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
    pub(crate) fn u64(&mut self) -> Result<u64, Refused> {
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
    pub(crate) fn string(&mut self) -> Result<&'a [u8], Refused> {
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
    pub(crate) fn data(&mut self) -> Result<&'a [u8], Refused> {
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
    pub(crate) fn strings(&mut self, count: u16) -> Result<(), Refused> {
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
    pub(crate) fn qid(&mut self) -> Result<Qid, Refused> {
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
    pub(crate) fn end(self) -> Result<(), Refused> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Refused::Long)
        }
    }
}
