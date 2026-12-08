//! What the gate daemon and the session servers share: the wire types, the
//! envelope verifier, the trust and pin files, the audit-log reader and the
//! command the gate prints for itself. These only verify; signing lives in
//! [`crate::gate_daemon`], which only the `hex gate` daemon process runs.

pub mod audit;
pub mod envelope;
pub mod invocation;
pub mod proto;
pub mod trust;
pub mod verify;
