//! The audit log reader: line format, the `prev` chain across rotated files,
//! and what a rewritten line, a re-chained rewrite and a truncated tail do to
//! the links and to the head `audit.head` recorded. Logs are written by the
//! test kit's chain and then forged the way an attacker with the file would.

#![expect(
    clippy::expect_used,
    reason = "helpers outside #[test] bodies unwrap fixtures they just built"
)]

use std::fs;

use hex::gate::audit::{self, FIRST_PREV};
use hex::gate::proto::{self, AuditHead};
use hex_testkit::gate::{AuditChain, GateEnv, sha256_hex};
use serde_json::{Value, json};

fn lifecycle(event: &str) -> (String, Value) {
    (event.to_owned(), json!({"version": "1.0.0", "kid": "k"}))
}

/// A log of `count` lines: a start, pairings, and a stop.
fn chain_of(count: usize) -> AuditChain {
    let mut chain = AuditChain::new();
    for index in 1..=count {
        let (event, fields) = if index == 1 {
            lifecycle("start")
        } else if index == count {
            lifecycle("stop")
        } else {
            (
                "pair".to_owned(),
                json!({"pairing": format!("p{index}"), "origin": "http://o", "method": "auto"}),
            )
        };
        chain.append(&event, &fields);
    }
    chain
}

/// The bytes of lines `from..=to` of `chain`, each with its newline.
fn file_of(chain: &AuditChain, from: u64, to: u64) -> Vec<u8> {
    (from..=to)
        .flat_map(|seq| {
            let mut line = chain.line(seq).expect("a line").to_vec();
            line.push(b'\n');
            line
        })
        .collect()
}

fn write_log(env: &GateEnv, name: &str, bytes: &[u8]) {
    fs::write(env.state_dir().join(name), bytes).expect("write a log file");
}

fn recorded_head(env: &GateEnv) -> AuditHead {
    proto::from_slice(&fs::read(env.audit_head_path()).expect("audit.head")).expect("a head")
}

/// A log written whole, with its `audit.head`.
fn logged(count: usize) -> (GateEnv, AuditChain) {
    let env = GateEnv::new().expect("env");
    let chain = chain_of(count);
    chain.write(&env).expect("log");
    chain.write_head(&env).expect("head");
    (env, chain)
}

// ---------------------------------------------------------------------------
// Reading
// ---------------------------------------------------------------------------

#[test]
fn the_whole_log_reads_in_order_with_its_lines_as_written() {
    let (env, chain) = logged(5);
    let entries = audit::read(&env.state_dir(), 1, 5).expect("reads");
    let seqs: Vec<u64> = entries.iter().map(|entry| entry.seq).collect();
    assert_eq!(seqs, [1, 2, 3, 4, 5]);
    let events: Vec<&str> = entries.iter().map(|entry| entry.event.as_str()).collect();
    assert_eq!(events, ["start", "pair", "pair", "pair", "stop"]);
    for entry in &entries {
        assert_eq!(Some(entry.raw.as_slice()), chain.line(entry.seq));
    }
    assert_eq!(entries[0].prev, FIRST_PREV);
    assert_eq!(entries[1].prev, sha256_hex(&entries[0].raw));
}

#[test]
fn a_range_returns_only_the_lines_asked_for() {
    let (env, _chain) = logged(6);
    let entries = audit::read(&env.state_dir(), 3, 5).expect("reads");
    let seqs: Vec<u64> = entries.iter().map(|entry| entry.seq).collect();
    assert_eq!(seqs, [3, 4, 5]);
}

#[test]
fn a_range_past_the_tail_is_an_error_not_a_short_answer() {
    let (env, _chain) = logged(4);
    assert!(audit::read(&env.state_dir(), 1, 4).is_ok());
    assert!(audit::read(&env.state_dir(), 1, 5).is_err());
    assert!(audit::read(&env.state_dir(), 5, 5).is_err());
}

#[test]
fn a_directory_without_a_log_is_an_error() {
    let env = GateEnv::new().expect("env");
    assert!(audit::read(&env.state_dir(), 1, 1).is_err());
    chain_of(2).write(&env).expect("log");
    assert!(audit::read(&env.state_dir(), 1, 1).is_ok());
}

