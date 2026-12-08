//! The console probes: one ignored test per probe, run by hand, plus the
//! contract tests that CI runs. Probes ship nothing; see `.agents/adrs/adr_0030_hex_console.md`.

mod contract;
mod idle;
mod live;
mod p10;
mod p5;
mod p6;
mod p7;
mod p9;
mod result;
