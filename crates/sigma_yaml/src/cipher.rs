//! ChaCha20 encryption of `.yml` files (binary `SSYE` format).
//!
//! Byte-compatible port of `libs/yaml/src/Cipher.cpp`.
//!
//! Layout: `"SSYE"` | version (1 byte) | 3 zero bytes | nonce (12 bytes) |
//! tag (8 bytes, little-endian) | ChaCha20 ciphertext (counter starts at 1).

use std::sync::{Mutex, MutexGuard, OnceLock};

/// 256-bit cipher key.
pub type Key = [u8; 32];

/// Default passphrase (C++ `SIGMA_YAML_KEY`); can be overridden at build time
/// with the `SIGMA_YAML_KEY` environment variable.
pub const DEFAULT_PASSPHRASE: &str = match option_env!("SIGMA_YAML_KEY")
{
    Some(k) => k,
    None => "SigmaSix-default-asset-key",
};

const MAGIC: [u8; 4] = *b"SSYE";
const VERSION: u8 = 1;
const NONCE_SIZE: usize = 12;
const TAG_SIZE: usize = 8;
const HEADER_SIZE: usize = 8 + NONCE_SIZE + TAG_SIZE;

fn quarter_round(x: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize)
{
    x[a] = x[a].wrapping_add(x[b]);
    x[d] ^= x[a];
    x[d] = x[d].rotate_left(16);
    x[c] = x[c].wrapping_add(x[d]);
    x[b] ^= x[c];
    x[b] = x[b].rotate_left(12);
    x[a] = x[a].wrapping_add(x[b]);
    x[d] ^= x[a];
    x[d] = x[d].rotate_left(8);
    x[c] = x[c].wrapping_add(x[d]);
    x[b] ^= x[c];
    x[b] = x[b].rotate_left(7);
}

fn load32(p: &[u8]) -> u32
{
    u32::from_le_bytes([p[0], p[1], p[2], p[3]])
}

/// ChaCha20 (RFC 8439, initial counter 1), XOR in place.
fn chacha20(data: &mut [u8], key: &Key, nonce: &[u8])
{
    let mut state = [0u32; 16];
    state[..4].copy_from_slice(&[0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574]);
    for i in 0..8
    {
        state[4 + i] = load32(&key[i * 4..]);
    }
    state[12] = 1;
    for i in 0..3
    {
        state[13 + i] = load32(&nonce[i * 4..]);
    }

    for chunk in data.chunks_mut(64)
    {
        let mut x = state;
        for _ in 0..10
        {
            quarter_round(&mut x, 0, 4, 8, 12);
            quarter_round(&mut x, 1, 5, 9, 13);
            quarter_round(&mut x, 2, 6, 10, 14);
            quarter_round(&mut x, 3, 7, 11, 15);
            quarter_round(&mut x, 0, 5, 10, 15);
            quarter_round(&mut x, 1, 6, 11, 12);
            quarter_round(&mut x, 2, 7, 8, 13);
            quarter_round(&mut x, 3, 4, 9, 14);
        }
        let mut stream = [0u8; 64];
        for i in 0..16
        {
            stream[i * 4..i * 4 + 4].copy_from_slice(&x[i].wrapping_add(state[i]).to_le_bytes());
        }
        for (d, s) in chunk.iter_mut().zip(stream.iter())
        {
            *d ^= s;
        }
        state[12] = state[12].wrapping_add(1);
    }
}

