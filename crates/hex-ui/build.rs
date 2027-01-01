//! Rebuilds the crate when an embedded folder gains or loses a file, which
//! the `rust-embed` derive alone does not notice.

fn main() {
    println!("cargo::rerun-if-changed=assets");
    println!("cargo::rerun-if-changed=gallery");
}
