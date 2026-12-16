//! The WASM sandbox that runs third-party shell mods. Every call is metered (`fuel_per_call`),
//! the guest may not grow past `max_memory_kb`, host functions check a fail-closed
//! [`permissions::PermissionSet`], guest strings are capped at 4096 bytes, and a mod that traps
//! or runs out of fuel three times in a row is switched off for the session.

pub mod permissions;
pub mod runtime;
