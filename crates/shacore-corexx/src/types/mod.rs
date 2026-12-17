//! Qubit, Bit, and an affine linear type system for making illegal quantum
//! states unrepresentable at compile time.

/// A single qubit, identified by its index in a state vector.
///
/// The index isn't read by anything yet — this type exists as a
/// placeholder for the affine linear type system described in the
/// workspace's architecture doc, not as a working qubit representation.
/// `#[allow(dead_code)]` here is intentional, not a smell to clean up
/// silently: don't just delete the field to silence the warning when
/// picking this crate back up, since the field is the actual point of
/// the type once SIMD/GPU state-vector ops read it.
#[allow(dead_code)]
pub struct Qubit(pub(crate) usize);

/// A single classical bit, for hybrid classical/quantum computation.
pub struct Bit(pub bool);
