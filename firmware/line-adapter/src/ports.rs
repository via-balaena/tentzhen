//! The two serial ports the computer finds over USB, whatever the chip.

use crate::{PIECE, Usb};
use usb_device::{class_prelude::*, prelude::*};
use usbd_serial::CdcAcmClass;

/// The device's number, one of those V-USB lets any device of this kind use whose maker's name has
/// a domain of the maker's in it, and that is told apart by its two names, [`MAKER`] and
/// [`PRODUCT`] (obdev/v-usb, `usbdrv/USB-IDs-for-free.txt`, 2026-11-23).
pub const NUMBER: UsbVidPid = UsbVidPid(0x16c0, 0x05e1);
pub const MAKER: &str = "tentzhen.com";
pub const PRODUCT: &str = "Tentzhen line adapter";

/// A port, a packet at a time: what waits is kept by [`Joined`](crate::Joined), where it can be
/// forgotten, and not by the library's own queues, where it can't. One packet at most waits in the
/// chip for a computer that takes none.
pub struct Port<'a, B: UsbBus>(CdcAcmClass<'a, B>);

impl<B: UsbBus> Usb for Port<'_, B> {
    fn open(&self) -> bool {
        self.0.dtr()
    }

    fn take(&mut self, into: &mut [u8]) -> usize {
        self.0.read_packet(into).unwrap_or(0)
    }

    /// A packet is never full, since a computer waits for more after one that is.
    fn give(&mut self, bytes: &[u8]) -> usize {
        match &bytes[..bytes.len().min(PIECE - 1)] {
            [] => 0,
            packet => self.0.write_packet(packet).unwrap_or(0),
        }
    }
}

/// The device, with both ports.
pub struct Ports<'a, B: UsbBus> {
    device: UsbDevice<'a, B>,
    /// The first, which is the line.
    pub line: Port<'a, B>,
    /// The second, which takes the letters of [`Word`](crate::Word).
    pub words: Port<'a, B>,
}

impl<'a, B: UsbBus> Ports<'a, B> {
    pub fn new(bus: &'a UsbBusAllocator<B>) -> Result<Self, BuilderError> {
        Self::named(bus, PRODUCT)
    }

    /// The same for a device that is more than the adapter, by its own name.
    pub fn named(bus: &'a UsbBusAllocator<B>, product: &'a str) -> Result<Self, BuilderError> {
        let [line, words] = [(); 2].map(|()| Port(CdcAcmClass::new(bus, PIECE as u16)));
        let names = StringDescriptors::default()
            .manufacturer(MAKER)
            .product(product);
        let device = UsbDeviceBuilder::new(bus, NUMBER)
            .composite_with_iads()
            .strings(&[names])?
            .max_packet_size_0(64)?
            .build();
        Ok(Self {
            device,
            line,
            words,
        })
    }

    /// Does what the computer asked of the device since the last time. It is to be called at least
    /// every 10 milliseconds, by the library's papers.
    pub fn poll(&mut self) {
        self.device.poll(&mut [&mut self.line.0, &mut self.words.0]);
    }
}
