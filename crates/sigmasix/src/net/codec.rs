//! Binary codecs for replicated components.
//!
//! A component is replicable once it implements [`Net`]; for plain structs use
//! [`net_struct!`] next to the component definition.

use std::collections::BTreeMap;

use nbnetv2::{ComponentReader, ComponentWriter};
use raylib::ffi::{Color, Vector2, Vector3, Vector4};

/// Value that can be written to / read from a replication message.
pub trait Net: Sized
{
    fn write(&self, w: &mut ComponentWriter) -> bool;
    fn read(r: &mut ComponentReader<'_>) -> Option<Self>;
}

/// Implements [`Net`] field by field: `net_struct!(Transform2D { x, y, angle, z });`
/// Unit structs: `net_struct!(Wall {});`
#[macro_export]
macro_rules! net_struct {
    ($ty:ident { $($field:ident),* $(,)? }) => {
        impl $crate::net::codec::Net for $ty
        {
            #[allow(unused_variables)]
            fn write(&self, w: &mut nbnetv2::ComponentWriter) -> bool
            { true $(&& $crate::net::codec::Net::write(&self.$field, w))* }

            #[allow(unused_variables)]
            fn read(r: &mut nbnetv2::ComponentReader<'_>) -> Option<Self>
            {
                Some($ty { $($field: $crate::net::codec::Net::read(r)?,)* })
            }
        }
    };
}

impl Net for u8
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    { w.write_u8(*self) }
    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    { r.read_u8() }
}

impl Net for bool
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    { w.write_u8(*self as u8) }
    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    { r.read_u8().map(|v| v != 0) }
}

/// Also covers `Entity`: replicated entities keep the server id on clients.
impl Net for u32
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    { w.write_u32(*self) }
    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    { r.read_u32() }
}

impl Net for i32
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    { w.write_u32(*self as u32) }
    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    { r.read_u32().map(|v| v as i32) }
}

/// Sent as u32: indices and counts never exceed it.
impl Net for usize
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    { u32::try_from(*self).is_ok_and(|v| w.write_u32(v)) }
    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    { r.read_u32().map(|v| v as usize) }
}

impl<T: Net> Net for Option<T>
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    {
        match self
        {
            Some(v) => w.write_u8(1) && v.write(w),
            None => w.write_u8(0),
        }
    }
    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    {
        match r.read_u8()?
        {
            0 => Some(None),
            1 => Some(Some(T::read(r)?)),
            _ => None,
        }
    }
}

impl<A: Net, B: Net> Net for (A, B)
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    { self.0.write(w) && self.1.write(w) }
    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    { Some((A::read(r)?, B::read(r)?)) }
}

/// Fixed size: no length on the wire.
impl<T: Net, const N: usize> Net for [T; N]
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    { self.iter().all(|v| v.write(w)) }
    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    {
        let items: Vec<T> = (0..N).map(|_| T::read(r)).collect::<Option<_>>()?;
        items.try_into().ok()
    }
}

impl Net for f32
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    { w.write_f32(*self) }
    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    { r.read_f32() }
}

impl Net for String
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    { w.write_string(self) }
    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    { r.read_string() }
}

net_struct!(Color { r, g, b, a });
net_struct!(Vector2 { x, y });
net_struct!(Vector3 { x, y, z });
net_struct!(Vector4 { x, y, z, w });

impl<T: Net> Net for Vec<T>
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    {
        u16::try_from(self.len()).is_ok_and(|n| w.write_u16(n)) && self.iter().all(|v| v.write(w))
    }

    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    {
        let n = r.read_u16()?;
        (0..n).map(|_| T::read(r)).collect()
    }
}

impl<V: Net> Net for BTreeMap<String, V>
{
    fn write(&self, w: &mut ComponentWriter) -> bool
    {
        u16::try_from(self.len()).is_ok_and(|n| w.write_u16(n))
            && self.iter().all(|(k, v)| k.write(w) && v.write(w))
    }

    fn read(r: &mut ComponentReader<'_>) -> Option<Self>
    {
        let n = r.read_u16()?;
        (0..n)
            .map(|_| Some((String::read(r)?, V::read(r)?)))
            .collect()
    }
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[derive(Debug, PartialEq)]
    struct Sample
    {
        a: f32,
        b: i32,
        c: String,
        e: BTreeMap<String, u8>,
        v: Vec<String>,
    }
    net_struct!(Sample { a, b, c, e, v });

    #[test]
    fn struct_round_trip()
    {
        let v = Sample
        {
            a: 1.5,
            b: -3,
            c: "hi".into(),
            e: BTreeMap::from([("k".to_string(), 7)]),
            v: vec!["J1".into(), "J2".into()],
        };
        let mut w = ComponentWriter::new();
        assert!(v.write(&mut w));
        let mut r = ComponentReader::new(w.data());
        assert_eq!(Sample::read(&mut r), Some(v));
        assert_eq!(Sample::read(&mut ComponentReader::new(&[1, 2])), None);
    }

    #[test]
    fn option_tuple_array_round_trip()
    {
        let v: [Option<(usize, f32)>; 3] = [Some((2, 1.5)), None, Some((0, -1.0))];
        let mut w = ComponentWriter::new();
        assert!(v.write(&mut w));
        let mut r = ComponentReader::new(w.data());
        assert_eq!(<[Option<(usize, f32)>; 3]>::read(&mut r), Some(v));
        // Unknown Option tag is rejected.
        assert_eq!(Option::<u8>::read(&mut ComponentReader::new(&[7, 0])), None);
    }
}
