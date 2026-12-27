//! WF1: the `ott-core::net_wifi` data contract (WIFI_FEASIBILITY §1.2,
//! TASKS WF1) — zero-shell, zero-dep, UI-free radio telemetry types.
//!
//! Every field is an honest `Option`: the kernel only fills what the
//! driver reports (survey fill is driver-dependent, SSID rides only for
//! an association, the scan lane is a **cache** — never a live sweep).
//! Units are labelled per WIFI_FEASIBILITY §0 iron rule 1: signal is
//! true dBm (Linux), bitrates Mbps, survey times ms.

/// Frequency band of an 802.11 channel (WIFI_FEASIBILITY §1.2: derived
/// from the center frequency, never from a driver string).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WifiBand {
    /// 2.4 GHz (2400–2500 MHz).
    Ghz2_4,
    /// 5 GHz (4900–5924 MHz, incl. the 4.9 GHz public-safety sliver).
    Ghz5,
    /// 6 GHz (5925–7125 MHz, 6E/6 GHz Wi-Fi).
    Ghz6,
}

impl WifiBand {
    /// The bar label for the UI (`2.4` / `5` / `6` GHz chips).
    pub fn label(self) -> &'static str {
        match self {
            Self::Ghz2_4 => "2.4",
            Self::Ghz5 => "5",
            Self::Ghz6 => "6",
        }
    }
}

/// One resolved 802.11 channel (number + band), from a center frequency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct WifiChannel {
    /// The channel number (1–14 @2.4 G, 36–177+ @5 G, 1–233 @6 G).
    pub number: u32,
    /// The band the frequency falls in.
    pub band: WifiBand,
}

/// Channel width in MHz (from `nl80211_chan_width` — WIFI_FEASIBILITY
/// §1.2: the `b1` tab's `CHANNEL` row prints `36 · 5180 MHz · 80 MHz`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WifiChannelWidth {
    /// 20 MHz (incl. 20-NoHT).
    Mhz20,
    /// 40 MHz (802.11n).
    Mhz40,
    /// 80 MHz (802.11ac).
    Mhz80,
    /// 160 MHz (802.11ac, incl. 80+80).
    Mhz160,
    /// 320 MHz (802.11be).
    Mhz320,
    /// 5 MHz (802.11p / public safety).
    Mhz5,
    /// 10 MHz (802.11p / public safety).
    Mhz10,
}

impl WifiChannelWidth {
    /// The width in MHz (the UI label unit).
    pub fn mhz(self) -> u32 {
        match self {
            Self::Mhz20 => 20,
            Self::Mhz40 => 40,
            Self::Mhz80 => 80,
            Self::Mhz160 => 160,
            Self::Mhz320 => 320,
            Self::Mhz5 => 5,
            Self::Mhz10 => 10,
        }
    }
}

/// The interface kind (`nl80211_iftype`; the hub's radio lane cares
/// about STATION, the rest are reported honestly but not acted on).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WifiIfType {
    /// Managed client (the laptop's own Wi-Fi lane).
    Station,
    /// Access point mode.
    Ap,
    /// Monitor mode.
    Monitor,
    /// Mesh point.
    MeshPoint,
    /// P2P client / group owner / device.
    P2p,
    /// Any other `nl80211` interface type (ADHOC, WDS, OCB, NAN, …).
    Other(u8),
}

/// Security class of one BSS, parsed conservatively from the beacon/probe
/// information elements (RSN tag 48 / WPA tag 221). `Unknown` when the
/// driver handed over no IEs at all — never a fabricated `OPEN`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WifiSecurity {
    /// Open (no RSN and no WPA IE in the IEs).
    Open,
    /// Legacy WPA (WPA IE, no RSN).
    Wpa,
    /// WPA2-era RSN (classic AKMs only, no SAE).
    Wpa2,
    /// WPA3-personal RSN (SAE AKM only).
    Wpa3,
    /// Transition-mode RSN (classic AKMs + SAE).
    Wpa2Wpa3,
    /// An RSN IE with AKM selectors this parser does not classify.
    RsnOther,
    /// No information elements at all (hidden / driver-silent).
    Unknown,
}

