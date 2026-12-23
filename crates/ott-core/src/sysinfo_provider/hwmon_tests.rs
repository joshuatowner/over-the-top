//! Fake-sysfs tests for the hwmon sensor picker (Linux-only code path).
use super::hwmon::*;
use std::fs;

/// Unique scratch directory for one test (process-id + name keeps
/// parallel test threads from colliding).
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("ott-hwmon-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create scratch dir");
    dir
}

fn write(dir: &std::path::Path, file: &str, content: &str) {
    fs::write(dir.join(file), content).expect("write fake sysfs file");
}

#[test]
fn prefers_tctl_label_over_first_input() {
    let dir = scratch("tctl");
    // temp1 is a plausible but unlabeled/other sensor listed first.
    write(&dir, "temp1_input", "55000");
    write(&dir, "temp1_label", "APEX");
    // temp2 carries the package label and must win.
    write(&dir, "temp2_input", "66500");
    write(&dir, "temp2_label", "Tctl");

    let c = pick_cpu_temp(&dir).expect("should find a sensor");
    assert!((c - 66.5).abs() < 1e-3, "expected Tctl 66.5 °C, got {c}");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn prefers_package_and_tdie_labels() {
    let dir = scratch("pkg");
    write(&dir, "temp1_input", "41000");
    write(&dir, "temp1_label", "Package id 0");
    let c = pick_cpu_temp(&dir).expect("package label wins");
    assert!((c - 41.0).abs() < 1e-3);

    write(&dir, "temp1_input", "47000");
    write(&dir, "temp1_label", "Tdie");
    let c = pick_cpu_temp(&dir).expect("tdie label wins");
    assert!((c - 47.0).abs() < 1e-3);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn falls_back_to_first_input_without_labels() {
    let dir = scratch("fallback");
    write(&dir, "temp1_input", "52000");
    write(&dir, "temp2_input", "61000");
    let c = pick_cpu_temp(&dir).expect("fallback to first input");
    assert!(
        (c - 52.0).abs() < 1e-3,
        "expected first input 52.0, got {c}"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn skips_unreadable_or_zero_sensors() {
    let dir = scratch("skip");
    // Zero value and garbage are skipped; the next readable sensor wins.
    write(&dir, "temp1_input", "0");
    write(&dir, "temp2_input", "not-a-number");
    write(&dir, "temp3_input", "58750");
    let c = pick_cpu_temp(&dir).expect("skips bad sensors");
    assert!((c - 58.75).abs() < 1e-3);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn missing_directory_is_none() {
    let dir = std::env::temp_dir().join("ott-hwmon-does-not-exist");
    assert!(pick_cpu_temp(&dir).is_none());
}
