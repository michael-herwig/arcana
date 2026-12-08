//! The gate daemon behind `hex gate`: one per user, between a human's browser
//! and the session servers. It pairs the browser, signs what the human does
//! and relays it. Only the daemon process loads the signing key; a session
//! server (`hex mcp`) verifies and never holds it.

pub mod audit;
pub mod cli;
pub mod consent;
pub mod control;
pub mod daemon;
pub mod origin;
pub mod overview;
pub mod pair;
pub mod relay;
pub mod router;
pub mod sign;
pub mod state;
