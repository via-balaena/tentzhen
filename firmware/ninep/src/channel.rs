//! The two ends of a channel between a client and a server, each a partition: two pages
//! ([`crate::page`]), the client's, which it writes its requests to and the server reads, and
//! the server's, which it writes its replies to and the client reads. One request is out at a
//! time. Neither end waits in the kernel: each looks at the other's page when it runs
//! (`docs/riscv-computer.md`, step 4).

use crate::page::{self, Nothing, Words};
use crate::serve::{Session, Sink};
use crate::{Message, NOTAG};

/// Why a call has no reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failed {
    /// The request is longer than the caller's buffer or its page carries, and was not sent;
    /// or the reply is longer than the buffer given for it, and the request was answered.
    Long,
    /// The wait said to stop before a reply came: this call's, or that of a call before it
    /// that stopped so. The request that was sent stays in the page, and the server may yet
    /// do what it asks.
    NoReply,
    /// What came is no message.
    NotAMessage,
    /// What came is a request, is under another tag, or is neither the request's own reply
    /// nor an error.
    NotTheReply,
}

/// The client's end: `to` is its own page, `from` the server's, and `wait` is called each time
/// no reply has come yet, and says whether to look again.
pub struct Caller<'b, T, F, W> {
    to: T,
    from: F,
    wait: W,
    /// Where a request is written before it is sent.
    frame: &'b mut [u8],
    /// The count of the server's page when the last reply was taken.
    last: u32,
    tag: u16,
    /// A request is in the page whose reply has not come.
    owed: bool,
}

impl<'b, T: Words, F: Words, W: FnMut() -> bool> Caller<'b, T, F, W> {
    /// A caller on two pages in which nothing has been sent yet.
    pub fn new(to: T, from: F, wait: W, frame: &'b mut [u8]) -> Self {
        Self {
            to,
            from,
            wait,
            frame,
            last: 0,
            tag: 0,
            owed: false,
        }
    }

    /// Sends `request`, under a tag the call before didn't have, and waits for its reply,
    /// which is read out of `reply`: the request's own kind of reply, or an error. A version
    /// goes under [`NOTAG`], as the manual has it.
    ///
    /// If a call before this one stopped with no reply, or had no room for it, its reply is
    /// waited for first, and passed over: until it comes nothing is sent, so a server that has
    /// not looked yet finds that request still there, and no reply is taken for another call's.
    /// A version's has no tag to tell it by. A server that never answers one is never sent
    /// another.
    pub fn call<'a>(
        &mut self,
        request: &Message,
        reply: &'a mut [u8],
    ) -> Result<Message<'a>, Failed> {
        let tag = match request {
            Message::Tversion { .. } => NOTAG,
            _ => {
                self.tag = if self.tag >= NOTAG - 1 {
                    1
                } else {
                    self.tag + 1
                };
                self.tag
            }
        };
        let len = request.write(tag, self.frame).map_err(|_| Failed::Long)?;
        while self.owed {
            if let Some(count) = page::sent(&self.from, self.last) {
                self.last = count;
                self.owed = false;
            } else if !(self.wait)() {
                return Err(Failed::NoReply);
            }
        }
        let frame = self.frame.get(..len).ok_or(Failed::Long)?;
        page::send(&mut self.to, frame).map_err(|_| Failed::Long)?;
        self.owed = true;
        let len = loop {
            match page::take(&self.from, self.last, reply) {
                Ok((count, frame)) => {
                    self.last = count;
                    self.owed = false;
                    break frame.len();
                }
                // The next call passes it over.
                Err(Nothing::Long) => return Err(Failed::Long),
                Err(Nothing::Old | Nothing::HalfWritten | Nothing::Changed) => {
                    if !(self.wait)() {
                        return Err(Failed::NoReply);
                    }
                }
            }
        };
        let frame = reply.get(..len).ok_or(Failed::Long)?;
        let (got, message) = Message::read(frame).map_err(|_| Failed::NotAMessage)?;
        let own = message.kind() == request.kind().wrapping_add(1);
        let answers = own || matches!(message, Message::Rerror { .. });
        if got != tag || message.is_request() || !answers {
            return Err(Failed::NotTheReply);
        }
        Ok(message)
    }
}

