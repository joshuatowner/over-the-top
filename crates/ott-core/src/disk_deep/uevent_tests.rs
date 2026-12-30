//! DF5: pure `PARTNAME` parser tests — the host-verified uevent shape
//! (kernel 7.3, `cat -A` on `sda1`) plus the degrade grammar. No fixture
//! farm needed: the parser is pure `&str` code; the scan integration
//! rides `sysfs_tests`.

use super::uevent::partname_from_uevent;

/// The host's exact `sda1` uevent blob (LF-terminated, `PARTNAME`
/// between `PARTN` and `PARTUUID`).
const HOST_UEVENT: &str = "MAJOR=8\nMINOR=1\nDEVNAME=sda1\nDEVTYPE=partition\n\
DISKSEQ=1\nPARTN=1\nPARTNAME=Microsoft reserved partition\n\
PARTUUID=1a7d7809-7113-4c8f-873a-43712ab6ed9b\n";

#[test]
fn partname_reads_the_host_uevent_shape() {
    assert_eq!(
        partname_from_uevent(HOST_UEVENT).as_deref(),
        Some("Microsoft reserved partition")
    );
    // The key's position varies (GPT name order is not contractual) —
    // a leading/partition-late key parses identically.
    let shuffled = "PARTUUID=abc\nPARTNAME=Basic data partition\nPARTN=2\n";
    assert_eq!(
        partname_from_uevent(shuffled).as_deref(),
        Some("Basic data partition")
    );
}

#[test]
fn partname_trims_and_degrades_per_field() {
    // A stray trailing space / CRLF never leaks into the name.
    assert_eq!(
        partname_from_uevent("PARTNAME=Linux filesystem \r\n").as_deref(),
        Some("Linux filesystem")
    );
    // No key, empty value, whitespace-only value → `None` (never blank).
    assert_eq!(
        partname_from_uevent("DEVNAME=sda1\nDEVTYPE=partition\n"),
        None
    );
    assert_eq!(partname_from_uevent("PARTNAME=\nPARTN=1\n"), None);
    assert_eq!(partname_from_uevent("PARTNAME=   \n"), None);
    assert_eq!(partname_from_uevent(""), None);
    // Junk lines around the key are ignored; the FIRST key wins.
    let two = "PARTNAME=first\nPARTNAME=second\n";
    assert_eq!(partname_from_uevent(two).as_deref(), Some("first"));
    // A prefixed key is not the key (`XPARTNAME=` / lowercase miss).
    assert_eq!(partname_from_uevent("XPARTNAME=nope\n"), None);
    assert_eq!(partname_from_uevent("partname=nope\n"), None);
}
