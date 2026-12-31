//! F6b fixture tests: every pure resolver of [`super::expand`] pinned on
//! synthetic inputs — the repo's `tier_b`/`host_stats` discipline (the
//! collectors' OS glue degrades by construction; these pins carry the
//! grammar on every OS, the `battery/macos.rs` pattern).

use super::expand::{
    aggregate_cache_totals, format_mac, join_parts, shell_name, strip_exe_extension, terminal_from,
    zone_from_localtime_target, CacheEntry, TerminalEnv,
};

/// §4.1: the vendor+product pair joins with one space; a single part
/// passes through; both missing/blank degrade to `None` (row omit).
#[test]
fn join_parts_covers_the_dmi_pair_grammar() {
    assert_eq!(
        join_parts(Some("Dell Inc."), Some("OptiPlex 7090")).as_deref(),
        Some("Dell Inc. OptiPlex 7090")
    );
    // Single-part passthrough (macOS hw.model rides this shape).
    assert_eq!(
        join_parts(Some("MacBookPro18,3"), None).as_deref(),
        Some("MacBookPro18,3")
    );
    assert_eq!(join_parts(None, Some("7090")).as_deref(), Some("7090"));
    // Blank/whitespace parts drop; both gone → None.
    assert_eq!(
        join_parts(Some("  "), Some("OptiPlex")).as_deref(),
        Some("OptiPlex")
    );
    assert_eq!(join_parts(Some("Dell"), Some("")).as_deref(), Some("Dell"));
    assert_eq!(join_parts(None, None), None);
    assert_eq!(join_parts(Some(" "), Some("  ")), None);
}

/// One synthetic cache-sysfs entry (the `index*` directory's four files).
fn cache(level: u32, cache_type: char, size_kib: u64, shared: &str) -> CacheEntry {
    CacheEntry {
        level,
        cache_type,
        size_kib,
        shared_cpu_list: shared.to_string(),
    }
}

/// §4.2: the aggregation sums unique sharing groups per level — the
/// kernel enumerates a shared cache under every sharing CPU, so the
/// dedupe is what keeps a 4-core cluster's 1 MiB L2 from counting 4×.
#[test]
fn cache_aggregation_dedupes_sharing_groups() {
    // One 1 MiB L2 shared by CPUs 0-3 (appears under four cpu dirs) +
    // one 32 MiB L3 shared by all → L2 1 MiB, L3 32 MiB.
    let entries = vec![
        cache(2, 'U', 1024, "0-3"),
        cache(2, 'U', 1024, "0-3"),
        cache(2, 'U', 1024, "0-3"),
        cache(2, 'U', 1024, "0-3"),
        cache(3, 'U', 32_768, "0-3"),
        cache(3, 'U', 32_768, "0-3"),
    ];
    let (l2, l3) = aggregate_cache_totals(&entries);
    assert_eq!(l2, Some(1024 * 1024));
    assert_eq!(l3, Some(32 * 1024 * 1024));
}

/// §4.2: heterogeneous (big.LITTLE) machines sum honestly across their
/// distinct sharing groups; L1 never rides the row.
#[test]
fn cache_aggregation_sums_heterogeneous_groups_and_drops_l1() {
    let entries = vec![
        // Two 512 KiB L2 clusters (4+4 cores).
        cache(2, 'U', 512, "0-3"),
        cache(2, 'U', 512, "4-7"),
        // Separate L2 data/instruction at the same level: both count.
        cache(2, 'D', 256, "0-3"),
        cache(2, 'I', 256, "0-3"),
        // One shared L3.
        cache(3, 'U', 2048, "0-7"),
        // L1d/L1i: ignored (the value budget).
        cache(1, 'D', 32, "0-3"),
        cache(1, 'I', 32, "0-3"),
    ];
    let (l2, l3) = aggregate_cache_totals(&entries);
    assert_eq!(l2, Some((512 + 512 + 256 + 256) * 1024));
    assert_eq!(l3, Some(2 * 1024 * 1024));
}