#[test]
fn a_line_that_does_not_parse_is_an_error() {
    let (env, chain) = logged(3);
    assert!(audit::read(&env.state_dir(), 1, 3).is_ok());
    let mut bytes = file_of(&chain, 1, 2);
    bytes.extend_from_slice(b"not json\n");
    write_log(&env, "audit.jsonl", &bytes);
    assert!(audit::read(&env.state_dir(), 1, 3).is_err());
}

#[test]
fn a_line_with_a_repeated_key_is_an_error() {
    let (env, chain) = logged(3);
    assert!(audit::read(&env.state_dir(), 1, 3).is_ok());
    let mut bytes = file_of(&chain, 1, 2);
    let third = String::from_utf8(chain.line(3).expect("line").to_vec()).expect("utf8");
    bytes.extend_from_slice(third.replacen('{', r#"{"seq":3,"#, 1).as_bytes());
    bytes.push(b'\n');
    write_log(&env, "audit.jsonl", &bytes);
    assert!(audit::read(&env.state_dir(), 1, 3).is_err());
}

#[test]
fn a_line_with_an_unknown_field_or_event_is_an_error() {
    let (env, mut chain) = logged(3);
    assert!(audit::read(&env.state_dir(), 1, 3).is_ok());
    assert!(chain.edit_line(2, |line| {
        line.insert("extra".to_owned(), json!(true));
    }));
    write_log(&env, "audit.jsonl", &chain.to_bytes());
    assert!(audit::read(&env.state_dir(), 1, 3).is_err());

    let (env, mut chain) = logged(3);
    assert!(audit::read(&env.state_dir(), 1, 3).is_ok());
    assert!(chain.edit_line(2, |line| {
        line.insert("event".to_owned(), json!("approve_everything"));
    }));
    write_log(&env, "audit.jsonl", &chain.to_bytes());
    assert!(audit::read(&env.state_dir(), 1, 3).is_err());
}

// ---------------------------------------------------------------------------
// Links
// ---------------------------------------------------------------------------

#[test]
fn an_intact_chain_links_and_returns_the_hash_of_its_last_line() {
    let (env, chain) = logged(6);
    let entries = audit::read(&env.state_dir(), 1, 6).expect("reads");
    let head = audit::check_links(FIRST_PREV, &entries).expect("links");
    assert_eq!(head, chain.head().1);
    assert_eq!(head, recorded_head(&env).head);
}

#[test]
fn a_range_in_the_middle_links_against_the_hash_before_it() {
    let (env, chain) = logged(6);
    let entries = audit::read(&env.state_dir(), 3, 5).expect("reads");
    let before = sha256_hex(chain.line(2).expect("line"));
    let head = audit::check_links(&before, &entries).expect("links");
    assert_eq!(head, sha256_hex(chain.line(5).expect("line")));
    assert!(audit::check_links(FIRST_PREV, &entries).is_err());
    assert!(audit::check_links(&sha256_hex(b"other"), &entries).is_err());
}

#[test]
fn no_entries_leave_the_head_where_it_was() {
    let before = sha256_hex(b"line");
    assert_eq!(audit::check_links(&before, &[]), Ok(before));
}

#[test]
fn a_line_edited_below_the_head_breaks_the_next_link() {
    let (env, mut chain) = logged(5);
    assert!(chain.edit_line(2, |line| {
        line.insert("pairing".to_owned(), json!("p-someone-else"));
    }));
    write_log(&env, "audit.jsonl", &chain.to_bytes());
    let entries = audit::read(&env.state_dir(), 1, 5).expect("each line still reads");
    assert!(audit::check_links(FIRST_PREV, &entries).is_err());
    let upto_edit = &entries[..2];
    assert!(
        audit::check_links(FIRST_PREV, upto_edit).is_ok(),
        "the break is at the line after the edit"
    );
}

#[test]
fn an_edit_to_the_last_line_keeps_the_links_but_moves_the_head() {
    let (env, mut chain) = logged(4);
    assert!(chain.edit_line(4, |line| {
        line.insert("reason".to_owned(), json!("rewritten"));
    }));
    write_log(&env, "audit.jsonl", &chain.to_bytes());
    let entries = audit::read(&env.state_dir(), 1, 4).expect("reads");
    let head = audit::check_links(FIRST_PREV, &entries).expect("links hold");
    assert_ne!(head, recorded_head(&env).head, "audit.head catches it");
}

#[test]
fn a_rewrite_that_re_chains_every_later_line_still_moves_the_head() {
    let (env, mut chain) = logged(6);
    assert!(chain.edit_line(2, |line| {
        line.insert("pairing".to_owned(), json!("p-forged"));
    }));
    assert!(chain.rechain_after(2));
    write_log(&env, "audit.jsonl", &chain.to_bytes());
    let entries = audit::read(&env.state_dir(), 1, 6).expect("reads");
    let head = audit::check_links(FIRST_PREV, &entries).expect("the links hold");
    let recorded = recorded_head(&env);
    assert_eq!(recorded.seq, 6);
    assert_ne!(head, recorded.head, "audit.head catches it");
}

#[test]
fn a_gap_in_seq_is_an_error() {
    let (env, chain) = logged(6);
    let whole = audit::read(&env.state_dir(), 1, 6).expect("reads");
    assert!(audit::check_links(FIRST_PREV, &whole).is_ok());
    let mut bytes = file_of(&chain, 1, 2);
    bytes.extend(file_of(&chain, 4, 6));
    write_log(&env, "audit.jsonl", &bytes);
    let read = audit::read(&env.state_dir(), 1, 6);
    let linked = read.and_then(|entries| audit::check_links(FIRST_PREV, &entries));
    assert!(linked.is_err());
}

#[test]
fn entries_out_of_order_or_repeated_do_not_link() {
    let (env, _chain) = logged(4);
    let mut entries = audit::read(&env.state_dir(), 1, 4).expect("reads");
    entries.swap(1, 2);
    assert!(audit::check_links(FIRST_PREV, &entries).is_err());
    let mut repeated = audit::read(&env.state_dir(), 1, 4).expect("reads");
    repeated.insert(2, repeated[1].clone());
    assert!(audit::check_links(FIRST_PREV, &repeated).is_err());
}

// ---------------------------------------------------------------------------
// A truncated tail
// ---------------------------------------------------------------------------

#[test]
fn a_truncated_tail_is_shorter_than_the_recorded_head() {
    let (env, mut chain) = logged(5);
    chain.truncate(3);
    write_log(&env, "audit.jsonl", &chain.to_bytes());
    let recorded = recorded_head(&env);
    assert_eq!(recorded.seq, 5);

    assert!(
        audit::read(&env.state_dir(), 1, recorded.seq).is_err(),
        "the recorded seq is no longer there"
    );
    let entries = audit::read(&env.state_dir(), 1, u64::MAX).expect("what is left reads");
    assert_eq!(entries.len(), 3);
    let head = audit::check_links(FIRST_PREV, &entries).expect("what is left links");
    assert_ne!(head, recorded.head);
}

#[test]
fn a_tail_cut_inside_a_line_is_an_error() {
    let (env, chain) = logged(4);
    assert!(audit::read(&env.state_dir(), 1, 4).is_ok());
    let mut bytes = file_of(&chain, 1, 4);
    bytes.truncate(bytes.len() - 20);
    write_log(&env, "audit.jsonl", &bytes);
    assert!(audit::read(&env.state_dir(), 1, 4).is_err());
}

// ---------------------------------------------------------------------------
// Rotation
// ---------------------------------------------------------------------------

#[test]
fn a_chain_walks_across_rotated_files() {
    let env = GateEnv::new().expect("env");
    let chain = chain_of(8);
    write_log(&env, "audit-1.jsonl", &file_of(&chain, 1, 3));
    write_log(&env, "audit-2.jsonl", &file_of(&chain, 4, 6));
    write_log(&env, "audit.jsonl", &file_of(&chain, 7, 8));
    let entries = audit::read(&env.state_dir(), 1, 8).expect("reads");
    let seqs: Vec<u64> = entries.iter().map(|entry| entry.seq).collect();
    assert_eq!(seqs, [1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(
        audit::check_links(FIRST_PREV, &entries).expect("links"),
        chain.head().1
    );
}

#[test]
fn a_log_that_continues_in_a_numbered_file_reads_the_same() {
    let env = GateEnv::new().expect("env");
    let chain = chain_of(6);
    write_log(&env, "audit.jsonl", &file_of(&chain, 1, 3));
    write_log(&env, "audit-1.jsonl", &file_of(&chain, 4, 6));
    let entries = audit::read(&env.state_dir(), 1, 6).expect("reads");
    assert_eq!(entries.len(), 6);
    assert_eq!(
        audit::check_links(FIRST_PREV, &entries).expect("links"),
        chain.head().1
    );
}

#[test]
fn files_are_ordered_by_seq_not_by_name() {
    let env = GateEnv::new().expect("env");
    let chain = chain_of(6);
    write_log(&env, "audit-2.jsonl", &file_of(&chain, 1, 2));
    write_log(&env, "audit-10.jsonl", &file_of(&chain, 3, 4));
    write_log(&env, "audit.jsonl", &file_of(&chain, 5, 6));
    let entries = audit::read(&env.state_dir(), 1, 6).expect("reads");
    let seqs: Vec<u64> = entries.iter().map(|entry| entry.seq).collect();
    assert_eq!(seqs, [1, 2, 3, 4, 5, 6]);
    assert!(audit::check_links(FIRST_PREV, &entries).is_ok());
}

#[test]
fn a_range_inside_one_rotated_file_reads_only_that_range() {
    let env = GateEnv::new().expect("env");
    let chain = chain_of(6);
    write_log(&env, "audit-1.jsonl", &file_of(&chain, 1, 3));
    write_log(&env, "audit.jsonl", &file_of(&chain, 4, 6));
    let entries = audit::read(&env.state_dir(), 2, 5).expect("reads");
    let seqs: Vec<u64> = entries.iter().map(|entry| entry.seq).collect();
    assert_eq!(seqs, [2, 3, 4, 5]);
}

#[test]
fn a_missing_rotated_file_is_a_gap() {
    let env = GateEnv::new().expect("env");
    let chain = chain_of(9);
    write_log(&env, "audit-1.jsonl", &file_of(&chain, 1, 3));
    write_log(&env, "audit.jsonl", &file_of(&chain, 7, 9));
    assert!(audit::read(&env.state_dir(), 7, 9).is_ok());
    assert!(audit::read(&env.state_dir(), 1, 9).is_err());
}

#[test]
fn a_rotated_file_present_twice_is_an_error() {
    let env = GateEnv::new().expect("env");
    let chain = chain_of(4);
    write_log(&env, "audit-1.jsonl", &file_of(&chain, 1, 4));
    assert!(audit::read(&env.state_dir(), 1, 4).is_ok());
    write_log(&env, "audit.jsonl", &file_of(&chain, 1, 4));
    assert!(audit::read(&env.state_dir(), 1, 4).is_err());
}

#[test]
fn a_line_edited_in_a_rotated_file_breaks_the_link_into_the_next_file() {
    let env = GateEnv::new().expect("env");
    let mut chain = chain_of(6);
    assert!(chain.edit_line(3, |line| {
        line.insert("pairing".to_owned(), json!("p-forged"));
    }));
    write_log(&env, "audit-1.jsonl", &file_of(&chain, 1, 3));
    write_log(&env, "audit.jsonl", &file_of(&chain, 4, 6));
    let entries = audit::read(&env.state_dir(), 1, 6).expect("reads");
    assert!(audit::check_links(FIRST_PREV, &entries).is_err());
}

#[test]
fn the_chain_head_reads_the_same_whole_or_in_two_files() {
    let (whole, chain) = logged(6);
    let split = GateEnv::new().expect("env");
    write_log(&split, "audit-1.jsonl", &file_of(&chain, 1, 2));
    write_log(&split, "audit.jsonl", &file_of(&chain, 3, 6));
    let head_of = |env: &GateEnv| {
        let entries = audit::read(&env.state_dir(), 1, 6).expect("reads");
        audit::check_links(FIRST_PREV, &entries).expect("links")
    };
    assert_eq!(head_of(&whole), head_of(&split));
    assert_eq!(head_of(&whole), recorded_head(&whole).head);
}