fn splitmix(s: &mut u64) -> u64
{
    *s = s.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *s;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

fn fnv1a(mut h: u64, data: &[u8]) -> u64
{
    for &b in data
    {
        h = (h ^ b as u64).wrapping_mul(0x0000_0100_0000_01B3);
    }
    h
}

fn keyed_hash(key: &Key, domain: u64, data: &[u8]) -> u64
{
    let h = fnv1a(0xCBF2_9CE4_8422_2325 ^ domain, key);
    let mut s = fnv1a(h, data);
    splitmix(&mut s)
}

/// Derives a 32-byte key from a passphrase (FNV-1a + splitmix64, 4096 rounds).
pub fn derive_key(passphrase: &str) -> Key
{
    let p = passphrase.as_bytes();
    let mut seed = fnv1a(0xCBF2_9CE4_8422_2325, p);
    for _ in 0..4096
    {
        let v = splitmix(&mut seed);
        seed = fnv1a(v, p);
    }
    let mut out = [0u8; 32];
    for chunk in out.chunks_mut(8)
    {
        chunk.copy_from_slice(&splitmix(&mut seed).to_le_bytes());
    }
    out
}

fn global_key() -> MutexGuard<'static, Key>
{
    static KEY: OnceLock<Mutex<Key>> = OnceLock::new();
    KEY.get_or_init(|| Mutex::new(derive_key(DEFAULT_PASSPHRASE)))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Replaces the global key with one derived from `passphrase`.
pub fn set_key(passphrase: &str)
{
    *global_key() = derive_key(passphrase);
}

/// Returns (a copy of) the current global key.
pub fn key() -> Key
{
    *global_key()
}

/// True if `data` starts with the `SSYE` magic and is at least a full header.
pub fn is_encrypted(data: &[u8]) -> bool
{
    data.len() >= HEADER_SIZE && data[..4] == MAGIC
}

/// Encrypts with the global key.
pub fn encrypt(plain: &[u8]) -> Vec<u8>
{
    encrypt_with_key(plain, &key())
}

/// Encrypts with an explicit key. The nonce is derived from the content
/// (deterministic output, for reproducible builds).
pub fn encrypt_with_key(plain: &[u8], k: &Key) -> Vec<u8>
{
    let mut seed = keyed_hash(k, 1, plain);
    let mut nonce = [0u8; 16];
    for chunk in nonce.chunks_mut(8)
    {
        chunk.copy_from_slice(&splitmix(&mut seed).to_le_bytes());
    }
    let tag = keyed_hash(k, 2, plain);

    let mut out = vec![0u8; HEADER_SIZE + plain.len()];
    out[..4].copy_from_slice(&MAGIC);
    out[4] = VERSION;
    out[8..8 + NONCE_SIZE].copy_from_slice(&nonce[..NONCE_SIZE]);
    out[8 + NONCE_SIZE..HEADER_SIZE].copy_from_slice(&tag.to_le_bytes());
    out[HEADER_SIZE..].copy_from_slice(plain);
    chacha20(&mut out[HEADER_SIZE..], k, &nonce[..NONCE_SIZE]);
    out
}

/// Decrypts with the global key. `None` if not `SSYE`, wrong version or bad tag.
pub fn decrypt(data: &[u8]) -> Option<Vec<u8>>
{
    decrypt_with_key(data, &key())
}

/// Decrypts with an explicit key. `None` if not `SSYE`, wrong version or bad tag.
pub fn decrypt_with_key(data: &[u8], k: &Key) -> Option<Vec<u8>>
{
    if !is_encrypted(data) || data[4] != VERSION
    {
        return None;
    }
    let mut out = data[HEADER_SIZE..].to_vec();
    chacha20(&mut out, k, &data[8..8 + NONCE_SIZE]);
    let mut tag_bytes = [0u8; 8];
    tag_bytes.copy_from_slice(&data[8 + NONCE_SIZE..HEADER_SIZE]);
    if u64::from_le_bytes(tag_bytes) != keyed_hash(k, 2, &out)
    {
        return None;
    }
    Some(out)
}

#[cfg(test)]
mod tests
{
    use super::*;

    fn hex(b: &[u8]) -> String
    {
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    #[test]
    fn chacha20_rfc8439_vector()
    {
        // RFC 8439 §2.4.2
        let mut key = [0u8; 32];
        for (i, b) in key.iter_mut().enumerate()
        {
            *b = i as u8;
        }
        let nonce = [0, 0, 0, 0, 0, 0, 0, 0x4a, 0, 0, 0, 0];
        let mut data = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.".to_vec();
        chacha20(&mut data, &key, &nonce);
        assert!(hex(&data)
            .starts_with("6e2e359a2568f98041ba0728dd0d6981e97e7aec1d4360c20a27afccfd9fae0b"));
        assert!(hex(&data).ends_with("5af90bbf74a35be6b40b8eedf2785e42874d"));
    }

    #[test]
    fn matches_cpp_output()
    {
        // Produced by compiling libs/yaml/src/Cipher.cpp.
        let k = derive_key("test-pass");
        assert_eq!(
            hex(&k),
            "d66b0c1a65389120a3a3d97231d00b0a7ecfddcbad006e96307569f16324fb66"
        );
        assert_eq!(
            hex(&derive_key(DEFAULT_PASSPHRASE)),
            "6099e3cd096b59d1d287904e345fda1316c81d2ce7ecddede79fa9c80e83e65b"
        );
        assert_eq!(
            hex(&encrypt_with_key(b"hello: world\n", &k)),
            "5353594501000000f09dc75fa849797c652079efdcf9ebd07927cc2a5e55d4c8fedceda89c0bef9446"
        );
    }

    #[test]
    fn roundtrip_and_wrong_key()
    {
        let k = derive_key("a");
        let plain = vec![7u8; 200];
        let enc = encrypt_with_key(&plain, &k);
        assert!(is_encrypted(&enc));
        assert_eq!(decrypt_with_key(&enc, &k).as_deref(), Some(&plain[..]));
        assert_eq!(decrypt_with_key(&enc, &derive_key("b")), None);
        let mut tampered = enc.clone();
        *tampered.last_mut().unwrap() ^= 1;
        assert_eq!(decrypt_with_key(&tampered, &k), None);
    }

    #[test]
    fn global_key_roundtrip()
    {
        let enc = encrypt(b"x: 1");
        assert_eq!(decrypt(&enc).as_deref(), Some(&b"x: 1"[..]));
    }

    #[test]
    fn is_encrypted_checks()
    {
        assert!(!is_encrypted(b"key: value"));
        assert!(!is_encrypted(b"SSYE"));
        assert!(is_encrypted(&encrypt_with_key(b"", &derive_key("z"))));
        assert_eq!(decrypt_with_key(b"key: value", &derive_key("z")), None);
    }
}