/// §4.2: no cache sysfs (VMs/containers) or zero sizes degrade to the
/// honest `(None, None)` — never a fabricated zero.
#[test]
fn cache_aggregation_degrades_to_none() {
    assert_eq!(aggregate_cache_totals(&[]), (None, None));
    let zero_l2 = vec![cache(2, 'U', 0, "0-3")];
    assert_eq!(aggregate_cache_totals(&zero_l2), (None, None));
    let l3_only = vec![cache(3, 'U', 1024, "0-3")];
    assert_eq!(aggregate_cache_totals(&l3_only), (None, Some(1024 * 1024)));
}

/// §4.4: the `zoneinfo/` suffix resolver — both wild zoneinfo roots
/// (Linux `/usr/share/zoneinfo`, macOS `/var/db/timezone/zoneinfo`),
/// relative and absolute symlink targets; no `zoneinfo/` component (the
/// hard-linked-copy case) degrades to `None`.
#[test]
fn zone_suffix_resolver_covers_both_zoneinfo_roots() {
    assert_eq!(
        zone_from_localtime_target("/usr/share/zoneinfo/Europe/Berlin").as_deref(),
        Some("Europe/Berlin")
    );
    assert_eq!(
        zone_from_localtime_target("/var/db/timezone/zoneinfo/America/New_York").as_deref(),
        Some("America/New_York")
    );
    // Relative readlink targets resolve through the same suffix.
    assert_eq!(
        zone_from_localtime_target("../usr/share/zoneinfo/Etc/UTC").as_deref(),
        Some("Etc/UTC")
    );
    // The LAST zoneinfo/ component wins (nested paths stay honest).
    assert_eq!(
        zone_from_localtime_target("/zoneinfo/usr/share/zoneinfo/Europe/Paris").as_deref(),
        Some("Europe/Paris")
    );
    // Hard-linked copy without a zoneinfo path → None (no tzfile parse).
    assert_eq!(zone_from_localtime_target("/etc/zonefile-copy"), None);
    assert_eq!(zone_from_localtime_target(""), None);
    // A zoneinfo/ component with nothing after it is blank → None.
    assert_eq!(zone_from_localtime_target("/usr/share/zoneinfo/"), None);
}

/// §4.5: the shell basename ladder — Unix splits on `/`, Windows on both
/// separators and strips the `.exe` extension case-insensitively.
#[test]
fn shell_name_basename_ladder() {
    assert_eq!(
        shell_name(Some("/usr/bin/zsh"), false).as_deref(),
        Some("zsh")
    );
    assert_eq!(
        shell_name(Some("/bin/bash"), false).as_deref(),
        Some("bash")
    );
    assert_eq!(
        shell_name(Some(r"C:\Windows\System32\cmd.exe"), true).as_deref(),
        Some("cmd")
    );
    assert_eq!(
        shell_name(Some(r"C:\Windows\System32\CMD.EXE"), true).as_deref(),
        Some("CMD")
    );
    // Forward slashes on Windows too.
    assert_eq!(
        shell_name(Some("C:/Windows/powershell.exe"), true).as_deref(),
        Some("powershell")
    );
    // No extension on Windows: unchanged.
    assert_eq!(shell_name(Some("pwsh"), true).as_deref(), Some("pwsh"));
    // Blank/missing → None (the env rung is the zero-FFI floor).
    assert_eq!(shell_name(None, false), None);
    assert_eq!(shell_name(Some("   "), false), None);
    assert_eq!(shell_name(Some("/"), false), None);
}

/// §4.5: the `.exe` strip is exactly four case-insensitive characters.
#[test]
fn strip_exe_extension_boundaries() {
    assert_eq!(strip_exe_extension("cmd.exe"), "cmd");
    assert_eq!(strip_exe_extension("cmd.ExE"), "cmd");
    assert_eq!(strip_exe_extension("exe"), "exe");
    assert_eq!(strip_exe_extension(".exe"), "");
    assert_eq!(strip_exe_extension("shell.exe.bak"), "shell.exe.bak");
}

