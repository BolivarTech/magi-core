// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

//! The default-mode report, pinned byte for byte against what 4.2.0 produced.
//!
//! The goldens were captured on the 4.2.0 tree, before the dispatcher was rebuilt. Since 5.0.0 the
//! comparison goes through `REPORT_TRANSFORMS`: the single table of changes the migration guide
//! declares to the serialized report. A difference that is not in the table turns the test red.
#![cfg(feature = "test-utils")]

use std::sync::Arc;

use magi_core::prelude::*;
use magi_core::rotation::FallbackPool;
use magi_core::test_support::{Beh, RoutingMockProvider, ScriptProvider};
use magi_core::verdict_markers::{VERDICT_CLOSE, VERDICT_OPEN};

/// Read at RUN time, not with `include_str!`: the capture test below lives in this same file and has
/// to compile before the goldens exist.
fn golden(file: &str) -> String {
    let path = format!("{}/tests/fixtures/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("golden {path} missing: {e}"))
}
const PLAIN_GOLDEN: &str = "report_golden_4_2_0_plain.json";
const ROTATING_GOLDEN: &str = "report_golden_4_2_0_rotating.json";
// The failure pair: the collection paths the refactor rebuilds.
const PLAIN_FAILED_GOLDEN: &str = "report_golden_4_2_0_plain_failed_seat.json";
const ROTATING_ROTATED_GOLDEN: &str = "report_golden_4_2_0_rotating_rotated_seat.json";
/// Caspar's completions in the rotated-seat run, by model, as 4.2.0 made
/// them (measured at capture). A refactor that adds or drops an attempt changes this list first.
const ROTATED_CASPAR_ATTEMPTS: &[&str] = &["caspar-garbled", "caspar-garbled", "p-zhipu"];

/// Every golden, with the run that produces it. The capture iterates this one list, so a golden
/// added here is captured with the others; each comparison test names its own pair.
const GOLDENS: [(GoldenPath, &str); 4] = [
    (GoldenPath::Plain, PLAIN_GOLDEN),
    (GoldenPath::Rotating, ROTATING_GOLDEN),
    (GoldenPath::PlainSeatFails, PLAIN_FAILED_GOLDEN),
    (GoldenPath::RotatingSeatRotates, ROTATING_ROTATED_GOLDEN),
];

/// One change the migration guide declares to the serialized `MagiReport`.
struct KeyRename {
    from: &'static str,
    to: &'static str,
    occurrences: usize,
}

/// THE table: every change the migration guide declares to the serialized report. Each golden holds
/// one `ConsensusResult`, so the renamed summary key occurs once per golden.
const REPORT_TRANSFORMS: &[KeyRename] = &[KeyRename {
    from: "majority_summary",
    to: "emitted_side_summary",
    occurrences: 1,
}];

#[derive(Clone, Copy)]
enum GoldenPath {
    Plain,
    Rotating,
    /// No pool; Caspar fails with `Network`. Two verdicts.
    PlainSeatFails,
    /// Pool of one; Caspar answers unparseable blocks and rotates.
    RotatingSeatRotates,
}

fn verdict(agent: &str, verdict: &str, confidence: f64, finding: &str) -> String {
    format!(
        "{VERDICT_OPEN}\n{{\"agent\":\"{agent}\",\"verdict\":\"{verdict}\",\"confidence\":{confidence},\
         \"summary\":\"s-{agent}\",\"reasoning\":\"r-{agent}\",\"recommendation\":\"rec-{agent}\",\
         \"findings\":[{finding}]}}\n{VERDICT_CLOSE}"
    )
}

async fn golden_run(path: GoldenPath) -> MagiReport {
    let routing = Arc::new(
        RoutingMockProvider::new()
            .with_agent_responses(AgentName::Melchior, vec![Ok(verdict("melchior", "approve", 0.9,
                r#"{"severity":"info","title":"Naming","detail":"rename x"}"#))])
            .with_agent_responses(AgentName::Balthasar, vec![Ok(verdict("balthasar", "conditional", 0.8,
                r#"{"severity":"warning","title":"Missing test","detail":"add one"}"#))])
            .with_agent_responses(AgentName::Caspar, vec![Ok(verdict("caspar", "reject", 0.7,
                r#"{"severity":"critical","title":"Overflow","detail":"checked_add","file":"src/a.rs","line":7}"#))]),
    );
    let p = routing as Arc<dyn LlmProvider>;
    // In the failure pair Caspar gets its own scripted provider;
    // its last behavior repeats, so every attempt (and every retry 4.2.0 makes) fails the same way.
    let caspar: Arc<dyn LlmProvider> = match path {
        GoldenPath::PlainSeatFails => ScriptProvider::new("caspar-down", vec![Beh::Network]),
        GoldenPath::RotatingSeatRotates => {
            ScriptProvider::new("caspar-garbled", vec![Beh::BadJson])
        }
        GoldenPath::Plain | GoldenPath::Rotating => Arc::clone(&p),
    };
    let mut builder = MagiBuilder::new(Arc::clone(&p))
        .with_agent(AgentName::Melchior, Arc::clone(&p), Lineage::new("alibaba"))
        .with_agent(
            AgentName::Balthasar,
            Arc::clone(&p),
            Lineage::new("moonshot"),
        )
        .with_agent(AgentName::Caspar, caspar, Lineage::new("deepseek"));
    if let GoldenPath::Rotating | GoldenPath::RotatingSeatRotates = path {
        builder = builder.with_fallback_pool(
            FallbackPool::builder()
                .push(
                    ScriptProvider::new("p-zhipu", vec![Beh::Ok]),
                    Lineage::new("zhipu"),
                )
                .build(),
        );
    }
    let magi = builder.build().expect("the golden trio must build");
    magi.analyze(&Mode::CodeReview, "fn main() {}")
        .await
        .expect("the golden run has no failure")
}

/// Applies the declared key renames to a golden, textually and in place.
///
/// Each row replaces every `"<from>":` token with `"<to>":` and panics unless the number of
/// occurrences is exactly the declared one. The substitution is textual on purpose: a renamed field
/// keeps its position in serde's output, so the result stays comparable byte for byte (re-serializing
/// a `serde_json::Value` would reorder keys).
///
/// The input must be compact `serde_json::to_string` output. There every quote inside a value is
/// escaped, so the token can only match at a key position; input with spaces after `:` never matches
/// and the count check fails loudly.
///
/// # Panics
///
/// When a row's occurrence count differs from `occurrences` (test-only helper).
fn apply_report_transforms(golden: &str, table: &[KeyRename]) -> String {
    table.iter().fold(golden.to_string(), |acc, row| {
        let from = format!("\"{}\":", row.from);
        let to = format!("\"{}\":", row.to);
        let found = acc.matches(&from).count();
        assert_eq!(
            found, row.occurrences,
            "declared {} occurrence(s) of \"{}\", found {found}",
            row.occurrences, row.from
        );
        acc.replace(&from, &to)
    })
}

#[tokio::test]
async fn the_default_plain_report_matches_the_4_2_0_golden() {
    let report = golden_run(GoldenPath::Plain).await;
    let actual = serde_json::to_string(&report).unwrap();
    assert_eq!(
        actual,
        apply_report_transforms(golden(PLAIN_GOLDEN).trim_end(), REPORT_TRANSFORMS)
    );
}

#[tokio::test]
async fn the_default_rotating_report_matches_the_4_2_0_golden() {
    let report = golden_run(GoldenPath::Rotating).await;
    let actual = serde_json::to_string(&report).unwrap();
    assert_eq!(
        actual,
        apply_report_transforms(golden(ROTATING_GOLDEN).trim_end(), REPORT_TRANSFORMS)
    );
}

/// A failed seat's cause, completions and extraction record,
/// byte for byte: the part of the report the dispatcher refactor actually rebuilds.
#[tokio::test]
async fn a_plain_run_with_a_failed_seat_matches_the_4_2_0_golden() {
    let report = golden_run(GoldenPath::PlainSeatFails).await;
    // Precondition, so the golden cannot silently pin a run that did not fail where it should.
    assert!(
        report.failed_agents.contains_key(&AgentName::Caspar),
        "{:?}",
        report.failed_agents
    );
    assert_eq!(report.agents.len(), 2);
    let actual = serde_json::to_string(&report).unwrap();
    assert_eq!(
        actual,
        apply_report_transforms(golden(PLAIN_FAILED_GOLDEN).trim_end(), REPORT_TRANSFORMS)
    );
}

/// A rotated seat's chain, extraction failures and
/// completions, byte for byte.
#[tokio::test]
async fn a_rotating_run_with_a_rotated_seat_matches_the_4_2_0_golden() {
    let report = golden_run(GoldenPath::RotatingSeatRotates).await;
    assert_eq!(report.rotations[&AgentName::Caspar].model_used, "p-zhipu");
    assert_eq!(report.agents.len(), 3);
    // The attempt count, explicit: the byte comparison below would catch a
    // change, but this line names it. Caspar's chain is the garbled model's attempts, then the fallback's.
    let models: Vec<&str> = report.completions[&AgentName::Caspar]
        .iter()
        .map(|r| r.model.as_str())
        .collect();
    assert_eq!(
        models, ROTATED_CASPAR_ATTEMPTS,
        "Caspar's attempts, in order"
    );
    let actual = serde_json::to_string(&report).unwrap();
    assert_eq!(
        actual,
        apply_report_transforms(
            golden(ROTATING_ROTATED_GOLDEN).trim_end(),
            REPORT_TRANSFORMS
        )
    );
}

#[test]
fn a_key_rename_replaces_every_declared_occurrence_in_place() {
    let table = [KeyRename {
        from: "a",
        to: "b",
        occurrences: 2,
    }];
    assert_eq!(
        apply_report_transforms(r#"{"a":1,"x":{"a":2},"aa":3}"#, &table),
        r#"{"b":1,"x":{"b":2},"aa":3}"#
    );
}

#[test]
#[should_panic(expected = "declared 1 occurrence(s) of \"a\"")]
fn a_key_rename_with_a_wrong_count_is_refused() {
    let table = [KeyRename {
        from: "a",
        to: "b",
        occurrences: 1,
    }];
    let _ = apply_report_transforms(r#"{"a":1,"x":{"a":2}}"#, &table);
}

/// In compact serde_json output every quote inside a value
/// is escaped, so `"a":` can only sit at a key position. A value carrying the key's text, escaped or
/// not, must come through untouched and must not count towards `occurrences`.
#[test]
fn a_key_rename_never_touches_the_token_inside_a_string_value() {
    // The value holds the key's text, quotes and colon included; serde_json escapes the quotes.
    let note = format!("say {q}a{q}: here", q = char::from(0x22_u8)); // the double quote
    // A value EQUAL to the key's name is the one place `"a"` appears unescaped outside a key, so a
    // rename that drops the `:` from both the token and the replacement would pass without it.
    let input = serde_json::json!({ "a": 1, "note": note.clone(), "tag": "a" }).to_string();
    let expected = serde_json::json!({ "b": 1, "note": note, "tag": "a" }).to_string();
    let table = [KeyRename {
        from: "a",
        to: "b",
        occurrences: 1,
    }];
    assert_eq!(apply_report_transforms(&input, &table), expected);
}

#[test]
fn migration_guide_names_every_report_transformation() {
    let guide = include_str!("../docs/migration-v5.0.md");
    for KeyRename {
        from: old, to: new, ..
    } in REPORT_TRANSFORMS
    {
        assert!(
            guide.contains(&format!("`{old}` → `{new}`")),
            "guide omits {old} -> {new}"
        );
    }
}

#[test]
fn every_report_key_change_in_the_guide_is_in_the_transform_table() {
    let guide = include_str!("../docs/migration-v5.0.md");
    let section = guide
        .split("### Report JSON keys")
        .nth(1)
        .expect("the guide has a `### Report JSON keys` section");
    let section = section.split("\n#").next().unwrap_or(section);
    let mut named = 0;
    for line in section.lines() {
        let Some((left, right)) = line.split_once(" → ") else {
            continue;
        };
        let old = left
            .rsplit('`')
            .nth(1)
            .expect("the old key is in backticks");
        let new = right
            .split('`')
            .nth(1)
            .expect("the new key is in backticks");
        assert!(
            REPORT_TRANSFORMS
                .iter()
                .any(|t| t.from == old && t.to == new),
            "the guide names {old} -> {new}, REPORT_TRANSFORMS does not"
        );
        named += 1;
    }
    assert_eq!(
        named,
        REPORT_TRANSFORMS.len(),
        "guide and table name a different number of key changes"
    );
}

/// Writes the four goldens. Run ONCE, on the 4.2.0 tree; refuses to overwrite an existing file, so
/// re-running it after the refactor cannot quietly re-baseline what it exists to pin.
///
/// All or nothing: every run is produced first, and if ANY golden already
/// exists nothing is written, so a half-captured set cannot be completed by a later re-run on a
/// different tree.
#[tokio::test]
#[ignore = "captures the 4.2.0 goldens; run once at the baseline"]
async fn capture_the_4_2_0_goldens() {
    let dir = format!("{}/tests/fixtures", env!("CARGO_MANIFEST_DIR"));
    let mut captured = Vec::with_capacity(GOLDENS.len());
    for (path, file) in GOLDENS {
        captured.push((
            file,
            serde_json::to_string(&golden_run(path).await).unwrap(),
        ));
    }
    let present: Vec<&str> = GOLDENS
        .iter()
        .map(|(_, file)| *file)
        .filter(|file| std::path::Path::new(&format!("{dir}/{file}")).exists())
        .collect();
    assert!(
        present.is_empty(),
        "goldens already exist, nothing was written: {present:?}"
    );
    for (file, json) in captured {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(format!("{dir}/{file}"))
            .expect("a golden appeared while capturing: it is never overwritten");
        std::io::Write::write_all(&mut f, json.as_bytes()).unwrap();
    }
}
