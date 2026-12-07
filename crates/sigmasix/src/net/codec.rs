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
    }
    net_struct!(Sample { a, b, c, e });

    #[test]
    fn struct_round_trip()
    {
        let v = Sample
        {
            a: 1.5,
            b: -3,
            c: "hi".into(),
            e: BTreeMap::from([("k".to_string(), 7)]),
        };
        let mut w = ComponentWriter::new();
        assert!(v.write(&mut w));
        let mut r = ComponentReader::new(w.data());
        assert_eq!(Sample::read(&mut r), Some(v));
        assert_eq!(Sample::read(&mut ComponentReader::new(&[1, 2])), None);
    }
}
