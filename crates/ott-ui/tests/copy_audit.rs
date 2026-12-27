//! T5b regression guard: no internal spec/design-doc token may creep back
//! into user-facing UI copy.
//!
//! The T5a audit (`refactor/research/v0132_polish/COPY_AUDIT.md`) found 17
//! confirmed offenders — design directives, version tags, module paths, and
//! palette rules leaked into painted strings. This test walks every
//! `src/**/*.rs` file of `ott-ui` (excluding `*tests*` fixtures), strips
//! `//` / `/* */` comments with string-literal awareness, and fails on any
//! banned token so the cleanup cannot regress.
//!
//! `SET_ENABLED(` stays case-sensitive on purpose: the lowercase
//! `set_enabled(` is a real `AlertEngine` method call, while the banned
//! token is the upper-case config-API name that leaked into the alerts
//! drawer's rules note.

use std::fs;
use std::iter::Peekable;
use std::path::{Path, PathBuf};
use std::str::Chars;

/// Banned internal spec tokens (from COPY_AUDIT.md §4). The bool marks
/// case-sensitive matching; everything else matches case-insensitively
/// (the originals leaked in mixed case, e.g. "Kill disabled in POC" and
/// "(out of scope v1)").
const BANNED: [(&str, bool); 14] = [
    ("PER V1 RULES", false),
    ("VENDOR HEURISTIC", false),
    ("NEVER AVERAGED ACROSS", false),
    ("PER-FIELD, NEVER PER-VIEW", false),
    ("OVER-THE-TOP V3", false),
    ("OUT OF SCOPE V1", false),
    ("OTT-CORE NET_SOCKETS", false),
    ("IN POC", false),
    ("(TIER C)", false),
    ("FU6", false),
    ("NPT RULE", false),
    ("UNUSED IN THIS LANE", false),
    ("HERO EST", false),
    ("SET_ENABLED(", true),
];

/// Comment/string state carried across lines (block comments may span
/// lines; the string flags are defensive — plain strings never do).
#[derive(Default)]
struct ScanState {
    in_string: bool,
    escape: bool,
    block_depth: usize,
}

impl ScanState {
    /// Returns the visible (code + string-literal content) portion of one
    /// source line, updating the carried state.
    fn consume_line(&mut self, line: &str) -> String {
        let mut visible = String::new();
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if self.block_depth > 0 {
                self.consume_block(&mut chars, c);
            } else if self.in_string {
                self.consume_string(c, &mut visible);
            } else {
                self.consume_code(&mut chars, c, &mut visible);
            }
        }
        visible
    }

    /// Inside a `/* */` block comment: track nesting, consume delimiters.
    fn consume_block(&mut self, chars: &mut Peekable<Chars>, c: char) {
        match (c, chars.peek()) {
            ('/', Some('*')) => {
                self.block_depth += 1;
                chars.next();
            }
            ('*', Some('/')) => {
                self.block_depth -= 1;
                chars.next();
            }
            _ => {}
        }
    }

    /// Inside a string literal: keep the content visible (it is copy),
    /// honour `\` escapes so `\"` never ends the string.
    fn consume_string(&mut self, c: char, visible: &mut String) {
        if self.escape {
            self.escape = false;
            visible.push(c);
        } else if c == '\\' {
            self.escape = true;
            visible.push(c);
        } else if c == '"' {
            self.in_string = false;
            visible.push(c);
        } else {
            visible.push(c);
        }
    }

    /// Plain code: cut at `//` line comments, open `/* */` blocks, open
    /// string literals; everything else stays visible.
    fn consume_code(&mut self, chars: &mut Peekable<Chars>, c: char, visible: &mut String) {
        match (c, chars.peek()) {
            ('/', Some('/')) => {
                chars.next();
                // Drop the rest of the line (comment body included).
                chars.for_each(drop);
            }
            ('/', Some('*')) => {
                self.block_depth = 1;
                chars.next();
            }
            ('"', _) => {
                self.in_string = true;
                visible.push(c);
            }
            _ => visible.push(c),
        }
    }
}

/// One violation: `file:line: token — visible text`.
fn violation(file: &str, line: usize, token: &str, visible: &str) -> String {
    format!(
        "{file}:{line}: banned token {token:?} in: {}",
        visible.trim()
    )
}

