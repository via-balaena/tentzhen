//! What the reader's contracts are written in: a second reader, as functions of a frame's bytes,
//! which Verus holds the code to line by line (`reader.rs`). For Verus alone: no other compiler
//! sees this file. Nothing here is in the trusted base: the theorem in `layout.rs` is that `s_read` is the
//! layout there and nothing else, so a mistake here that the code shares would fail that proof.

use crate::layout::*;
use crate::*;
use vstd::prelude::*;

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
