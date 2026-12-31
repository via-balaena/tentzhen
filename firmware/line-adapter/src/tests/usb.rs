//! A computer that finds the adapter, played: it asks what a computer asks a device that was just
//! plugged in, by USB 2.0's chapter 9 and the CDC class's requests, and the adapter's own ports
//! answer over a pretend bus. That a Mac asks the same is `unknown` until one has.

use super::*;
use crate::ports::{MAKER, PRODUCT, Ports};
use std::sync::{Arc, Mutex};
use usb_device::{
    UsbDirection, UsbError,
    bus::{PollResult, UsbBus, UsbBusAllocator},
    endpoint::{EndpointAddress, EndpointType},
};

/// The packets that wait on each endpoint, and what the chip was told.
#[derive(Default)]
struct Wires {
    /// For the computer, by endpoint, and how large each may be.
    to_computer: [Option<Vec<u8>>; 16],
    to_device: [Option<Vec<u8>>; 16],
    most: [[usize; 2]; 16],
    setup: bool,
    taken: u16,
    reset: bool,
    refused: bool,
    address: u8,
}

#[derive(Clone, Default)]
struct Bus(Arc<Mutex<Wires>>);

impl UsbBus for Bus {
    fn alloc_ep(
        &mut self,
        direction: UsbDirection,
        address: Option<EndpointAddress>,
        _: EndpointType,
        most: u16,
        _: u8,
    ) -> usb_device::Result<EndpointAddress> {
        let mut wires = self.0.lock().unwrap();
        let way = usize::from(direction == UsbDirection::In);
        let at = match address {
            Some(address) => address.index(),
            None => (1..16)
                .find(|&at| wires.most[at][way] == 0)
                .ok_or(UsbError::EndpointOverflow)?,
        };
        wires.most[at][way] = most.into();
        Ok(EndpointAddress::from_parts(at, direction))
    }

    fn enable(&mut self) {}
    fn reset(&self) {}
    fn suspend(&self) {}
    fn resume(&self) {}

    fn set_device_address(&self, address: u8) {
        self.0.lock().unwrap().address = address;
    }

    fn write(&self, at: EndpointAddress, bytes: &[u8]) -> usb_device::Result<usize> {
        let mut wires = self.0.lock().unwrap();
        if bytes.len() > wires.most[at.index()][1] {
            return Err(UsbError::BufferOverflow);
        }
        match &mut wires.to_computer[at.index()] {
            Some(_) => Err(UsbError::WouldBlock),
            none => {
                *none = Some(bytes.to_vec());
                Ok(bytes.len())
            }
        }
    }

    fn read(&self, at: EndpointAddress, into: &mut [u8]) -> usb_device::Result<usize> {
        let mut wires = self.0.lock().unwrap();
        let packet = wires.to_device[at.index()]
            .take()
            .ok_or(UsbError::WouldBlock)?;
        if at.index() == 0 {
            wires.setup = false;
        }
        into.get_mut(..packet.len())
            .ok_or(UsbError::BufferOverflow)?
            .copy_from_slice(&packet);
        Ok(packet.len())
    }

    fn set_stalled(&self, at: EndpointAddress, stalled: bool) {
        self.0.lock().unwrap().refused |= stalled && at.index() == 0;
    }

    fn is_stalled(&self, _: EndpointAddress) -> bool {
        false
    }

    fn poll(&self) -> PollResult {
        let mut wires = self.0.lock().unwrap();
        if std::mem::take(&mut wires.reset) {
            return PollResult::Reset;
        }
        let waits = |at: &usize| wires.to_device[*at].is_some();
        let ep_out = (0..16).filter(waits).fold(0, |all, at| all | 1 << at);
        let ep_setup = u16::from(wires.setup);
        let ep_in_complete = std::mem::take(&mut wires.taken);
        match ep_out | ep_in_complete {
            0 => PollResult::None,
            _ => PollResult::Data {
                ep_out: ep_out & !ep_setup,
                ep_in_complete,
                ep_setup,
            },
        }
    }
}

/// The computer's side.
struct Host<'a> {
    bus: Bus,
    ports: Ports<'a, Bus>,
}

impl Host<'_> {
    /// Takes the packet that waits on an endpoint, if one does.
    fn takes(&mut self, at: usize) -> Option<Vec<u8>> {
        let packet = {
            let mut wires = self.bus.0.lock().unwrap();
            let packet = wires.to_computer[at].take()?;
            wires.taken |= 1 << at;
            packet
        };
        self.ports.poll();
        Some(packet)
    }

    /// Asks the device for up to `length` bytes, or tells it something with none; nothing if it
    /// refuses.
    fn asks(&mut self, kind: u8, what: u8, value: u16, index: u16, length: u16) -> Option<Vec<u8>> {
        let mut setup = vec![kind, what];
        for word in [value, index, length] {
            setup.extend(word.to_le_bytes());
        }
        {
            let mut wires = self.bus.0.lock().unwrap();
            (wires.to_device[0], wires.setup, wires.refused) = (Some(setup), true, false);
        }
        self.ports.poll();
        let mut answer = Vec::new();
        // A packet that isn't full is the last, and so is the one that ends what was asked for.
        while let Some(packet) = self.takes(0) {
            answer.extend(&packet);
            if packet.len() < 64 || answer.len() >= length.into() {
                break;
            }
        }
        if length > 0 {
            self.bus.0.lock().unwrap().to_device[0] = Some(Vec::new());
            self.ports.poll();
        }
        (!self.bus.0.lock().unwrap().refused).then_some(answer)
    }

    fn describes(&mut self, kind: u16, index: u16, length: u16) -> Vec<u8> {
        let language = if kind == 3 && index > 0 { 0x0409 } else { 0 };
        let answer = self.asks(0x80, 6, kind << 8 | index, language, length);
        answer.unwrap_or_else(|| panic!("it doesn't describe its {kind} {index}"))
    }

    fn text(&mut self, index: u8) -> String {
        let said = self.describes(3, index.into(), 255);
        assert_eq!((said[0] as usize, said[1]), (said.len(), 3));
        let letters: Vec<u16> = said[2..]
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16(&letters).unwrap()
    }
}