/// The association identity of one interface (`GET_INTERFACE`: SSID and
/// frequency ride only while the driver reports an association).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WifiAssociation {
    /// The connected SSID; `None` when hidden or unassociated.
    pub ssid: Option<String>,
    /// Center frequency in MHz; `None` when the driver reports none.
    pub freq_mhz: Option<u32>,
    /// Resolved channel from [`freq_mhz`](Self::freq_mhz).
    pub channel: Option<WifiChannel>,
    /// Channel width (802.11n+); `None` when the driver reports none.
    pub width: Option<WifiChannelWidth>,
}

/// One station's live stats (`GET_STATION` — WIFI_FEASIBILITY §1.2).
#[derive(Debug, Clone, PartialEq)]
pub struct WifiStationStats {
    /// The peer MAC (the AP's BSSID on a managed interface).
    pub bssid: Option<[u8; 6]>,
    /// Last-PPDU signal in dBm (`STA_INFO_SIGNAL`, u8-wrapped s8).
    pub signal_dbm: Option<i8>,
    /// Averaged signal in dBm (`STA_INFO_SIGNAL_AVG`).
    pub signal_avg_dbm: Option<i8>,
    /// Current unicast TX rate in Mbps (nested rate info).
    pub tx_bitrate_mbps: Option<f64>,
    /// Current unicast RX rate in Mbps (nested rate info).
    pub rx_bitrate_mbps: Option<f64>,
    /// Total TX retries (MPDUs) — never the `/proc/net/wireless`
    /// mislabelled "retry" column (WIFI_FEASIBILITY §1.3).
    pub tx_retries: Option<u32>,
    /// Total TX-failed MPDUs.
    pub tx_failed: Option<u32>,
    /// Beacon-loss count.
    pub beacon_loss: Option<u32>,
    /// Time since (re)connection, ms (`STA_INFO_CONNECTED_TIME`).
    pub connected_time_ms: Option<u64>,
    /// Cumulative RX bytes.
    pub rx_bytes: Option<u64>,
    /// Cumulative TX bytes.
    pub tx_bytes: Option<u64>,
}

/// One channel's survey row (`GET_SURVEY` — driver-dependent, so every
/// field is `Option`; an absent field is `NO SURVEY DATA`, never zero).
#[derive(Debug, Clone, PartialEq)]
pub struct WifiSurveyEntry {
    /// Channel center frequency in MHz.
    pub freq_mhz: u32,
    /// Resolved channel from [`freq_mhz`](Self::freq_mhz).
    pub channel: Option<WifiChannel>,
    /// Noise floor in dBm (`SURVEY_INFO_NOISE`, u8-wrapped s8).
    pub noise_dbm: Option<i8>,
    /// Whether the radio is currently on this channel.
    pub in_use: bool,
    /// Time the radio spent on/with this channel, ms (cumulative).
    pub time_ms: Option<u64>,
    /// Time the primary channel was sensed busy, ms (cumulative).
    pub time_busy_ms: Option<u64>,
    /// Extension-channel busy time, ms (cumulative).
    pub time_ext_busy_ms: Option<u64>,
    /// Time spent receiving, ms (cumulative).
    pub time_rx_ms: Option<u64>,
    /// Time spent transmitting, ms (cumulative).
    pub time_tx_ms: Option<u64>,
    /// Time spent scanning off-channel, ms (cumulative).
    pub time_scan_ms: Option<u64>,
}

impl WifiSurveyEntry {
    /// Busy fraction `TIME_BUSY / TIME` (0.0–1.0), or `None` when the
    /// driver filled neither counter (or `TIME == 0`) — the honest
    /// `NO SURVEY DATA` degrade, never a fake zero (WIFI_FEASIBILITY
    /// §1.2 survey honesty).
    pub fn busy_fraction(&self) -> Option<f64> {
        let busy = self.time_busy_ms?;
        let total = self.time_ms?;
        if total == 0 {
            None
        } else {
            Some(busy as f64 / total as f64)
        }
    }
}