/// What a look at a client's page came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// No request has come since the last: the page is as it was, or a write to it is under
    /// way, or what it holds is longer than a request may be.
    Nothing,
    /// A request came, and its reply is in the server's page.
    Answered,
    /// What came has no reply: it is shorter than a header, or its reply is longer than the
    /// server's page carries.
    Unanswered,
}

/// The server's end of one client's channel: the client's session, and the count of the
/// client's page when its last request was taken.
pub struct Listener<'a, const FIDS: usize> {
    session: Session<'a, FIDS>,
    last: u32,
}

impl<'a, const FIDS: usize> Listener<'a, FIDS> {
    /// A listener on two pages in which nothing has been sent yet.
    pub fn new(session: Session<'a, FIDS>) -> Self {
        Self { session, last: 0 }
    }

    /// The client's session.
    pub fn session(&self) -> &Session<'a, FIDS> {
        &self.session
    }

    /// Looks at the client's page, `from`, once: a request that has come since the last is
    /// copied out into `request`, answered ([`Session::handle`]) in `reply`, and the reply
    /// sent in the server's page, `to`. Each request is answered once.
    pub fn poll(
        &mut self,
        sink: &mut impl Sink,
        from: &impl Words,
        to: &mut impl Words,
        request: &mut [u8],
        reply: &mut [u8],
    ) -> Heard {
        let Ok((count, frame)) = page::take(from, self.last, request) else {
            return Heard::Nothing;
        };
        self.last = count;
        let sent = self
            .session
            .handle(sink, frame, reply)
            .and_then(|len| reply.get(..len))
            .map(|reply| page::send(to, reply));
        match sent {
            Some(Ok(_)) => Heard::Answered,
            Some(Err(page::Long)) | None => Heard::Unanswered,
        }
    }
}

#[cfg(test)]
mod tests {
    extern crate std;

    use super::*;
    use crate::serve::{File, Holds, OWRITE, said};
    use crate::{NOFID, Names, Qid, Qids};
    use core::cell::{Cell, RefCell};
    use std::vec::Vec;

    const WORDS: usize = 1024;
    const ROOM: usize = page::room(WORDS);
    const FILES: &[File] = &[File {
        name: b"cons",
        path: 1,
        holds: Holds::Writes,
    }];
    const CONS: Qid = Qid {
        kind: 0x40,
        version: 0,
        path: 1,
    };

    /// A wait that does `look` and then gives up after a million looks: a call that gets no
    /// reply fails its test, and doesn't spin for ever.
    fn patient(mut look: impl FnMut()) -> impl FnMut() -> bool {
        let mut left = 1_000_000u32;
        move || {
            look();
            left = left.saturating_sub(1);
            left > 0
        }
    }

    fn fresh() -> Vec<Cell<u32>> {
        (0..WORDS).map(|_| Cell::new(0)).collect()
    }

    /// The frame in a page, and its tag.
    fn in_page(page: &[Cell<u32>]) -> (u16, Vec<u8>) {
        let mut out = [0; ROOM];
        let (_, frame) = page::take(&page, 1, &mut out).unwrap();
        (u16::from_le_bytes([frame[5], frame[6]]), frame.to_vec())
    }

    #[derive(Default)]
    struct Taken(Vec<u8>);

