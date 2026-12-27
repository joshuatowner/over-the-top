//! P7 calm-lane app-side tests: the poller thread's calm-grid
//! deliveries apply on the next live frame — the UI thread only takes
//! immutable generations out of the slots (zero `/proc`, zero
//! provider-mutex touch during `update()`).

use super::tests::live_app;
use super::*;
use ott_core::TelemetryProvider as _;

/// The calm-lane deliveries apply on the next live frame — the
/// poller-side slots hand immutable generations to the UI thread with
/// zero provider-mutex touch: the host readings, the partition table +
/// Z/D counts and the socket table all land one frame after the store.
#[test]
fn live_calm_deliveries_apply_on_the_next_frame() {
    let (mut app, _cpu_log, _net_log) = live_app();
    // Fresh app: dormant host readings, empty partitions, zero rows.
    assert_eq!(app.host_readings, ott_core::HostReadings::default());
    assert!(app.disk_partitions.is_empty());
    assert!(app.global_net.rows().is_empty());

    let poller = app.poller.as_ref().expect("live poller");
    poller.calm_slots().store_host(ott_core::HostReadings {
        iowait_pct: Some(4.2),
        ..Default::default()
    });
    poller.calm_slots().store_disks(calm::CalmDisks {
        partitions: ott_core::MockTelemetryProvider::new().sample_disks(),
        proc_status: Some(ott_core::ProcStatusCounts {
            zombie: 3,
            d_state: 1,
        }),
    });
    poller
        .calm_slots()
        .store_socket(ott_core::MockTelemetryProvider::new().sample_socket_table());

    app.take_frame_snapshot();
    assert_eq!(app.host_readings.iowait_pct, Some(4.2));
    assert!(
        !app.disk_partitions.is_empty(),
        "the partition table landed"
    );
    assert_eq!(app.proc_status.map(|counts| counts.zombie), Some(3));
    assert_eq!(app.global_net.rows().len(), 18, "the socket table landed");
}