/// One cached neighbor BSS (`GET_SCAN` dump — a **cache read**, the
/// kernel's scan cache populated by NM/wpa_supplicant background
/// scans; OTT never triggers a scan: `TRIGGER_SCAN` needs
/// `CAP_NET_ADMIN`, WIFI_FEASIBILITY §1.2).
#[derive(Debug, Clone, PartialEq)]
pub struct WifiNeighbor {
    /// The BSSID.
    pub bssid: [u8; 6],
    /// SSID from the information elements; `None` when hidden/absent.
    pub ssid: Option<String>,
    /// Center frequency in MHz.
    pub freq_mhz: Option<u32>,
    /// Resolved channel from [`freq_mhz`](Self::freq_mhz).
    pub channel: Option<WifiChannel>,
    /// Signal in dBm (from `BSS_SIGNAL_MBM`, mBm ÷ 100 truncated).
    pub signal_dbm: Option<i8>,
    /// Age of this cache entry in ms (`BSS_SEEN_MS_AGO`) — the UI's
    /// `CACHE · <age>` freshness chip input.
    pub seen_ms_ago: Option<u32>,
    /// Conservative security class from the IEs.
    pub security: WifiSecurity,
}

/// One 802.11 interface and everything the unprivileged nl80211 lane
/// could read for it this sample.
#[derive(Debug, Clone, PartialEq)]
pub struct WifiRadio {
    /// Interface name (`wlan0`, …).
    pub name: String,
    /// Kernel interface index.
    pub ifindex: u32,
    /// Interface kind.
    pub iftype: WifiIfType,
    /// The interface's own MAC (`nl80211` `ATTR_MAC`).
    pub mac: Option<[u8; 6]>,
    /// Association identity (present only while associated).
    pub association: Option<WifiAssociation>,
    /// Live station stats (present when the driver has a station
    /// entry — the AP, on a managed interface).
    pub station: Option<WifiStationStats>,
    /// Per-channel survey rows (driver-dependent; may be empty).
    pub survey: Vec<WifiSurveyEntry>,
    /// Cached neighbor BSSes (may be empty; never a live sweep).
    pub neighbors: Vec<WifiNeighbor>,
}

impl WifiRadio {
    /// `true` when the driver reports an association (SSID/frequency or
    /// a station entry) — the hub's `ASSOCIATED` / `NOT ASSOCIATED`
    /// gate; unassociated radios show no SSID/signal rows, never a
    /// last-known fake (WIFI_FEASIBILITY §1.1 rule 4).
    pub fn associated(&self) -> bool {
        self.station.is_some() || self.association.is_some()
    }

    /// The cached neighbor whose BSSID matches (the UI's `ASSOCIATION
    /// SECURITY` chip joins the current BSSID against the scan cache).
    pub fn neighbor_by_bssid(&self, bssid: &[u8; 6]) -> Option<&WifiNeighbor> {
        self.neighbors.iter().find(|n| &n.bssid == bssid)
    }
}

/// One rfkill switch from `/sys/class/rfkill` (world-readable; display
/// only — writing is root, WIFI_FEASIBILITY §1.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RfkillEntry {
    /// The rfkill index (`rfkillN` directory name).
    pub index: u32,
    /// The switch kind.
    pub kind: RfkillKind,
    /// `soft == 1` — software kill / airplane mode (dim chip, never red).
    pub soft_blocked: bool,
    /// `hard == 1` — physical switch (dim chip, never red).
    pub hard_blocked: bool,
}

/// rfkill switch kind (`rfkill_type`; only WLAN and Bluetooth carry a
/// label, everything else degrades to its raw type number).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RfkillKind {
    /// `RFKILL_TYPE_WLAN` (1) — the Wi-Fi radio kill switch.
    Wifi,
    /// `RFKILL_TYPE_BLUETOOTH` (2).
    Bluetooth,
    /// Any other rfkill type number.
    Other(u8),
}

/// One full unprivileged sweep: every 802.11 interface + the rfkill
/// switches. Sections degrade per driver/host honesty (WIFI_FEASIBILITY
/// §1.2); an empty `radios` on a radio-present host means the netlink
/// lane could not read, which the provider reports via
/// [`WifiSample::Unavailable`] instead.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct WifiSnapshot {
    /// Every 802.11 interface the kernel enumerated (sorted by name).
    pub radios: Vec<WifiRadio>,
    /// The rfkill switches (sorted by index).
    pub rfkill: Vec<RfkillEntry>,
}

impl WifiSnapshot {
    /// The honest empty sweep (no radios, no switches).
    pub fn empty() -> Self {
        Self::default()
    }

    /// The first managed-interface radio with a live association — the
    /// hub's `WI-FI` tab primary (deterministic: interface-name order).
    pub fn primary_station(&self) -> Option<&WifiRadio> {
        self.radios
            .iter()
            .find(|r| r.iftype == WifiIfType::Station && r.associated())
    }
}
