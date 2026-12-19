// Author: Julian Bolivar
// Version: 5.0.0
// Date: 2026-12-19

const MSRV: &str = "1.100.0";

fn read(rel: &str) -> String {
    std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(rel)).unwrap()
}

/// Lines equal to `needle` after trimming; `str::lines` drops a trailing `\r`.
fn count_lines(text: &str, needle: &str) -> usize {
    text.lines().filter(|l| l.trim() == needle).count()
}

#[test]
fn every_msrv_declaration_names_the_same_toolchain() {
    assert_eq!(env!("CARGO_PKG_RUST_VERSION"), MSRV);
    let line = format!("toolchain: \"{MSRV}\"");
    assert_eq!(count_lines(&read(".github/workflows/ci.yml"), &line), 4);
    assert_eq!(
        count_lines(&read(".github/workflows/release.yml"), &line),
        3
    );
    assert!(read("README.md").contains(&format!("requires **Rust {MSRV}+**")));
    // Deliberately blanket: a forgotten `1.91` anywhere in these four files is the defect this
    // catches. Narrow it to the declaration lines the first time it fires on a legitimate mention.
    for f in [
        ".github/workflows/ci.yml",
        ".github/workflows/release.yml",
        "README.md",
        "Cargo.toml",
    ] {
        assert!(!read(f).contains("1.91"), "{f} still names the old MSRV");
    }
}

#[test]
fn crlf_text_counts_the_same_declarations() {
    let lf = "a\n  toolchain: \"1.100.0\"\nb\n";
    let line = "toolchain: \"1.100.0\"";
    assert_eq!(
        count_lines(lf, line),
        count_lines(&lf.replace('\n', "\r\n"), line)
    );
    assert_eq!(count_lines(lf, line), 1);
}
