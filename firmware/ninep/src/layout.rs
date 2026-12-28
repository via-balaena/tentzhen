//! What a frame is, written out from the manual, and what is proved of it. For Verus alone: no
//! other compiler sees this file. It is what the proof is read against, so it is in the trusted
//! base (`trusted-base.toml`, `nine-p-layout`), and the lemmas that Verus checks are not here but
//! in `lemmas.rs`.
//!
//! First, what a message is taken to be: a [`MessageV`] is a `Message` with its bytes as they
//! are ([`message_view`]). Then the layout, a second time, forwards, as the manual writes it
//! (`intro(5)`: `size[4] type[1] tag[2]` and then the type's fields, each number with its low
//! byte first), with no word of the reader in it. That it is the manual's is not proved: it is
//! to be read against the manual. A message here is one by its layout alone: a string is any
//! bytes, a stat is its bytes, and nothing of a session is in it, such as a version's text, a tag
//! in use, a fid, or the size agreed.
//!
//! Last, the statements. [`a_frame_is_read_as_the_message_it_is`] is the theorem: the reader's
//! specification, `s_read` (`spec.rs`), gives a tag and a message for a frame exactly when the
//! message can be written ([`wf`]), the frame is no longer than a size field can say, and the
//! frame is that message's with that tag. So no two messages have one frame
//! ([`a_frame_is_one_message_s`]), a walk's names are one list of strings
//! ([`names_are_one_list`]), and the size at a frame's start is its length
//! ([`the_size_at_a_frame_s_start_is_its_length`]). The reader itself is proved, beside its
//! code, to return what `s_read` gives (`reader.rs`).

use crate::lemmas::*;
use crate::spec::*;
use crate::*;
use vstd::prelude::*;

