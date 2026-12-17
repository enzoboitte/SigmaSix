//! Reliable Blueprint messages. Decoding is independent of the renderer and of ECS snapshots.
use nbnetv2::{PacketReader, MAX_MESSAGE_SIZE};

pub(crate) const MAGIC: &[u8; 4] = b"SBP1";

#[derive(Debug, PartialEq, Eq)]
pub enum DisplayMessage
{
    Layout
    {
        file:  String,
        chunk: String,
        last:  bool,
    },
    Announcement(String),
    Show
    {
        file: String,
        id:   String,
        text: String,
    },
    Hide
    {
        file: String,
        id:   String,
    },
}

impl DisplayMessage
{
    /// Returns None for unrelated, malformed or unsupported messages.
    pub fn decode(bytes: &[u8]) -> Option<Self>
    {
        if bytes.len() > MAX_MESSAGE_SIZE
        {
            return None;
        }
        let mut r = PacketReader::new(bytes.strip_prefix(MAGIC)?);
        let kind = r.read_u8()?;
        let file = r.read_string()?;
        let id = r.read_string()?;
        let text = r.read_string()?;
        if r.remaining() != 0 || [&file, &id, &text].iter().any(|s| s.contains('\0'))
        {
            return None;
        }
        match kind
        {
            3 | 4 if !file.is_empty() && id.is_empty() => Some(Self::Layout {
                file,
                chunk: text,
                last: kind == 4,
            }),
            0 if file.is_empty() && id.is_empty() => Some(Self::Announcement(text)),
            1 if !file.is_empty() && !id.is_empty() => Some(Self::Show { file, id, text }),
            2 if !file.is_empty() && !id.is_empty() && text.is_empty() =>
            {
                Some(Self::Hide { file, id })
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests
{
    use super::*;
    #[test]
    fn rejects_partial_or_unrelated_messages()
    {
        let sample = b"SBP1\0\0\0\0\0\x02\0ok";
        assert_eq!(
            DisplayMessage::decode(sample),
            Some(DisplayMessage::Announcement("ok".into()))
        );
        for n in 0..sample.len()
        {
            assert_eq!(DisplayMessage::decode(&sample[..n]), None);
        }
        assert_eq!(DisplayMessage::decode(b"\xe7\x01"), None);
        assert_eq!(
            DisplayMessage::decode(&[&sample[..], b"extra"].concat()),
            None
        );
    }
}
