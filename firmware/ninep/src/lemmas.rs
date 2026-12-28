//! The lemmas under the theorem of `layout.rs`: that the reader's specification (`spec.rs`) reads
//! what the layout lays out, field by field and type by type, and that what it reads was laid
//! out. For Verus alone: no other compiler sees this file. Verus checks every one, so nothing
//! here is trusted, and nothing here is code that runs: it is the proof's own text.

use crate::layout::*;
use crate::spec::*;
use crate::*;
use vstd::prelude::*;

verus! {

/// What the proofs here and beside the reader take of the machine: Verus gives a `usize` 32
/// bits or 64, with no word of ours, and proves neither alone. The targets this crate is
/// built for have one or the other.
pub proof fn a_word_is_32_or_64_bits()
    ensures
        usize::MAX == 0xffff_ffff || usize::MAX == 0xffff_ffff_ffff_ffff,
{
}

// ---- numbers and their bytes

proof fn bytes_of_16(v: u16)
    ensures
        ((((v & 0xff) as u8) as u16) | ((((v >> 8) & 0xff) as u8) as u16) << 8) == v,
{
    assert(((((v & 0xff) as u8) as u16) | ((((v >> 8) & 0xff) as u8) as u16) << 8) == v)
        by (bit_vector);
}

proof fn number_of_2(a: u8, b: u8)
    ensures
        ((((a as u16) | ((b as u16) << 8)) & 0xff) as u8) == a,
        (((((a as u16) | ((b as u16) << 8)) >> 8) & 0xff) as u8) == b,
{
    assert(((((a as u16) | ((b as u16) << 8)) & 0xff) as u8) == a) by (bit_vector);
    assert((((((a as u16) | ((b as u16) << 8)) >> 8) & 0xff) as u8) == b) by (bit_vector);
}

proof fn bytes_of_32(v: u32)
    ensures
        ((((v & 0xff) as u8) as u32) | ((((v >> 8) & 0xff) as u8) as u32) << 8
            | ((((v >> 16) & 0xff) as u8) as u32) << 16 | ((((v >> 24) & 0xff) as u8) as u32)
            << 24) == v,
{
    assert(((((v & 0xff) as u8) as u32) | ((((v >> 8) & 0xff) as u8) as u32) << 8
        | ((((v >> 16) & 0xff) as u8) as u32) << 16 | ((((v >> 24) & 0xff) as u8) as u32) << 24)
        == v) by (bit_vector);
}

proof fn number_of_4(a: u8, b: u8, c: u8, d: u8)
    ensures
        ({
            let v = (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24);
            &&& ((v & 0xff) as u8) == a
            &&& (((v >> 8) & 0xff) as u8) == b
            &&& (((v >> 16) & 0xff) as u8) == c
            &&& (((v >> 24) & 0xff) as u8) == d
        }),
{
    let v = (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24);
    assert(((v & 0xff) as u8) == a) by (bit_vector)
        requires
            v == (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24),
    ;
    assert((((v >> 8) & 0xff) as u8) == b) by (bit_vector)
        requires
            v == (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24),
    ;
    assert((((v >> 16) & 0xff) as u8) == c) by (bit_vector)
        requires
            v == (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24),
    ;
    assert((((v >> 24) & 0xff) as u8) == d) by (bit_vector)
        requires
            v == (a as u32) | ((b as u32) << 8) | ((c as u32) << 16) | ((d as u32) << 24),
    ;
}

proof fn bytes_of_64(v: u64)
    ensures
        ((((v & 0xff) as u8) as u64) | ((((v >> 8) & 0xff) as u8) as u64) << 8
            | ((((v >> 16) & 0xff) as u8) as u64) << 16 | ((((v >> 24) & 0xff) as u8) as u64)
            << 24 | ((((v >> 32) & 0xff) as u8) as u64) << 32 | ((((v >> 40) & 0xff) as u8)
            as u64) << 40 | ((((v >> 48) & 0xff) as u8) as u64) << 48 | ((((v >> 56) & 0xff)
            as u8) as u64) << 56) == v,
{
    assert(((((v & 0xff) as u8) as u64) | ((((v >> 8) & 0xff) as u8) as u64) << 8 | ((((v
        >> 16) & 0xff) as u8) as u64) << 16 | ((((v >> 24) & 0xff) as u8) as u64) << 24 | ((((v
        >> 32) & 0xff) as u8) as u64) << 32 | ((((v >> 40) & 0xff) as u8) as u64) << 40 | ((((v
        >> 48) & 0xff) as u8) as u64) << 48 | ((((v >> 56) & 0xff) as u8) as u64) << 56) == v)
        by (bit_vector);
}

proof fn number_of_8(a: u8, b: u8, c: u8, d: u8, e: u8, f: u8, g: u8, h: u8)
    ensures
        ({
            let v = (a as u64) | ((b as u64) << 8) | ((c as u64) << 16) | ((d as u64) << 24) | ((
            e as u64) << 32) | ((f as u64) << 40) | ((g as u64) << 48) | ((h as u64) << 56);
            &&& ((v & 0xff) as u8) == a
            &&& (((v >> 8) & 0xff) as u8) == b
            &&& (((v >> 16) & 0xff) as u8) == c
            &&& (((v >> 24) & 0xff) as u8) == d
            &&& (((v >> 32) & 0xff) as u8) == e
            &&& (((v >> 40) & 0xff) as u8) == f
            &&& (((v >> 48) & 0xff) as u8) == g
            &&& (((v >> 56) & 0xff) as u8) == h
        }),
{
    let v = (a as u64) | ((b as u64) << 8) | ((c as u64) << 16) | ((d as u64) << 24) | ((e as u64)
        << 32) | ((f as u64) << 40) | ((g as u64) << 48) | ((h as u64) << 56);
    assert({
        &&& ((v & 0xff) as u8) == a
        &&& (((v >> 8) & 0xff) as u8) == b
        &&& (((v >> 16) & 0xff) as u8) == c
        &&& (((v >> 24) & 0xff) as u8) == d
        &&& (((v >> 32) & 0xff) as u8) == e
        &&& (((v >> 40) & 0xff) as u8) == f
        &&& (((v >> 48) & 0xff) as u8) == g
        &&& (((v >> 56) & 0xff) as u8) == h
    }) by (bit_vector)
        requires
            v == (a as u64) | ((b as u64) << 8) | ((c as u64) << 16) | ((d as u64) << 24) | ((e
                as u64) << 32) | ((f as u64) << 40) | ((g as u64) << 48) | ((h as u64) << 56),
    ;
}

// ---- each field: what is laid out is read back, and what is read was laid out so

proof fn read_p8(v: u8, rest: Seq<u8>)
    ensures
        s_u8(p8(v, rest)) == Ok::<(u8, Seq<u8>), Refused>((v, rest)),
{
    reveal(p8);
    let s = p8(v, rest);
    assert(s.subrange(1, s.len() as int) =~= rest);
}

proof fn laid_u8(s: Seq<u8>)
    ensures
        s_u8(s) is Ok ==> s == p8(s_u8(s)->Ok_0.0, s_u8(s)->Ok_0.1),
{
    reveal(p8);
    if s.len() >= 1 {
        assert(s =~= p8(s[0], s.subrange(1, s.len() as int)));
    }
}

proof fn read_p16(v: u16, rest: Seq<u8>)
    ensures
        s_u16(p16(v, rest)) == Ok::<(u16, Seq<u8>), Refused>((v, rest)),
{
    reveal(p16);
    bytes_of_16(v);
    let s = p16(v, rest);
    assert(s[0] == (v & 0xff) as u8);
    assert(s[1] == ((v >> 8) & 0xff) as u8);
    assert(s.subrange(2, s.len() as int) =~= rest);
}

proof fn laid_u16(s: Seq<u8>)
    ensures
        s_u16(s) is Ok ==> s == p16(s_u16(s)->Ok_0.0, s_u16(s)->Ok_0.1),
{
    reveal(p16);
    if s.len() >= 2 {
        number_of_2(s[0], s[1]);
        assert(s =~= p16(le16(s), s.subrange(2, s.len() as int)));
    }
}

pub proof fn read_p32(v: u32, rest: Seq<u8>)
    ensures
        s_u32(p32(v, rest)) == Ok::<(u32, Seq<u8>), Refused>((v, rest)),
{
    reveal(p32);
    bytes_of_32(v);
    let s = p32(v, rest);
    assert(s[0] == (v & 0xff) as u8);
    assert(s[1] == ((v >> 8) & 0xff) as u8);
    assert(s[2] == ((v >> 16) & 0xff) as u8);
    assert(s[3] == ((v >> 24) & 0xff) as u8);
    assert(s.subrange(4, s.len() as int) =~= rest);
}

proof fn laid_u32(s: Seq<u8>)
    ensures
        s_u32(s) is Ok ==> s == p32(s_u32(s)->Ok_0.0, s_u32(s)->Ok_0.1),
{
    reveal(p32);
    if s.len() >= 4 {
        number_of_4(s[0], s[1], s[2], s[3]);
        assert(s =~= p32(le32(s), s.subrange(4, s.len() as int)));
    }
}

proof fn read_p64(v: u64, rest: Seq<u8>)
    ensures
        s_u64(p64(v, rest)) == Ok::<(u64, Seq<u8>), Refused>((v, rest)),
{
    reveal(p64);
    bytes_of_64(v);
    let s = p64(v, rest);
    assert(s[0] == (v & 0xff) as u8);
    assert(s[1] == ((v >> 8) & 0xff) as u8);
    assert(s[2] == ((v >> 16) & 0xff) as u8);
    assert(s[3] == ((v >> 24) & 0xff) as u8);
    assert(s[4] == ((v >> 32) & 0xff) as u8);
    assert(s[5] == ((v >> 40) & 0xff) as u8);
    assert(s[6] == ((v >> 48) & 0xff) as u8);
    assert(s[7] == ((v >> 56) & 0xff) as u8);
    assert(s.subrange(8, s.len() as int) =~= rest);
}

proof fn laid_u64(s: Seq<u8>)
    ensures
        s_u64(s) is Ok ==> s == p64(s_u64(s)->Ok_0.0, s_u64(s)->Ok_0.1),
{
    reveal(p64);
    if s.len() >= 8 {
        number_of_8(s[0], s[1], s[2], s[3], s[4], s[5], s[6], s[7]);
        assert(s =~= p64(le64(s), s.subrange(8, s.len() as int)));
    }
}

proof fn read_p_string(b: Seq<u8>, rest: Seq<u8>)
    requires
        wf_string(b),
    ensures
        s_string(p_string(b, rest)) == Ok::<(Seq<u8>, Seq<u8>), Refused>((b, rest)),
{
    reveal(p_string);
    read_p16(b.len() as u16, b + rest);
    let s = b + rest;
    assert(s.subrange(0, b.len() as int) =~= b);
    assert(s.subrange(b.len() as int, s.len() as int) =~= rest);
}

proof fn laid_string(s: Seq<u8>)
    ensures
        s_string(s) is Ok ==> wf_string(s_string(s)->Ok_0.0) && s == p_string(
            s_string(s)->Ok_0.0,
            s_string(s)->Ok_0.1,
        ),
{
    reveal(p_string);
    if s_string(s) is Ok {
        laid_u16(s);
        let after = s_u16(s)->Ok_0.1;
        assert(after =~= s_string(s)->Ok_0.0 + s_string(s)->Ok_0.1);
    }
}

proof fn read_p_data(b: Seq<u8>, rest: Seq<u8>)
    requires
        wf_data(b),
    ensures
        s_data(p_data(b, rest)) == Ok::<(Seq<u8>, Seq<u8>), Refused>((b, rest)),
{
    reveal(p_data);
    read_p32(b.len() as u32, b + rest);
    let s = b + rest;
    assert(s.subrange(0, b.len() as int) =~= b);
    assert(s.subrange(b.len() as int, s.len() as int) =~= rest);
}

proof fn laid_data(s: Seq<u8>)
    ensures
        s_data(s) is Ok ==> wf_data(s_data(s)->Ok_0.0) && s == p_data(
            s_data(s)->Ok_0.0,
            s_data(s)->Ok_0.1,
        ),
{
    reveal(p_data);
    if s_data(s) is Ok {
        laid_u32(s);
        let after = s_u32(s)->Ok_0.1;
        assert(after =~= s_data(s)->Ok_0.0 + s_data(s)->Ok_0.1);
    }
}

proof fn read_p_qid(q: Qid, rest: Seq<u8>)
    ensures
        s_qid(p_qid(q, rest)) == Ok::<(Qid, Seq<u8>), Refused>((q, rest)),
{
    reveal(p_qid);
    read_p8(q.kind, p32(q.version, p64(q.path, rest)));
    read_p32(q.version, p64(q.path, rest));
    read_p64(q.path, rest);
}

proof fn laid_qid(s: Seq<u8>)
    ensures
        s_qid(s) is Ok ==> s == p_qid(s_qid(s)->Ok_0.0, s_qid(s)->Ok_0.1),
{
    reveal(p_qid);
    if s_qid(s) is Ok {
        laid_u8(s);
        let s1 = s_u8(s)->Ok_0.1;
        laid_u32(s1);
        let s2 = s_u32(s1)->Ok_0.1;
        laid_u64(s2);
    }
}

// ---- a walk's names

/// The strings that reading `n` strings from `s` passes over.
pub open spec fn strings_in(n: nat, s: Seq<u8>) -> Seq<Seq<u8>>
    decreases n,
{
    if n == 0 {
        Seq::<Seq<u8>>::empty()
    } else {
        match s_string(s) {
            Ok((first, rest)) => seq![first] + strings_in((n - 1) as nat, rest),
            Err(_) => Seq::<Seq<u8>>::empty(),
        }
    }
}

/// Strings laid out and then `rest` are the strings laid out, with `rest` after them.
proof fn strings_and_then(l: Seq<Seq<u8>>, rest: Seq<u8>)
    ensures
        p_strings(l, rest) == p_strings(l, Seq::<u8>::empty()) + rest,
    decreases l.len(),
{
    reveal(p_string);
    reveal(p16);
    let nothing = Seq::<u8>::empty();
    if l.len() == 0 {
        assert(rest =~= nothing + rest);
    } else {
        strings_and_then(l.drop_first(), rest);
        let tail = p_strings(l.drop_first(), nothing);
        assert(p_string(l[0], tail + rest) =~= p_string(l[0], tail) + rest);
    }
}

/// Strings that can be written, laid out with `rest` after them, are read as that many strings
/// that leave `rest`.
proof fn strings_laid_out_are_read(l: Seq<Seq<u8>>, rest: Seq<u8>)
    requires
        wf_strings(l),
    ensures
        s_strings(l.len(), p_strings(l, rest)) == Ok::<Seq<u8>, Refused>(rest),
    decreases l.len(),
{
    if l.len() > 0 {
        let tail = l.drop_first();
        assert(wf_string(l[0]));
        assert forall|i: int| 0 <= i < tail.len() implies wf_string(#[trigger] tail[i]) by {
            assert(tail[i] == l[i + 1]);
        }
        read_p_string(l[0], p_strings(tail, rest));
        strings_laid_out_are_read(tail, rest);
    }
}

/// The strings that reading passes over, in strings laid out, are those strings in their
/// order.
pub proof fn strings_laid_out_are_the_ones_read(l: Seq<Seq<u8>>, rest: Seq<u8>)
    requires
        wf_strings(l),
    ensures
        strings_in(l.len(), p_strings(l, rest)) == l,
    decreases l.len(),
{
    if l.len() > 0 {
        let tail = l.drop_first();
        assert(wf_string(l[0]));
        assert forall|i: int| 0 <= i < tail.len() implies wf_string(#[trigger] tail[i]) by {
            assert(tail[i] == l[i + 1]);
        }
        read_p_string(l[0], p_strings(tail, rest));
        strings_laid_out_are_the_ones_read(tail, rest);
        assert(seq![l[0]] + tail =~= l);
    } else {
        assert(l =~= Seq::<Seq<u8>>::empty());
    }
}

/// `n` strings that are read were `n` strings that can be written, laid out, with what they
/// leave after them.
proof fn strings_read_were_laid_out(n: nat, s: Seq<u8>)
    ensures
        s_strings(n, s) is Ok ==> ({
            let l = strings_in(n, s);
            let rest = s_strings(n, s)->Ok_0;
            &&& l.len() == n
            &&& wf_strings(l)
            &&& s == p_strings(l, rest)
        }),
    decreases n,
{
    if s_strings(n, s) is Ok && n > 0 {
        let (first, s1) = s_string(s)->Ok_0;
        let l = strings_in(n, s);
        let tail = strings_in((n - 1) as nat, s1);
        strings_read_were_laid_out((n - 1) as nat, s1);
        laid_string(s);
        assert(l[0] == first);
        assert(l.drop_first() =~= tail);
        assert forall|i: int| 0 <= i < l.len() implies wf_string(#[trigger] l[i]) by {
            if i > 0 {
                assert(l[i] == tail[i - 1]);
            }
        }
    }
}

proof fn read_p_names(n: NamesV, rest: Seq<u8>)
    requires
        wf_names(n),
    ensures
        s_names(p_names(n, rest)) == Ok::<(NamesV, Seq<u8>), Refused>((n, rest)),
{
    reveal(p_names);
    let l = choose|l: Seq<Seq<u8>>| names_are(n, l);
    read_p16(n.count, n.bytes + rest);
    strings_and_then(l, rest);
    strings_laid_out_are_read(l, rest);
    let s = n.bytes + rest;
    assert(s.subrange(0, s.len() - rest.len()) =~= n.bytes);
}

proof fn laid_names(s: Seq<u8>)
    ensures
        s_names(s) is Ok ==> wf_names(s_names(s)->Ok_0.0) && s == p_names(
            s_names(s)->Ok_0.0,
            s_names(s)->Ok_0.1,
        ),
{
    reveal(p_names);
    if s_names(s) is Ok {
        laid_u16(s);
        let (count, after) = s_u16(s)->Ok_0;
        let (n, rest) = s_names(s)->Ok_0;
        let l = strings_in(count as nat, after);
        strings_read_were_laid_out(count as nat, after);
        strings_and_then(l, rest);
        let laid = p_strings(l, Seq::<u8>::empty());
        assert(after.subrange(0, after.len() - rest.len()) =~= laid);
        assert(names_are(n, l));
    }
}

proof fn read_p_qids(q: QidsV, rest: Seq<u8>)
    requires
        wf_qids(q),
    ensures
        s_qids(p_qids(q, rest)) == Ok::<(QidsV, Seq<u8>), Refused>((q, rest)),
{
    reveal(p_qids);
    read_p16(q.count, q.bytes + rest);
    let s = q.bytes + rest;
    assert(s.subrange(0, q.bytes.len() as int) =~= q.bytes);
    assert(s.subrange(q.bytes.len() as int, s.len() as int) =~= rest);
}

proof fn laid_qids(s: Seq<u8>)
    ensures
        s_qids(s) is Ok ==> wf_qids(s_qids(s)->Ok_0.0) && s == p_qids(
            s_qids(s)->Ok_0.0,
            s_qids(s)->Ok_0.1,
        ),
{
    reveal(p_qids);
    if s_qids(s) is Ok {
        laid_u16(s);
        let after = s_u16(s)->Ok_0.1;
        assert(after =~= s_qids(s)->Ok_0.0.bytes + s_qids(s)->Ok_0.1);
    }
}

// ---- a message's fields, and the frame

/// The fields of a message that can be written, laid out with `rest` after them, are read as
/// that message, and leave `rest`.
proof fn fields_laid_out_are_read(m: MessageV, rest: Seq<u8>)
    requires
        wf(m),
    ensures
        s_fields(kind_of(m), p_fields(m, rest)) == Ok::<(MessageV, Seq<u8>), Refused>((m, rest)),
{
    hide(s_u8);
    hide(s_u16);
    hide(s_u32);
    hide(s_u64);
    hide(s_string);
    hide(s_data);
    hide(s_qid);
    hide(s_names);
    hide(s_qids);
    match m {
        MessageV::Tversion { msize, version } => {
            read_p32(msize, p_string(version, rest));
            read_p_string(version, rest);
        },
        MessageV::Rversion { msize, version } => {
            read_p32(msize, p_string(version, rest));
            read_p_string(version, rest);
        },
        MessageV::Tauth { afid, uname, aname } => {
            read_p32(afid, p_string(uname, p_string(aname, rest)));
            read_p_string(uname, p_string(aname, rest));
            read_p_string(aname, rest);
        },
        MessageV::Rauth { aqid } => {
            read_p_qid(aqid, rest);
        },
        MessageV::Tattach { fid, afid, uname, aname } => {
            read_p32(fid, p32(afid, p_string(uname, p_string(aname, rest))));
            read_p32(afid, p_string(uname, p_string(aname, rest)));
            read_p_string(uname, p_string(aname, rest));
            read_p_string(aname, rest);
        },
        MessageV::Rattach { qid } => {
            read_p_qid(qid, rest);
        },
        MessageV::Rerror { ename } => {
            read_p_string(ename, rest);
        },
        MessageV::Tflush { oldtag } => {
            read_p16(oldtag, rest);
        },
        MessageV::Twalk { fid, newfid, names } => {
            read_p32(fid, p32(newfid, p_names(names, rest)));
            read_p32(newfid, p_names(names, rest));
            read_p_names(names, rest);
        },
        MessageV::Rwalk { qids } => {
            read_p_qids(qids, rest);
        },
        MessageV::Topen { fid, mode } => {
            read_p32(fid, p8(mode, rest));
            read_p8(mode, rest);
        },
        MessageV::Ropen { qid, iounit } => {
            read_p_qid(qid, p32(iounit, rest));
            read_p32(iounit, rest);
        },
        MessageV::Tcreate { fid, name, perm, mode } => {
            read_p32(fid, p_string(name, p32(perm, p8(mode, rest))));
            read_p_string(name, p32(perm, p8(mode, rest)));
            read_p32(perm, p8(mode, rest));
            read_p8(mode, rest);
        },
        MessageV::Rcreate { qid, iounit } => {
            read_p_qid(qid, p32(iounit, rest));
            read_p32(iounit, rest);
        },
        MessageV::Tread { fid, offset, count } => {
            read_p32(fid, p64(offset, p32(count, rest)));
            read_p64(offset, p32(count, rest));
            read_p32(count, rest);
        },
        MessageV::Rread { data } => {
            read_p_data(data, rest);
        },
        MessageV::Twrite { fid, offset, data } => {
            read_p32(fid, p64(offset, p_data(data, rest)));
            read_p64(offset, p_data(data, rest));
            read_p_data(data, rest);
        },
        MessageV::Rwrite { count } => {
            read_p32(count, rest);
        },
        MessageV::Tclunk { fid } => {
            read_p32(fid, rest);
        },
        MessageV::Tremove { fid } => {
            read_p32(fid, rest);
        },
        MessageV::Tstat { fid } => {
            read_p32(fid, rest);
        },
        MessageV::Rstat { stat } => {
            read_p_string(stat, rest);
        },
        MessageV::Twstat { fid, stat } => {
            read_p32(fid, p_string(stat, rest));
            read_p_string(stat, rest);
        },
        _ => {},
    }
}

/// What was read as a message's fields was that message's, one that can be written, laid out,
/// with what was left after it; and the message is of the type it was read as.
pub open spec fn was_laid_out(kind: u8, read: Result<(MessageV, Seq<u8>), Refused>, s: Seq<u8>) -> bool {
    read is Ok ==> ({
        let (m, rest) = read->Ok_0;
        &&& wf(m)
        &&& kind_of(m) == kind
        &&& s == p_fields(m, rest)
    })
}

proof fn laid_tversion(s: Seq<u8>)
    ensures
        was_laid_out(100, s_tversion(s), s),
{
    hide(s_u32);
    hide(s_string);
    if s_tversion(s) is Ok {
        laid_u32(s);
        let s1 = s_u32(s)->Ok_0.1;
        laid_string(s1);
    }
}

proof fn laid_rversion(s: Seq<u8>)
    ensures
        was_laid_out(101, s_rversion(s), s),
{
    hide(s_u32);
    hide(s_string);
    if s_rversion(s) is Ok {
        laid_u32(s);
        let s1 = s_u32(s)->Ok_0.1;
        laid_string(s1);
    }
}

proof fn laid_tauth(s: Seq<u8>)
    ensures
        was_laid_out(102, s_tauth(s), s),
{
    hide(s_u32);
    hide(s_string);
    if s_tauth(s) is Ok {
        laid_u32(s);
        let s1 = s_u32(s)->Ok_0.1;
        laid_string(s1);
        let s2 = s_string(s1)->Ok_0.1;
        laid_string(s2);
    }
}

proof fn laid_rauth(s: Seq<u8>)
    ensures
        was_laid_out(103, s_rauth(s), s),
{
    hide(s_qid);
    if s_rauth(s) is Ok {
        laid_qid(s);
    }
}

proof fn laid_tattach(s: Seq<u8>)
    ensures
        was_laid_out(104, s_tattach(s), s),
{
    hide(s_u32);
    hide(s_string);
    if s_tattach(s) is Ok {
        laid_u32(s);
        let s1 = s_u32(s)->Ok_0.1;
        laid_u32(s1);
        let s2 = s_u32(s1)->Ok_0.1;
        laid_string(s2);
        let s3 = s_string(s2)->Ok_0.1;
        laid_string(s3);
    }
}

proof fn laid_rattach(s: Seq<u8>)
    ensures
        was_laid_out(105, s_rattach(s), s),
{
    hide(s_qid);
    if s_rattach(s) is Ok {
        laid_qid(s);
    }
}

proof fn laid_rerror(s: Seq<u8>)
    ensures
        was_laid_out(107, s_rerror(s), s),
{
    hide(s_string);
    if s_rerror(s) is Ok {
        laid_string(s);
    }
}

proof fn laid_tflush(s: Seq<u8>)
    ensures
        was_laid_out(108, s_tflush(s), s),
{
    hide(s_u16);
    if s_tflush(s) is Ok {
        laid_u16(s);
    }
}

proof fn laid_twalk(s: Seq<u8>)
    ensures
        was_laid_out(110, s_twalk(s), s),
{
    hide(s_u32);
    hide(s_names);
    if s_twalk(s) is Ok {
        laid_u32(s);
        let s1 = s_u32(s)->Ok_0.1;
        laid_u32(s1);
        let s2 = s_u32(s1)->Ok_0.1;
        laid_names(s2);
    }
}

proof fn laid_rwalk(s: Seq<u8>)
    ensures
        was_laid_out(111, s_rwalk(s), s),
{
    hide(s_qids);
    if s_rwalk(s) is Ok {
        laid_qids(s);
    }
}

proof fn laid_topen(s: Seq<u8>)
    ensures
        was_laid_out(112, s_topen(s), s),
{
    hide(s_u32);
    hide(s_u8);
    if s_topen(s) is Ok {
        laid_u32(s);
        let s1 = s_u32(s)->Ok_0.1;
        laid_u8(s1);
    }
}

proof fn laid_ropen(s: Seq<u8>)
    ensures
        was_laid_out(113, s_ropen(s), s),
{
    hide(s_qid);
    hide(s_u32);
    if s_ropen(s) is Ok {
        laid_qid(s);
        let s1 = s_qid(s)->Ok_0.1;
        laid_u32(s1);
    }
}

proof fn laid_tcreate(s: Seq<u8>)
    ensures
        was_laid_out(114, s_tcreate(s), s),
{
    hide(s_u32);
    hide(s_string);
    hide(s_u8);
    if s_tcreate(s) is Ok {
        laid_u32(s);
        let s1 = s_u32(s)->Ok_0.1;
        laid_string(s1);
        let s2 = s_string(s1)->Ok_0.1;
        laid_u32(s2);
        let s3 = s_u32(s2)->Ok_0.1;
        laid_u8(s3);
    }
}

proof fn laid_rcreate(s: Seq<u8>)
    ensures
        was_laid_out(115, s_rcreate(s), s),
{
    hide(s_qid);
    hide(s_u32);
    if s_rcreate(s) is Ok {
        laid_qid(s);
        let s1 = s_qid(s)->Ok_0.1;
        laid_u32(s1);
    }
}

proof fn laid_tread(s: Seq<u8>)
    ensures
        was_laid_out(116, s_tread(s), s),
{
    hide(s_u32);
    hide(s_u64);
    if s_tread(s) is Ok {
        laid_u32(s);
        let s1 = s_u32(s)->Ok_0.1;
        laid_u64(s1);
        let s2 = s_u64(s1)->Ok_0.1;
        laid_u32(s2);
    }
}

proof fn laid_rread(s: Seq<u8>)
    ensures
        was_laid_out(117, s_rread(s), s),
{
    hide(s_data);
    if s_rread(s) is Ok {
        laid_data(s);
    }
}

proof fn laid_twrite(s: Seq<u8>)
    ensures
        was_laid_out(118, s_twrite(s), s),
{
    hide(s_u32);
    hide(s_u64);
    hide(s_data);
    if s_twrite(s) is Ok {
        laid_u32(s);
        let s1 = s_u32(s)->Ok_0.1;
        laid_u64(s1);
        let s2 = s_u64(s1)->Ok_0.1;
        laid_data(s2);
    }
}

proof fn laid_rwrite(s: Seq<u8>)
    ensures
        was_laid_out(119, s_rwrite(s), s),
{
    hide(s_u32);
    if s_rwrite(s) is Ok {
        laid_u32(s);
    }
}

proof fn laid_tclunk(s: Seq<u8>)
    ensures
        was_laid_out(120, s_tclunk(s), s),
{
    hide(s_u32);
    if s_tclunk(s) is Ok {
        laid_u32(s);
    }
}

proof fn laid_tremove(s: Seq<u8>)
    ensures
        was_laid_out(122, s_tremove(s), s),
{
    hide(s_u32);
    if s_tremove(s) is Ok {
        laid_u32(s);
    }
}

proof fn laid_tstat(s: Seq<u8>)
    ensures
        was_laid_out(124, s_tstat(s), s),
{
    hide(s_u32);
    if s_tstat(s) is Ok {
        laid_u32(s);
    }
}

proof fn laid_rstat(s: Seq<u8>)
    ensures
        was_laid_out(125, s_rstat(s), s),
{
    hide(s_string);
    if s_rstat(s) is Ok {
        laid_string(s);
    }
}

proof fn laid_twstat(s: Seq<u8>)
    ensures
        was_laid_out(126, s_twstat(s), s),
{
    hide(s_u32);
    hide(s_string);
    if s_twstat(s) is Ok {
        laid_u32(s);
        let s1 = s_u32(s)->Ok_0.1;
        laid_string(s1);
    }
}

/// [`was_laid_out`], of every type: each type has its own lemma, so that the prover reads one
/// type's fields at a time.
proof fn fields_read_were_laid_out(kind: u8, s: Seq<u8>)
    ensures
        was_laid_out(kind, s_fields(kind, s), s),
{
    if kind == 100 {
        laid_tversion(s);
    } else if kind == 101 {
        laid_rversion(s);
    } else if kind == 102 {
        laid_tauth(s);
    } else if kind == 103 {
        laid_rauth(s);
    } else if kind == 104 {
        laid_tattach(s);
    } else if kind == 105 {
        laid_rattach(s);
    } else if kind == 107 {
        laid_rerror(s);
    } else if kind == 108 {
        laid_tflush(s);
    } else if kind == 110 {
        laid_twalk(s);
    } else if kind == 111 {
        laid_rwalk(s);
    } else if kind == 112 {
        laid_topen(s);
    } else if kind == 113 {
        laid_ropen(s);
    } else if kind == 114 {
        laid_tcreate(s);
    } else if kind == 115 {
        laid_rcreate(s);
    } else if kind == 116 {
        laid_tread(s);
    } else if kind == 117 {
        laid_rread(s);
    } else if kind == 118 {
        laid_twrite(s);
    } else if kind == 119 {
        laid_rwrite(s);
    } else if kind == 120 {
        laid_tclunk(s);
    } else if kind == 122 {
        laid_tremove(s);
    } else if kind == 124 {
        laid_tstat(s);
    } else if kind == 125 {
        laid_rstat(s);
    } else if kind == 126 {
        laid_twstat(s);
    }
}

/// The frame of a message that can be written, and is no longer than its size field can say,
/// is read as that message with that tag.
pub proof fn a_frame_is_read_as_its_message(tag: u16, m: MessageV)
    requires
        wf(m),
        frame(tag, m).len() <= 0xffff_ffff,
    ensures
        s_read(frame(tag, m)) == Ok::<(u16, MessageV), Refused>((tag, m)),
{
    reveal(p32);
    let fields = p_fields(m, Seq::<u8>::empty());
    let after_size = p8(kind_of(m), p16(tag, fields));
    read_p32((4 + after_size.len()) as u32, after_size);
    read_p8(kind_of(m), p16(tag, fields));
    read_p16(tag, fields);
    fields_laid_out_are_read(m, Seq::<u8>::empty());
}

/// What is read from a frame is a message that can be written, and the frame is that
/// message's with that tag: so a frame that is no message's is refused.
pub proof fn what_is_read_is_the_frame_s_message(f: Seq<u8>)
    ensures
        s_read(f) is Ok ==> ({
            let (tag, m) = s_read(f)->Ok_0;
            wf(m) && f.len() <= 0xffff_ffff && f == frame(tag, m)
        }),
{
    reveal(p32);
    if s_read(f) is Ok {
        laid_u32(f);
        let (size, f1) = s_u32(f)->Ok_0;
        laid_u8(f1);
        let (kind, f2) = s_u8(f1)->Ok_0;
        laid_u16(f2);
        let (tag, s) = s_u16(f2)->Ok_0;
        fields_read_were_laid_out(kind, s);
        let (m, rest) = s_fields(kind, s)->Ok_0;
        assert(rest =~= Seq::<u8>::empty());
    }
}

} // verus!