verus! {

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

/// A walk's names, as the contracts take them.
pub open(crate) spec fn names_view(names: Names) -> NamesV {
    NamesV { count: names.count, bytes: names.bytes@ }
}

/// A walk's reply's qids, as the contracts take them.
pub open(crate) spec fn qids_view(qids: Qids) -> QidsV {
    QidsV { count: qids.count, bytes: qids.bytes@ }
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

/// A message, as the contracts take it: each field by its name, its bytes as they are.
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

/// A number as two bytes, the low byte first.
pub open spec fn e16(v: u16) -> Seq<u8> {
    seq![(v & 0xff) as u8, ((v >> 8) & 0xff) as u8]
}

/// A number as four bytes, the low byte first.
pub open spec fn e32(v: u32) -> Seq<u8> {
    seq![
        (v & 0xff) as u8,
        ((v >> 8) & 0xff) as u8,
        ((v >> 16) & 0xff) as u8,
        ((v >> 24) & 0xff) as u8,
    ]
}

/// A number as eight bytes, the low byte first.
pub open spec fn e64(v: u64) -> Seq<u8> {
    seq![
        (v & 0xff) as u8,
        ((v >> 8) & 0xff) as u8,
        ((v >> 16) & 0xff) as u8,
        ((v >> 24) & 0xff) as u8,
        ((v >> 32) & 0xff) as u8,
        ((v >> 40) & 0xff) as u8,
        ((v >> 48) & 0xff) as u8,
        ((v >> 56) & 0xff) as u8,
    ]
}

// A field, and then `rest`: the manual writes a message as its fields one after another.

#[verifier::opaque]
pub open spec fn p8(v: u8, rest: Seq<u8>) -> Seq<u8> {
    seq![v] + rest
}

#[verifier::opaque]
pub open spec fn p16(v: u16, rest: Seq<u8>) -> Seq<u8> {
    e16(v) + rest
}

#[verifier::opaque]
pub open spec fn p32(v: u32, rest: Seq<u8>) -> Seq<u8> {
    e32(v) + rest
}

#[verifier::opaque]
pub open spec fn p64(v: u64, rest: Seq<u8>) -> Seq<u8> {
    e64(v) + rest
}

/// `string[s]`: a two-byte count and the bytes.
#[verifier::opaque]
pub open spec fn p_string(b: Seq<u8>, rest: Seq<u8>) -> Seq<u8> {
    p16(b.len() as u16, b + rest)
}

/// `count[4] data[count]`.
#[verifier::opaque]
pub open spec fn p_data(b: Seq<u8>, rest: Seq<u8>) -> Seq<u8> {
    p32(b.len() as u32, b + rest)
}

/// `qid[13]`: its type, its version and its path.
#[verifier::opaque]
pub open spec fn p_qid(q: Qid, rest: Seq<u8>) -> Seq<u8> {
    p8(q.kind, p32(q.version, p64(q.path, rest)))
}

/// `nwname[2] nwname*(wname[s])`.
#[verifier::opaque]
pub open spec fn p_names(n: NamesV, rest: Seq<u8>) -> Seq<u8> {
    p16(n.count, n.bytes + rest)
}

/// `nwqid[2] nwqid*(wqid[13])`.
#[verifier::opaque]
pub open spec fn p_qids(q: QidsV, rest: Seq<u8>) -> Seq<u8> {
    p16(q.count, q.bytes + rest)
}

/// A string's count fits its two bytes.
pub open spec fn wf_string(b: Seq<u8>) -> bool {
    b.len() <= 0xffff
}

/// Data's count fits its four bytes.
pub open spec fn wf_data(b: Seq<u8>) -> bool {
    b.len() <= 0xffff_ffff
}

/// Strings one after another (`nwname*(wname[s])`), and then `rest`.
pub open spec fn p_strings(l: Seq<Seq<u8>>, rest: Seq<u8>) -> Seq<u8>
    decreases l.len(),
{
    if l.len() == 0 {
        rest
    } else {
        p_string(l[0], p_strings(l.drop_first(), rest))
    }
}

/// Each string's count fits its two bytes.
pub open spec fn wf_strings(l: Seq<Seq<u8>>) -> bool {
    forall|i: int| 0 <= i < l.len() ==> wf_string(#[trigger] l[i])
}

/// The names `n` holds are the strings `l`: sixteen at the most, and its bytes are those
/// strings one after another and nothing more.
pub open spec fn names_are(n: NamesV, l: Seq<Seq<u8>>) -> bool {
    &&& l.len() == n.count
    &&& n.count <= 16
    &&& wf_strings(l)
    &&& n.bytes == p_strings(l, Seq::<u8>::empty())
}

/// A walk's names that can be written: there are strings they are.
pub open spec fn wf_names(n: NamesV) -> bool {
    exists|l: Seq<Seq<u8>>| names_are(n, l)
}

/// Sixteen qids at the most, of thirteen bytes each.
pub open spec fn wf_qids(q: QidsV) -> bool {
    q.count <= 16 && q.bytes.len() == q.count * 13
}

/// A message that can be written: each count fits its field.
pub open spec fn wf(m: MessageV) -> bool {
    match m {
        MessageV::Tversion { version, .. } => wf_string(version),
        MessageV::Rversion { version, .. } => wf_string(version),
        MessageV::Tauth { uname, aname, .. } => wf_string(uname) && wf_string(aname),
        MessageV::Rerror { ename } => wf_string(ename),
        MessageV::Tattach { uname, aname, .. } => wf_string(uname) && wf_string(aname),
        MessageV::Twalk { names, .. } => wf_names(names),
        MessageV::Rwalk { qids } => wf_qids(qids),
        MessageV::Tcreate { name, .. } => wf_string(name),
        MessageV::Rread { data } => wf_data(data),
        MessageV::Twrite { data, .. } => wf_data(data),
        MessageV::Rstat { stat } => wf_string(stat),
        MessageV::Twstat { stat, .. } => wf_string(stat),
        _ => true,
    }
}

/// A message's number (`fcall.h`).
pub open spec fn kind_of(m: MessageV) -> u8 {
    match m {
        MessageV::Tversion { .. } => 100,
        MessageV::Rversion { .. } => 101,
        MessageV::Tauth { .. } => 102,
        MessageV::Rauth { .. } => 103,
        MessageV::Tattach { .. } => 104,
        MessageV::Rattach { .. } => 105,
        MessageV::Rerror { .. } => 107,
        MessageV::Tflush { .. } => 108,
        MessageV::Rflush => 109,
        MessageV::Twalk { .. } => 110,
        MessageV::Rwalk { .. } => 111,
        MessageV::Topen { .. } => 112,
        MessageV::Ropen { .. } => 113,
        MessageV::Tcreate { .. } => 114,
        MessageV::Rcreate { .. } => 115,
        MessageV::Tread { .. } => 116,
        MessageV::Rread { .. } => 117,
        MessageV::Twrite { .. } => 118,
        MessageV::Rwrite { .. } => 119,
        MessageV::Tclunk { .. } => 120,
        MessageV::Rclunk => 121,
        MessageV::Tremove { .. } => 122,
        MessageV::Rremove => 123,
        MessageV::Tstat { .. } => 124,
        MessageV::Rstat { .. } => 125,
        MessageV::Twstat { .. } => 126,
        MessageV::Rwstat => 127,
    }
}

/// A message's fields, one after another as the manual's section 5 lists them, and then
/// `rest`.
pub open spec fn p_fields(m: MessageV, rest: Seq<u8>) -> Seq<u8> {
    match m {
        MessageV::Tversion { msize, version } => p32(msize, p_string(version, rest)),
        MessageV::Rversion { msize, version } => p32(msize, p_string(version, rest)),
        MessageV::Tauth { afid, uname, aname } => p32(afid, p_string(uname, p_string(aname, rest))),
        MessageV::Rauth { aqid } => p_qid(aqid, rest),
        MessageV::Rerror { ename } => p_string(ename, rest),
        MessageV::Tflush { oldtag } => p16(oldtag, rest),
        MessageV::Rflush => rest,
        MessageV::Tattach { fid, afid, uname, aname } => p32(
            fid,
            p32(afid, p_string(uname, p_string(aname, rest))),
        ),
        MessageV::Rattach { qid } => p_qid(qid, rest),
        MessageV::Twalk { fid, newfid, names } => p32(fid, p32(newfid, p_names(names, rest))),
        MessageV::Rwalk { qids } => p_qids(qids, rest),
        MessageV::Topen { fid, mode } => p32(fid, p8(mode, rest)),
        MessageV::Ropen { qid, iounit } => p_qid(qid, p32(iounit, rest)),
        MessageV::Tcreate { fid, name, perm, mode } => p32(
            fid,
            p_string(name, p32(perm, p8(mode, rest))),
        ),
        MessageV::Rcreate { qid, iounit } => p_qid(qid, p32(iounit, rest)),
        MessageV::Tread { fid, offset, count } => p32(fid, p64(offset, p32(count, rest))),
        MessageV::Rread { data } => p_data(data, rest),
        MessageV::Twrite { fid, offset, data } => p32(fid, p64(offset, p_data(data, rest))),
        MessageV::Rwrite { count } => p32(count, rest),
        MessageV::Tclunk { fid } => p32(fid, rest),
        MessageV::Rclunk => rest,
        MessageV::Tremove { fid } => p32(fid, rest),
        MessageV::Rremove => rest,
        MessageV::Tstat { fid } => p32(fid, rest),
        MessageV::Rstat { stat } => p_string(stat, rest),
        MessageV::Twstat { fid, stat } => p32(fid, p_string(stat, rest)),
        MessageV::Rwstat => rest,
    }
}

/// The frame a message with a tag is, by the manual: `size[4] type[1] tag[2]` and the fields,
/// where the size counts all of it, its own four bytes too.
pub open spec fn frame(tag: u16, m: MessageV) -> Seq<u8> {
    let after_size = p8(kind_of(m), p16(tag, p_fields(m, Seq::<u8>::empty())));
    p32((4 + after_size.len()) as u32, after_size)
}

/// The theorem. The reader's specification reads a tag and a message from a frame exactly
/// when the message can be written, the frame is no longer than a size field can say, and
/// the frame is that message's with that tag. So a frame that is no message's is refused,
/// and no two messages have one frame.
pub proof fn a_frame_is_read_as_the_message_it_is(f: Seq<u8>, tag: u16, m: MessageV)
    ensures
        s_read(f) == Ok::<(u16, MessageV), Refused>((tag, m)) <==> (wf(m) && f.len() <= 0xffff_ffff
            && f == frame(tag, m)),
{
    what_is_read_is_the_frame_s_message(f);
    if wf(m) && frame(tag, m).len() <= 0xffff_ffff {
        a_frame_is_read_as_its_message(tag, m);
    }
}

/// No two messages have one frame, nor one message under two tags.
pub proof fn a_frame_is_one_message_s(tag: u16, m: MessageV, other_tag: u16, other: MessageV)
    requires
        wf(m),
        wf(other),
        frame(tag, m).len() <= 0xffff_ffff,
        frame(tag, m) == frame(other_tag, other),
    ensures
        tag == other_tag,
        m == other,
{
    a_frame_is_read_as_the_message_it_is(frame(tag, m), tag, m);
    a_frame_is_read_as_the_message_it_is(frame(tag, m), other_tag, other);
}

/// The size read at the start of a message's frame, from four bytes of it or more, is the
/// frame's length, and a header's at the least. So [`size`](crate::size), by its contract,
/// gives whatever carries the frames that length to cut them by.
pub proof fn the_size_at_a_frame_s_start_is_its_length(tag: u16, m: MessageV, start: Seq<u8>)
    requires
        frame(tag, m).len() <= 0xffff_ffff,
        4 <= start.len() <= frame(tag, m).len(),
        start == frame(tag, m).subrange(0, start.len() as int),
    ensures
        s_u32(start) is Ok,
        s_u32(start)->Ok_0.0 as int == frame(tag, m).len(),
        s_u32(start)->Ok_0.0 >= HEADER,
{
    reveal(p8);
    reveal(p16);
    reveal(p32);
    let f = frame(tag, m);
    let after_size = p8(kind_of(m), p16(tag, p_fields(m, Seq::<u8>::empty())));
    read_p32((4 + after_size.len()) as u32, after_size);
    assert(start.subrange(0, 4) =~= f.subrange(0, 4));
}

/// A walk's names are one list of strings: no two lists are laid out as the same bytes.
pub proof fn names_are_one_list(n: NamesV, l: Seq<Seq<u8>>, other: Seq<Seq<u8>>)
    requires
        names_are(n, l),
        names_are(n, other),
    ensures
        l == other,
{
    strings_laid_out_are_the_ones_read(l, Seq::<u8>::empty());
    strings_laid_out_are_the_ones_read(other, Seq::<u8>::empty());
}

} // verus!