/// The full six-rung ladder env (all blank — the desktop-launch default).
fn empty_env() -> TerminalEnv {
    TerminalEnv {
        term_program: None,
        wt_session: None,
        terminal_emulator: None,
        kitty_window_id: None,
        alacritty_window_id: None,
        alacritty_log: None,
    }
}

/// §4.6 rung 1: `$TERM_PROGRAM` known map + verbatim pass-through.
#[test]
fn terminal_ladder_term_program_rung() {
    let mut env_vars = empty_env();
    env_vars.term_program = Some("iTerm.app".to_string());
    assert_eq!(terminal_from(&env_vars).as_deref(), Some("iTerm2"));
    env_vars.term_program = Some("Apple_Terminal".to_string());
    assert_eq!(terminal_from(&env_vars).as_deref(), Some("Terminal"));
    env_vars.term_program = Some("vscode".to_string());
    assert_eq!(terminal_from(&env_vars).as_deref(), Some("VS Code"));
    // Unknown values pass through verbatim (what the env reports).
    env_vars.term_program = Some("KittyTerrapin".to_string());
    assert_eq!(terminal_from(&env_vars).as_deref(), Some("KittyTerrapin"));
    // Blank values skip the rung.
    env_vars.term_program = Some("   ".to_string());
    assert_eq!(terminal_from(&env_vars), None);
}

/// §4.6 rungs 2–5 in ladder order: `$WT_SESSION`, the JetBrains
/// emulator sentinel, `$KITTY_WINDOW_ID`, `$ALACRITTY_*`.
#[test]
fn terminal_ladder_remaining_rungs_in_order() {
    let mut env_vars = empty_env();
    env_vars.wt_session = Some("guid".to_string());
    assert_eq!(
        terminal_from(&env_vars).as_deref(),
        Some("Windows Terminal")
    );
    // Rung 1 outranks rung 2 when both are set.
    env_vars.term_program = Some("WezTerm".to_string());
    assert_eq!(terminal_from(&env_vars).as_deref(), Some("WezTerm"));
    env_vars.term_program = None;
    env_vars.wt_session = None;

    env_vars.terminal_emulator = Some("JetBrains-JediTerm".to_string());
    assert_eq!(terminal_from(&env_vars).as_deref(), Some("JetBrains"));
    // A different emulator value is NOT the JetBrains sentinel.
    env_vars.terminal_emulator = Some("JetBrains-Other".to_string());
    assert_eq!(terminal_from(&env_vars), None);
    env_vars.terminal_emulator = None;

    env_vars.kitty_window_id = Some("1".to_string());
    assert_eq!(terminal_from(&env_vars).as_deref(), Some("kitty"));
    env_vars.kitty_window_id = None;

    env_vars.alacritty_window_id = Some("1".to_string());
    assert_eq!(terminal_from(&env_vars).as_deref(), Some("Alacritty"));
    env_vars.alacritty_window_id = None;
    env_vars.alacritty_log = Some("/tmp/alu".to_string());
    assert_eq!(terminal_from(&env_vars).as_deref(), Some("Alacritty"));
}

/// §4.6: `$TERM` alone is not a source (tmux/screen mux it into noise) —
/// the ladder simply has no rung for it; all-blank env → `None`.
#[test]
fn terminal_ladder_degrades_without_env() {
    assert_eq!(terminal_from(&empty_env()), None);
}

/// §4.10: the MAC formatter — lowercase colon hex, the all-zero
/// (unspecified) virtual-interface case degrades to `None`.
#[test]
fn format_mac_filters_unspecified() {
    assert_eq!(
        format_mac([0x02, 0xab, 0xcd, 0xef, 0x01, 0x42]).as_deref(),
        Some("02:ab:cd:ef:01:42")
    );
    // Broadcast-ish high bytes keep the two-digit grammar.
    assert_eq!(
        format_mac([0xff, 0x10, 0x00, 0x00, 0x00, 0x01]).as_deref(),
        Some("ff:10:00:00:00:01")
    );
    // Tunnels report all-zero → None (row omitted).
    assert_eq!(format_mac([0, 0, 0, 0, 0, 0]), None);
}