/// It is found, and as what it is: a device of the shared number with its maker's domain, and two
/// serial ports, each two interfaces with a way in and a way out. The whole description is as long
/// as it says. Each port is open once a program there says so, and not the other. Bytes go both
/// ways on each, no packet is full, and nothing is taken for the computer while a packet waits.
#[test]
fn a_computer_finds_two_serial_ports() {
    let bus = Bus::default();
    let all = UsbBusAllocator::new(bus.clone());
    let ports = Ports::new(&all).unwrap();
    let mut host = Host { bus, ports };
    host.ports.poll();
    host.bus.0.lock().unwrap().reset = true;
    host.ports.poll();

    let device = host.describes(1, 0, 64);
    assert_eq!(device.len(), 18);
    // Its interfaces belong together in twos, and it says which.
    assert_eq!(device[4..7], [0xef, 2, 1]);
    assert_eq!(device[8..12], [0xc0, 0x16, 0xe1, 0x05]);
    host.asks(0x00, 5, 9, 0, 0).expect("it takes its address");
    assert_eq!(host.bus.0.lock().unwrap().address, 9);
    assert_eq!(host.text(device[14]), MAKER);
    assert_eq!(host.text(device[15]), PRODUCT);

    let head = host.describes(2, 0, 9);
    let length = u16::from_le_bytes([head[2], head[3]]);
    let whole = host.describes(2, 0, length);
    assert_eq!((whole.len(), head[4]), (length.into(), 4));
    let mut parts = Vec::new();
    let mut left = &whole[..];
    while !left.is_empty() {
        let (part, rest) = left.split_at(left[0].into());
        parts.push(part);
        left = rest;
    }
    // Interface, its number and its class: a serial port's words, then its bytes.
    let interfaces: Vec<_> = parts
        .iter()
        .filter(|p| p[1] == 4)
        .map(|p| (p[2], p[5]))
        .collect();
    assert_eq!(interfaces, [(0, 2), (1, 10), (2, 2), (3, 10)]);
    // The endpoints that carry bytes, in the order of the ports.
    let bulk: Vec<u8> = parts
        .iter()
        .filter(|p| p[1] == 5 && p[3] == 2)
        .map(|p| p[2])
        .collect();
    let [line_in, line_out, words_in, words_out] = bulk[..] else {
        panic!("{bulk:x?}");
    };
    assert!(line_in & words_in & 0x80 != 0 && (line_out | words_out) & 0x80 == 0);

    host.asks(0x00, 9, 1, 0, 0).expect("it is configured");
    let open = |host: &Host| (host.ports.line.open(), host.ports.words.open());
    assert_eq!(open(&host), (false, false));
    host.asks(0x21, 0x22, 3, 0, 0).expect("the line is opened");
    assert_eq!(open(&host), (true, false));
    host.asks(0x21, 0x22, 3, 2, 0)
        .expect("the words are opened");
    host.asks(0x21, 0x22, 0, 0, 0).expect("the line is closed");
    assert_eq!(open(&host), (false, true));

    let bytes: Vec<u8> = (0..64).collect();
    for (port, out, into) in [(0, line_out, line_in), (1, words_out, words_in)] {
        let at = usize::from(into & 0x7f);
        host.bus.0.lock().unwrap().to_device[usize::from(out)] = Some(bytes.clone());
        host.ports.poll();
        let one = |host: &mut Host, give: &[u8]| {
            let port = [&mut host.ports.line, &mut host.ports.words]
                .into_iter()
                .nth(port)
                .unwrap();
            port.give(give)
        };
        let mut came = [0; PIECE];
        let count = match port {
            0 => host.ports.line.take(&mut came),
            _ => host.ports.words.take(&mut came),
        };
        assert_eq!((count, &came[..]), (64, &bytes[..]));
        assert_eq!(one(&mut host, &[]), 0);
        assert_eq!(one(&mut host, &bytes), 63);
        assert_eq!(one(&mut host, &bytes[63..]), 0);
        assert_eq!(host.takes(at).unwrap(), bytes[..63]);
        assert_eq!(one(&mut host, &bytes[63..]), 1);
        assert_eq!(host.takes(at).unwrap(), bytes[63..]);
    }
}
