//! Packet encryption: X25519 key exchange at the handshake, then ChaCha20-Poly1305 on
//! every connected packet. The clear wire header is authenticated as associated data.
//!
//! shortcut: both keys are ephemeral, so this stops eavesdropping and forged or altered
//! packets but not an active man-in-the-middle; pin a server static key to stop that too.

use chacha20poly1305::aead::rand_core::RngCore;
use chacha20poly1305::aead::{Aead, KeyInit, OsRng, Payload};
use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use sha2::{Digest, Sha256};
use x25519_dalek::{EphemeralSecret, PublicKey};

pub(crate) const KEY_SIZE: usize = 32;
/// Bytes added to each encrypted payload: 8-byte counter + 16-byte tag.
pub(crate) const OVERHEAD: usize = 8 + 16;

pub(crate) type Key = [u8; KEY_SIZE];

/// One direction's key each way; the counter makes every nonce unique.
pub(crate) struct Cipher
{
    send:    ChaCha20Poly1305,
    receive: ChaCha20Poly1305,
    counter: u64,
}

impl Cipher
{
    /// Derives both keys from the exchange, bound to both public keys.
    fn new(shared: &Key, client: &Key, server: &Key, is_client: bool) -> Self
    {
        let derive = |label: &[u8]| {
            let mut h = Sha256::new();
            h.update(b"nbnetv2 v2 ");
            h.update(label);
            h.update(shared);
            h.update(client);
            h.update(server);
            ChaCha20Poly1305::new(&h.finalize())
        };
        let (c2s, s2c) = (derive(b"c2s"), derive(b"s2c"));
        let (send, receive) = if is_client
        { (c2s, s2c) }
        else
        { (s2c, c2s) };
        Self { send, receive, counter: 0 }
    }

    /// Client side, once the server's public key arrived. `None` for a degenerate key.
    pub(crate) fn client(secret: EphemeralSecret, client: &Key, server: &Key) -> Option<Self>
    {
        let shared = secret.diffie_hellman(&PublicKey::from(*server));
        shared
            .was_contributory()
            .then(|| Self::new(shared.as_bytes(), client, server, true))
    }

    /// Server side: answers a client key with a fresh key pair. Returns the cipher and
    /// the server public key to send back.
    pub(crate) fn server(client: &Key) -> Option<(Self, Key)>
    {
        let (secret, public) = key_pair();
        let shared = secret.diffie_hellman(&PublicKey::from(*client));
        shared
            .was_contributory()
            .then(|| (Self::new(shared.as_bytes(), client, &public, false), public))
    }

    pub(crate) fn seal(&mut self, header: &[u8], plain: &[u8]) -> Option<Vec<u8>>
    {
        let counter = self.counter;
        self.counter += 1;
        let sealed = self
            .send
            .encrypt(&nonce(counter), Payload { msg: plain, aad: header })
            .ok()?;
        let mut out = counter.to_le_bytes().to_vec();
        out.extend(sealed);
        Some(out)
    }

    /// `None` when the packet was not sealed by the other side with this key.
    pub(crate) fn open(&self, header: &[u8], sealed: &[u8]) -> Option<Vec<u8>>
    {
        let (counter, body) = sealed.split_first_chunk::<8>()?;
        self.receive
            .decrypt(&nonce(u64::from_le_bytes(*counter)), Payload { msg: body, aad: header })
            .ok()
    }
}

fn nonce(counter: u64) -> Nonce
{
    let mut n = [0u8; 12];
    n[4..].copy_from_slice(&counter.to_le_bytes());
    n.into()
}

pub(crate) fn key_pair() -> (EphemeralSecret, Key)
{
    let secret = EphemeralSecret::random();
    let public = PublicKey::from(&secret).to_bytes();
    (secret, public)
}

pub(crate) fn random_key() -> Key
{
    let mut key = [0u8; KEY_SIZE];
    OsRng.fill_bytes(&mut key);
    key
}

/// Connection cookie: proves the client receives packets at the address it claims.
pub(crate) fn cookie(secret: &Key, address: &[u8], nonce: u32, client: &Key, epoch: u64) -> Key
{
    let mut h = Sha256::new();
    h.update(b"nbnetv2 cookie ");
    h.update(secret);
    h.update(address);
    h.update(nonce.to_le_bytes());
    h.update(client);
    h.update(epoch.to_le_bytes());
    h.finalize().into()
}

#[cfg(test)]
mod tests
{
    use super::*;

    #[test]
    fn both_sides_agree_and_tampering_is_rejected()
    {
        let (secret, client_key) = key_pair();
        let (mut server, server_key) = Cipher::server(&client_key).unwrap();
        let mut client = Cipher::client(secret, &client_key, &server_key).unwrap();

        let sealed = client.seal(b"header", b"hello").unwrap();
        assert_eq!(sealed.len(), 5 + OVERHEAD);
        assert!(!sealed.windows(5).any(|w| w == b"hello"), "payload is not readable");
        assert_eq!(server.open(b"header", &sealed).unwrap(), b"hello");
        assert!(server.open(b"HEADER", &sealed).is_none(), "the header is authenticated");
        let mut bad = sealed.clone();
        *bad.last_mut().unwrap() ^= 1;
        assert!(server.open(b"header", &bad).is_none());
        assert!(client.open(b"header", &sealed).is_none(), "each direction has its own key");

        let back = server.seal(b"h", b"pong").unwrap();
        assert_eq!(client.open(b"h", &back).unwrap(), b"pong");
        assert!(Cipher::server(&[0; KEY_SIZE]).is_none(), "degenerate key refused");
    }
}
