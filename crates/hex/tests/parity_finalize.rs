//! C-008: every scenario of the `finalize` catalogue answers as the Python oracle
//! does, in JSON and in text mode. Vacuous until a `finalize` marker exists
//! under `tests/ported/`; the integration gate requires every marker.

use std::path::Path;

use hex_testkit::scenarios::verbs::finalize;

/// The verbs this family covers.
const VERBS: [&str; 1] = ["finalize"];

fn marked() -> bool {
    let ported = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ported");
    VERBS.iter().any(|verb| ported.join(verb).is_file())
}

#[test]
fn c008_the_catalogue_is_not_empty_once_a_verb_is_ported() {
    if marked() {
        assert_ne!(
            finalize::all().len(),
            0,
            "a ported/ marker exists, so the finalize catalogue must hold scenarios"
        );
    }
}

// Unix only: the fixtures hold symlinks and shell stubs, and the Python
// oracle's Windows behaviour is not part of the parity contract.
#[cfg(unix)]
#[test]
fn c008_every_scenario_matches_the_oracle() {
    use hex_testkit::{Oracle, check};

    let binary = Path::new(env!("CARGO_BIN_EXE_hex"));
    let oracle = Oracle::from_env();
    let all = finalize::all();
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
