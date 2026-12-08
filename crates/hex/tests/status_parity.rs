//! For every scenario of the testkit catalogue, `hex status` answers as the
//! oracle does, in JSON and in text mode.

use hex_testkit::scenarios;

#[test]
fn c004_the_catalogue_is_not_empty() {
    assert_ne!(scenarios::all().len(), 0);
}

// Unix only: the catalogue holds symlink fixtures and the Python oracle's
// Windows behaviour is not part of the parity contract.
#[cfg(unix)]
#[test]
fn c004_every_scenario_matches_the_oracle() {
    use hex_testkit::{Oracle, check};
    use std::path::Path;

    let binary = Path::new(env!("CARGO_BIN_EXE_hex"));
    let oracle = Oracle::from_env();
    let all = scenarios::all();
    let threads = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
    let chunk = all.len().div_ceil(threads).max(1);
    let (oracle, all) = (&oracle, &all);
    // Chunks join in order, so the report order is the catalogue order.
    let failures: Vec<String> = std::thread::scope(|scope| {
        let workers: Vec<_> = all
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .filter_map(|scenario| {
                            check(scenario, binary, oracle).err().map(|e| e.to_string())
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|w| w.join().expect("scenario worker panicked"))
            .collect()
    });
    assert!(
        failures.is_empty(),
        "{} scenario(s) differ:\n{}",
        failures.len(),
        failures.join("\n")
    );
}
