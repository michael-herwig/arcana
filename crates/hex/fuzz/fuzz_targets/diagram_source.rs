#![no_main]

use libfuzzer_sys::fuzz_target;

// Any bytes through preflight, the reader and the checks: never a panic.
fuzz_target!(|data: &[u8]| {
    let _ = hex::console::diagram::fuzz_source(data);
});
