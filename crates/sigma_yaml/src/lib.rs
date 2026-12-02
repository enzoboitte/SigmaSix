//! `sigma_yaml` — Rust port of the SigmaSix `libs/yaml` C++ library.
//!
//! Provides a small custom YAML parser/emitter (dynamic `Node` tree) and the
//! `SSYE` encrypted asset format (ChaCha20, RFC 8439), byte-compatible with
//! the original C++ implementation.

pub mod cipher;
pub mod node;
pub use cipher::Key as CipherKey;
pub use node::*;
pub mod yaml;
pub use yaml::{dump, load_file, parse, parse_bytes, save_file, Error};
