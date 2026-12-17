//! # nbnetv2
//!
//! Rust port of the `libs/nbnetv2` C++ networking library.
//!
//! Provides a lightweight UDP networking layer: packet serialization,
//! a non-blocking UDP socket wrapper, a client/server network manager,
//! and an adapter that bridges network events into the `sigma_ecs` world.

pub mod packet;
pub use packet::*;
pub mod udp_socket;
pub use udp_socket::*;
mod crypto;
pub mod network;
pub use network::*;
pub mod ecs_adapter;
pub use ecs_adapter::*;
