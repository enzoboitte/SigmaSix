//! Bounded little-endian packet serialization (port of `nbnetv2/Packet.hpp`).
//!
//! Wire format: unsigned integers are little-endian, `f32` is written as its
//! IEEE-754 bit pattern via `u32`, strings are a `u16` length prefix followed
//! by the raw bytes. A packet never exceeds [`MAX_DATAGRAM_SIZE`] bytes.

/// Maximum size in bytes of a single datagram / packet.
pub const MAX_DATAGRAM_SIZE: usize = 1200;

/// Appends values to a byte buffer bounded by [`MAX_DATAGRAM_SIZE`].
///
/// Every `write_*` returns `false` (and leaves the buffer unchanged) when the
/// value does not fit.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PacketWriter
{
    bytes: Vec<u8>,
}

impl PacketWriter
{
    pub fn new() -> Self
    {
        Self::default()
    }

    fn write_le(&mut self, le: &[u8]) -> bool
    {
        if le.len() > MAX_DATAGRAM_SIZE - self.bytes.len()
        {
            return false;
        }
        self.bytes.extend_from_slice(le);
        true
    }

    pub fn write_u8(&mut self, value: u8) -> bool
    {
        self.write_le(&value.to_le_bytes())
    }

    pub fn write_u16(&mut self, value: u16) -> bool
    {
        self.write_le(&value.to_le_bytes())
    }

    pub fn write_u32(&mut self, value: u32) -> bool
    {
        self.write_le(&value.to_le_bytes())
    }

    pub fn write_u64(&mut self, value: u64) -> bool
    {
        self.write_le(&value.to_le_bytes())
    }

    pub fn write_f32(&mut self, value: f32) -> bool
    {
        self.write_u32(value.to_bits())
    }

    pub fn write_bytes(&mut self, data: &[u8]) -> bool
    {
        self.write_le(data)
    }

    pub fn write_string(&mut self, value: &str) -> bool
    {
        if value.len() > u16::MAX as usize || value.len() + 2 > MAX_DATAGRAM_SIZE - self.bytes.len()
        {
            return false;
        }
        self.write_u16(value.len() as u16) && self.write_bytes(value.as_bytes())
    }

    pub fn data(&self) -> &[u8]
    {
        &self.bytes
    }

    pub fn size(&self) -> usize
    {
        self.bytes.len()
    }

    pub fn into_bytes(self) -> Vec<u8>
    {
        self.bytes
    }
}

/// Reads values sequentially from a byte slice.
///
/// Every `read_*` returns `None` when not enough bytes remain; in that case
/// the read offset is not advanced (except for [`read_string`](Self::read_string),
/// which, like the C++ version, consumes the length prefix before validating it).
#[derive(Debug, Clone)]
pub struct PacketReader<'a>
{
    data:   &'a [u8],
    offset: usize,
}

impl<'a> PacketReader<'a>
{
    pub fn new(data: &'a [u8]) -> Self
    {
        Self { data, offset: 0 }
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]>
    {
        if N > self.remaining()
        {
            return None;
        }
        let mut out = [0u8; N];
        out.copy_from_slice(&self.data[self.offset..self.offset + N]);
        self.offset += N;
        Some(out)
    }

    pub fn read_u8(&mut self) -> Option<u8>
    {
        self.take::<1>().map(u8::from_le_bytes)
    }

    pub fn read_u16(&mut self) -> Option<u16>
    {
        self.take::<2>().map(u16::from_le_bytes)
    }

    pub fn read_u32(&mut self) -> Option<u32>
    {
        self.take::<4>().map(u32::from_le_bytes)
    }

    pub fn read_u64(&mut self) -> Option<u64>
    {
        self.take::<8>().map(u64::from_le_bytes)
    }

    pub fn read_f32(&mut self) -> Option<f32>
    {
        self.read_u32().map(f32::from_bits)
    }

    /// Fills `destination` entirely from the packet.
    pub fn read_bytes(&mut self, destination: &mut [u8]) -> bool
    {
        let size = destination.len();
        if size > self.remaining()
        {
            return false;
        }
        destination.copy_from_slice(&self.data[self.offset..self.offset + size]);
        self.offset += size;
        true
    }

    /// Reads a `u16`-length-prefixed string. Invalid UTF-8 is replaced lossily,
    /// since the C++ version accepted arbitrary bytes.
    pub fn read_string(&mut self) -> Option<String>
    {
        let length = self.read_u16()? as usize;
        if length > self.remaining()
        {
            return None;
        }
        let bytes = &self.data[self.offset..self.offset + length];
        self.offset += length;
        Some(String::from_utf8_lossy(bytes).into_owned())
    }

    pub fn remaining(&self) -> usize
    {
        self.data.len() - self.offset
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn roundtrip_and_wire_format()
    {
        let mut w = PacketWriter::new();
        assert!(w.write_u8(1));
        assert!(w.write_u16(0x0203));
        assert!(w.write_u32(0x04050607));
        assert!(w.write_u64(1));
        assert!(w.write_f32(1.5));
        assert!(w.write_string("hi"));
        assert_eq!(&w.data()[..7], &[1, 3, 2, 7, 6, 5, 4]);

        let mut r = PacketReader::new(w.data());
        assert_eq!(r.read_u8(), Some(1));
        assert_eq!(r.read_u16(), Some(0x0203));
        assert_eq!(r.read_u32(), Some(0x04050607));
        assert_eq!(r.read_u64(), Some(1));
        assert_eq!(r.read_f32(), Some(1.5));
        assert_eq!(r.read_string().as_deref(), Some("hi"));
        assert_eq!(r.remaining(), 0);
        assert_eq!(r.read_u8(), None);
    }

    #[test]
    fn writer_is_bounded()
    {
        let mut w = PacketWriter::new();
        assert!(w.write_bytes(&[0; MAX_DATAGRAM_SIZE - 1]));
        assert!(!w.write_u16(0));
        assert!(!w.write_string(""));
        assert!(w.write_u8(0));
        assert_eq!(w.size(), MAX_DATAGRAM_SIZE);
    }
}