    impl Sink for Taken {
        fn write(&mut self, _: usize, data: &[u8]) -> Result<usize, &'static [u8]> {
            self.0.extend_from_slice(data);
            Ok(data.len())
        }
    }

    /// A server that looks at the client's page each time the client waits.
    struct Wired {
        listener: Listener<'static, 4>,
        taken: Taken,
        heard: Vec<Heard>,
    }

    impl Wired {
        fn new() -> RefCell<Self> {
            RefCell::new(Self {
                listener: Listener::new(Session::new(FILES, ROOM as u32).unwrap()),
                taken: Taken::default(),
                heard: Vec::new(),
            })
        }

        fn poll(&mut self, from: &[Cell<u32>], mut to: &[Cell<u32>]) -> Heard {
            let (mut request, mut reply) = ([0; ROOM], [0; ROOM]);
            let heard =
                self.listener
                    .poll(&mut self.taken, &from, &mut to, &mut request, &mut reply);
            self.heard.push(heard);
            heard
        }
    }

    /// A client's calls are answered by a server that looks at its page: each request once,
    /// each reply its request's own, a version under no tag and each other call under a tag
    /// the one before didn't have. What the client writes to a file reaches the server's
    /// partition.
    #[test]
    fn a_client_s_calls_are_answered_through_the_two_pages() {
        let (requests, replies) = (fresh(), fresh());
        let wired = Wired::new();
        // The server looks twice for each time the client waits: the second finds nothing.
        let wait = patient(|| {
            let mut wired = wired.borrow_mut();
            wired.poll(&requests, &replies);
            wired.poll(&requests, &replies);
        });
        let mut frame = [0; ROOM];
        let mut caller = Caller::new(&requests[..], &replies[..], wait, &mut frame);
        let mut reply = [0; ROOM];
        let version = Message::Tversion {
            msize: 8192,
            version: b"9P2000",
        };
        assert_eq!(
            caller.call(&version, &mut reply),
            Ok(Message::Rversion {
                msize: ROOM as u32,
                version: b"9P2000"
            })
        );
        assert_eq!(in_page(&requests).0, NOTAG);
        assert_eq!(in_page(&replies).0, NOTAG);
        let attach = Message::Tattach {
            fid: 0,
            afid: NOFID,
            uname: b"b",
            aname: b"",
        };
        let root = Qid {
            kind: 0x80,
            version: 0,
            path: 0,
        };
        assert_eq!(
            caller.call(&attach, &mut reply),
            Ok(Message::Rattach { qid: root })
        );
        assert_eq!((in_page(&requests).0, in_page(&replies).0), (1, 1));
        let mut names = [0; 16];
        let walk = Message::Twalk {
            fid: 0,
            newfid: 1,
            names: Names::pack(&[b"cons"], &mut names).unwrap(),
        };
        let mut qids = [0; 13];
        let qids = Qids::pack(&[CONS], &mut qids).unwrap();
        assert_eq!(caller.call(&walk, &mut reply), Ok(Message::Rwalk { qids }));
        assert_eq!((in_page(&requests).0, in_page(&replies).0), (2, 2));
        let open = Message::Topen {
            fid: 1,
            mode: OWRITE,
        };
        assert_eq!(
            caller.call(&open, &mut reply),
            Ok(Message::Ropen {
                qid: CONS,
                iounit: 0
            })
        );
        for (index, data) in [&b"one\n"[..], b"two\n", b""].into_iter().enumerate() {
            let write = Message::Twrite {
                fid: 1,
                offset: 0,
                data,
            };
            let count = data.len() as u32;
            assert_eq!(
                caller.call(&write, &mut reply),
                Ok(Message::Rwrite { count })
            );
            assert_eq!(in_page(&replies).0, 4 + index as u16);
        }
        // An error is a reply too.
        let unknown = Message::Tclunk { fid: 9 };
        assert_eq!(
            caller.call(&unknown, &mut reply),
            Ok(Message::Rerror {
                ename: said::UNKNOWN_FID
            })
        );
        let wired = wired.borrow();
        assert_eq!(wired.taken.0, b"one\ntwo\n");
        // Eight calls, each answered once, at the client's first wait.
        let once = [Heard::Answered, Heard::Nothing];
        assert_eq!(wired.heard, [once; 8].concat());
        assert_eq!(wired.listener.session().msize(), ROOM as u32);
    }

    /// A call goes on waiting while its server doesn't look, and while a reply is under way,
    /// and then has its reply, which is taken once.
    #[test]
    fn a_call_waits_for_a_server_that_is_slow_to_look() {
        for slow in 0..5 {
            let (requests, replies) = (fresh(), fresh());
            let wired = Wired::new();
            let waits = Cell::new(0);
            let wait = patient(|| {
                let count = replies[0].get();
                if waits.get() == slow {
                    // The reply is written, but for its last word.
                    let heard = wired.borrow_mut().poll(&requests, &replies);
                    assert_eq!(heard, Heard::Answered);
                    replies[0].set(count + 1);
                } else if waits.get() > slow {
                    replies[0].set(count + 1);
                }
                waits.set(waits.get() + 1);
            });
            let mut frame = [0; ROOM];
            let mut caller = Caller::new(&requests[..], &replies[..], wait, &mut frame);
            let mut reply = [0; ROOM];
            for call in 1..=4 {
                waits.set(0);
                let flush = Message::Tflush { oldtag: 0 };
                assert_eq!(caller.call(&flush, &mut reply), Ok(Message::Rflush));
                assert_eq!(in_page(&replies).0, call);
                assert_eq!(waits.get(), slow + 2, "the reply is taken when it is whole");
            }
            assert_eq!(wired.borrow().heard, [Heard::Answered; 4]);
        }
    }

    /// The tag after 0xfffe is 1: no call but a version's goes under 0xffff.
    #[test]
    fn a_call_s_tag_is_never_a_version_s() {
        let (requests, replies) = (fresh(), fresh());
        let wired = Wired::new();
        let wait = patient(|| {
            wired.borrow_mut().poll(&requests, &replies);
        });
        let mut frame = [0; ROOM];
        let mut caller = Caller::new(&requests[..], &replies[..], wait, &mut frame);
        let mut reply = [0; ROOM];
        let flush = Message::Tflush { oldtag: 0 };
        let mut tags = Vec::new();
        for call in 0..0x1_0003 {
            assert_eq!(caller.call(&flush, &mut reply), Ok(Message::Rflush));
            if !(3..0xfffd).contains(&call) {
                tags.push(in_page(&requests).0);
            }
        }
        assert_eq!(tags, [1, 2, 3, 0xfffe, 1, 2, 3, 4, 5]);
    }

    /// What comes back is the call's reply only if it is a message, a reply, under the call's
    /// tag, and the request's own kind or an error.
    #[test]
    fn what_is_not_the_call_s_reply_is_refused() {
        let cases: [(Message, u16, Result<Message, Failed>); 7] = [
            (Message::Rclunk, 1, Ok(Message::Rclunk)),
            (
                Message::Rerror { ename: b"no" },
                1,
                Ok(Message::Rerror { ename: b"no" }),
            ),
            (Message::Rclunk, 2, Err(Failed::NotTheReply)),
            (Message::Rclunk, NOTAG, Err(Failed::NotTheReply)),
            (Message::Rflush, 1, Err(Failed::NotTheReply)),
            (Message::Rremove, 1, Err(Failed::NotTheReply)),
            (Message::Tclunk { fid: 1 }, 1, Err(Failed::NotTheReply)),
        ];
        for (answer, tag, expected) in cases {
            let (requests, replies) = (fresh(), fresh());
            let wait = patient(|| {
                let mut frame = [0; 64];
                let len = answer.write(tag, &mut frame).unwrap();
                page::send(&mut &replies[..], &frame[..len]).unwrap();
            });
            let mut frame = [0; ROOM];
            let mut caller = Caller::new(&requests[..], &replies[..], wait, &mut frame);
            let mut reply = [0; ROOM];
            let got = caller.call(&Message::Tclunk { fid: 1 }, &mut reply);
            assert_eq!(got, expected, "{answer:?} {tag}");
        }
        // What answers a call that was given no request is not its reply, though its type is
        // the next after: a remove's request comes after a clunk's reply.
        let (requests, replies) = (fresh(), fresh());
        let wait = patient(|| {
            let mut frame = [0; 64];
            let len = Message::Tremove { fid: 1 }.write(1, &mut frame).unwrap();
            page::send(&mut &replies[..], &frame[..len]).unwrap();
        });
        let mut frame = [0; ROOM];
        let mut caller = Caller::new(&requests[..], &replies[..], wait, &mut frame);
        let mut reply = [0; ROOM];
        assert_eq!(
            caller.call(&Message::Rclunk, &mut reply),
            Err(Failed::NotTheReply)
        );
        // Bytes that are no message, and a reply longer than the room given for it.
        let (requests, replies) = (fresh(), fresh());
        let wait = patient(|| {
            page::send(&mut &replies[..], &[7, 0, 0, 0, 99, 1, 0]).unwrap();
        });
        let mut frame = [0; ROOM];
        let mut caller = Caller::new(&requests[..], &replies[..], wait, &mut frame);
        let mut reply = [0; ROOM];
        let clunk = Message::Tclunk { fid: 1 };
        assert_eq!(caller.call(&clunk, &mut reply), Err(Failed::NotAMessage));
        assert_eq!(
            caller.call(&clunk, &mut reply[..6]),
            Err(Failed::Long),
            "the seven bytes sent at the next wait have no room"
        );
    }

    /// A call whose wait says to stop has no reply, and its request is in the page; one too
    /// long for the caller's buffer or its page is not sent.
    #[test]
    fn a_call_stops_when_its_wait_says_so_and_a_long_request_is_not_sent() {
        let (requests, replies) = (fresh(), fresh());
        let waits = Cell::new(0);
        let wait = || {
            waits.set(waits.get() + 1);
            waits.get() < 5
        };
        let mut frame = [0; ROOM];
        let mut caller = Caller::new(&requests[..], &replies[..], wait, &mut frame);
        let mut reply = [0; ROOM];
        let clunk = Message::Tclunk { fid: 1 };
        assert_eq!(caller.call(&clunk, &mut reply), Err(Failed::NoReply));
        assert_eq!(waits.get(), 5);
        assert_eq!(
            in_page(&requests),
            (1, [11, 0, 0, 0, 120, 1, 0, 1, 0, 0, 0].to_vec())
        );
        // Too long for the buffer; then, with a buffer for it, too long for the page.
        let before: Vec<u32> = requests.iter().map(Cell::get).collect();
        let data = [0; ROOM];
        let long = |data| Message::Twrite {
            fid: 1,
            offset: 0,
            data,
        };
        let mut small = [0; 64];
        let mut caller = Caller::new(&requests[..], &replies[..], || false, &mut small);
        assert_eq!(
            caller.call(&long(&data[..42]), &mut reply),
            Err(Failed::Long)
        );
        let mut big = [0; 2 * ROOM];
        let mut caller = Caller::new(&requests[..], &replies[..], || false, &mut big);
        assert_eq!(
            caller.call(&long(&data[..ROOM - 22]), &mut reply),
            Err(Failed::Long)
        );
        let after: Vec<u32> = requests.iter().map(Cell::get).collect();
        assert_eq!(after, before);
        assert_eq!(
            caller.call(&long(&data[..ROOM - 23]), &mut reply),
            Err(Failed::NoReply)
        );
        assert_eq!(in_page(&requests).1.len(), ROOM);
    }

    /// A call that stops with no reply is done with before the next is sent: its request is
    /// answered, once, whenever the server looks, and that reply is passed over, so the next
    /// call's reply is its own. It is held of a write, whose bytes reach the server though its
    /// call had no reply, and of a version, whose reply has no tag to tell it by: a later
    /// version is answered with the size it asked. The server looks between the two calls, or
    /// only while the second waits, or had the first's reply half written when the second
    /// began.
    #[test]
    fn a_call_that_stopped_is_done_with_before_the_next_is_sent() {
        #[derive(Clone, Copy, Debug, PartialEq)]
        enum Looks {
            Between,
            Waiting,
            HalfWritten,
        }
        let version = |msize| Message::Tversion {
            msize,
            version: b"9P2000",
        };
        let agreed = |msize| {
            Ok(Message::Rversion {
                msize,
                version: b"9P2000",
            })
        };
        let write = |fid, data| Message::Twrite {
            fid,
            offset: 0,
            data,
        };
        for looks in [Looks::Between, Looks::Waiting, Looks::HalfWritten] {
            let (requests, replies) = (fresh(), fresh());
            let wired = Wired::new();
            let away = Cell::new(false);
            let whole = Cell::new(None);
            let mut look = patient(|| {
                // The server ends the write it was stopped in, and then looks.
                if let Some(even) = whole.take() {
                    replies[0].set(even);
                } else if !away.get() {
                    wired.borrow_mut().poll(&requests, &replies);
                }
            });
            // The wait says to stop at once while the server is away.
            let wait = || look() && !away.get();
            let stopped = |call: &mut dyn FnMut() -> Failed| {
                away.set(true);
                assert_eq!(call(), Failed::NoReply, "{looks:?}");
                let before: Vec<u32> = requests.iter().map(Cell::get).collect();
                // Nor is another sent while the first's reply has not come.
                assert_eq!(call(), Failed::NoReply, "{looks:?}");
                assert_eq!(
                    requests.iter().map(Cell::get).collect::<Vec<_>>(),
                    before,
                    "{looks:?}"
                );
                if looks != Looks::Waiting {
                    let heard = wired.borrow_mut().poll(&requests, &replies);
                    assert_eq!(heard, Heard::Answered);
                }
                if looks == Looks::HalfWritten {
                    whole.set(Some(replies[0].get()));
                    replies[0].set(replies[0].get() - 1);
                }
                away.set(false);
            };
            let mut frame = [0; ROOM];
            let mut caller = Caller::new(&requests[..], &replies[..], wait, &mut frame);
            let mut reply = [0; ROOM];
            stopped(&mut || caller.call(&version(300), &mut reply).unwrap_err());
            assert_eq!(caller.call(&version(500), &mut reply), agreed(500));
            let attach = Message::Tattach {
                fid: 0,
                afid: NOFID,
                uname: b"b",
                aname: b"",
            };
            let own = |got: Result<Message, Failed>, asked: u8| got.unwrap().kind() == asked + 1;
            assert!(own(caller.call(&attach, &mut reply), attach.kind()));
            let mut names = [0; 16];
            let walk = Message::Twalk {
                fid: 0,
                newfid: 1,
                names: Names::pack(&[b"cons"], &mut names).unwrap(),
            };
            assert!(own(caller.call(&walk, &mut reply), walk.kind()));
            let open = Message::Topen {
                fid: 1,
                mode: OWRITE,
            };
            assert!(own(caller.call(&open, &mut reply), open.kind()));
            stopped(&mut || caller.call(&write(1, b"one"), &mut reply).unwrap_err());
            assert_eq!(
                caller.call(&write(1, b"four"), &mut reply),
                Ok(Message::Rwrite { count: 4 }),
                "{looks:?}"
            );
            // The first write was done, once, and before the second.
            assert_eq!(wired.borrow().taken.0, b"onefour", "{looks:?}");
            // A reply with no room to be taken is passed over too.
            assert_eq!(
                caller.call(&write(9, b""), &mut reply[..8]),
                Err(Failed::Long)
            );
            assert_eq!(
                caller.call(&write(1, b"!"), &mut reply),
                Ok(Message::Rwrite { count: 1 }),
                "{looks:?}"
            );
            assert_eq!(wired.borrow().taken.0, b"onefour!");
            let heard = &wired.borrow().heard;
            assert!(heard.iter().all(|&heard| heard == Heard::Answered));
            assert_eq!(heard.len(), 9, "{looks:?}");
        }
    }

    /// A server answers nothing when the client's page holds no whole request: a write under
    /// way, a length no page carries, or one longer than a request may be. What is shorter
    /// than a header is taken, once, and has no reply.
    #[test]
    fn a_page_with_no_whole_request_is_not_answered() {
        let (requests, replies) = (fresh(), fresh());
        let mut wired = Wired::new().into_inner();
        let untouched = |replies: &[Cell<u32>]| replies.iter().all(|word| word.get() == 0);
        assert_eq!(wired.poll(&requests, &replies), Heard::Nothing);
        // An odd count; a length past the page's room; and then a header's worth of nothing.
        for (count, length) in [(1, 11), (3, 7), (2, ROOM as u32 + 1), (2, u32::MAX)] {
            requests[0].set(count);
            requests[1].set(length);
            assert_eq!(wired.poll(&requests, &replies), Heard::Nothing);
            assert!(untouched(&replies));
        }
        for length in 0..7 {
            requests[0].set(4 + 2 * length);
            requests[1].set(length);
            assert_eq!(wired.poll(&requests, &replies), Heard::Unanswered);
            assert_eq!(wired.poll(&requests, &replies), Heard::Nothing);
            assert!(untouched(&replies));
        }
        // Seven bytes are a header, and are answered: with an error, since they are no message.
        requests[0].set(100);
        requests[1].set(7);
        requests[3].set(0x0012_3400);
        assert_eq!(wired.poll(&requests, &replies), Heard::Answered);
        let (tag, frame) = in_page(&replies);
        assert_eq!(tag, 0x1234);
        assert_eq!(
            Message::read(&frame),
            Ok((
                0x1234,
                Message::Rerror {
                    ename: said::NOT_A_MESSAGE
                }
            ))
        );
        // A request with no room to be copied out is not taken.
        let (mut request, mut reply) = ([0; 6], [0; ROOM]);
        requests[0].set(102);
        let mut to = &replies[..];
        let heard = wired.listener.poll(
            &mut wired.taken,
            &&requests[..],
            &mut to,
            &mut request,
            &mut reply,
        );
        assert_eq!(heard, Heard::Nothing);
        // A reply with no room in the server's page is not sent.
        let small = fresh();
        let mut to = &small[..4];
        let (mut request, mut reply) = ([0; ROOM], [0; ROOM]);
        let heard = wired.listener.poll(
            &mut wired.taken,
            &&requests[..],
            &mut to,
            &mut request,
            &mut reply,
        );
        assert_eq!(heard, Heard::Unanswered);
        assert!(untouched(&small));
    }
}
