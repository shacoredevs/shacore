//! shacore-corexx: quantum-classical hybrid execution nucleus.
//!
//! **Status: scaffold** (QUBO, wgpu and SIMD are TODO). See `ABOUT_SHACOREDEV.md`.
//!
//! Bridges classical async services (`shacore-core`/`tokio`) with a local
//! SIMD/GPU state-vector simulator and, eventually, remote QPU providers.
//! Deliberately isolated: no other domain crate should depend on this one
//! unless it explicitly needs quantum acceleration.

pub mod gpu;
pub mod qubo;
pub mod simd;
pub mod types;