/// Checks one visible line against every banned token.
fn check_line(file: &str, line: usize, visible: &str, violations: &mut Vec<String>) {
    if visible.trim().is_empty() {
        return;
    }
    let lower = visible.to_lowercase();
    for (token, case_sensitive) in BANNED {
        let hit = if case_sensitive {
            visible.contains(token)
        } else {
            lower.contains(&token.to_lowercase())
        };
        if hit {
            violations.push(violation(file, line, token, visible));
        }
    }
}

/// Scans `src` for banned tokens in code + string-literal content only.
/// Returns one entry per offending line.
fn scan_source(file: &str, src: &str) -> Vec<String> {
    let mut violations = Vec::new();
    let mut state = ScanState::default();
    for (idx, line) in src.split('\n').enumerate() {
        let visible = state.consume_line(line);
        check_line(file, idx + 1, &visible, &mut violations);
    }
    violations
}

/// Collects every `.rs` file under `dir`, skipping `*tests*` fixtures.
fn collect_sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            let is_fixture = path
                .components()
                .any(|c| c.as_os_str().to_string_lossy().contains("tests"));
            if !is_fixture {
                out.push(path);
            }
        }
    }
}

/// The guard proper: no banned spec token anywhere in `ott-ui`'s sources.
#[test]
fn no_banned_spec_tokens_in_ui_sources() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_sources(&src_dir, &mut files);
    assert!(
        files.len() > 50,
        "source walk found only {} .rs files under {} — the guard is not running",
        files.len(),
        src_dir.display()
    );
    let mut violations = Vec::new();
    for file in &files {
        let src =
            fs::read_to_string(file).unwrap_or_else(|e| panic!("read {}: {e}", file.display()));
        let rel = file
            .strip_prefix(src_dir.parent().unwrap())
            .unwrap_or(file)
            .display()
            .to_string();
        violations.extend(scan_source(&rel, &src));
    }
    assert!(
        violations.is_empty(),
        "banned internal spec tokens leaked into UI copy:\n{}",
        violations.join("\n")
    );
}

/// The scanner itself: string content (including URLs whose `//` must not
/// start a comment) is scanned; `//`, `//!` and `/* */` comments are not;
/// `SET_ENABLED(` is case-sensitive while the other tokens are not.
#[test]
fn scanner_flags_copy_but_ignores_comments() {
    let sample = concat!(
        "let note = \"HEALTH % IS A VENDOR HEURISTIC\"; // VENDOR HEURISTIC\n",
        "//! DOC COMMENT VENDOR HEURISTIC\n",
        "/* BLOCK COMMENT VENDOR HEURISTIC */\n",
        "let url = \"https://db-ip.com — OUT OF SCOPE V1 end\";\n",
        "engine.set_enabled(id, on); // SET_ENABLED( stays in a comment\n",
        "\"SET_ENABLED(ID), INSTANT.\"\n",
    );
    let hits = scan_source("sample.rs", sample);
    assert_eq!(
        hits.len(),
        3,
        "expected exactly 3 violations (lines 1, 4, 6), got {hits:?}"
    );
    assert!(
        hits[0].contains("VENDOR HEURISTIC") && hits[0].contains(":1:"),
        "{hits:?}"
    );
    assert!(
        hits[1].contains("OUT OF SCOPE V1") && hits[1].contains(":4:"),
        "{hits:?}"
    );
    assert!(
        hits[2].contains("SET_ENABLED(") && hits[2].contains(":6:"),
        "{hits:?}"
    );
}

/// A fully clean source produces zero violations (the lowercase
/// `set_enabled(` method call and innocuous copy pass).
#[test]
fn scanner_passes_clean_source() {
    let sample = concat!(
        "// VENDOR HEURISTIC in a comment is fine\n",
        "let note = \"HEALTH % IS A VENDOR ESTIMATE — THE STATUS CHIP IS THE CALL\";\n",
        "engine.set_enabled(id, enabled);\n",
        "let scope = \"per-app country / endpoints only\";\n",
    );
    assert!(scan_source("clean.rs", sample).is_empty());
}
