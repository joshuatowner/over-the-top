//! WF1: the Linux `nl80211` generic-netlink client (WIFI_FEASIBILITY
//! §1.2/§1.6 — the hand-rolled genl lane: family resolve + four
//! unprivileged dumps, `libc` sockets only, zero new crates, zero
//! shell). Verified live on the reference host (2026-12-27, uid 1000):
//! the family resolves (dynamic id), `GET_INTERFACE`/`GET_SURVEY`
//! dumps terminate `NLMSG_DONE` with zero rows (no 802.11 hardware
//! here — the host truth).
//!
//! Privilege honesty (WIFI_FEASIBILITY §1.2): only `GET_INTERFACE`,
//! `GET_STATION`, `GET_SCAN` (cache read!) and `GET_SURVEY` are ever
//! sent — all unprivileged. `TRIGGER_SCAN` (`GENL_UNS_ADMIN_PERM`) is
//! **never** called: OTT reads the kernel's scan cache and carries its
//! age; a fresh sweep is a root/NetworkManager user action, not ours.
//!
//! Every failure is an honest [`WifiSample::Unavailable`] / empty
//! section — a socket that will not open, a family that will not
//! resolve, or a dump that times out degrades the lane, never
//! fabricates a radio or a zero.

use std::os::unix::io::RawFd;

use crate::net_wifi::parse::{attr_u16, AttrIter, MsgIter, SockaddrNl, NLMSG_DONE, NLMSG_ERROR};
use crate::net_wifi::rfkill::live_rfkill;
use crate::net_wifi::rows::{
    association_of, parse_interface, parse_scan, parse_station, parse_survey, IfaceInfo,
    CMD_GET_INTERFACE, CMD_GET_SCAN, CMD_GET_STATION, CMD_GET_SURVEY,
};
use crate::net_wifi::types::{WifiRadio, WifiSnapshot};
use crate::net_wifi::{WifiProvider, WifiSample};

/// The genl family name (NUL-terminated, as the ctrl policy requires).
const NL80211_NAME: &[u8] = b"nl80211\0";
/// `GENL_ID_CTRL` (`NLMSG_MIN_TYPE`).
const GENL_ID_CTRL: u16 = 16;
/// `CTRL_CMD_GETFAMILY`.
const CTRL_CMD_GETFAMILY: u8 = 3;
/// `CTRL_ATTR_FAMILY_ID`.
const CTRL_ATTR_FAMILY_ID: u16 = 1;
/// `CTRL_ATTR_FAMILY_NAME`.
const CTRL_ATTR_FAMILY_NAME: u16 = 2;
/// `NLM_F_REQUEST`.
const NLM_F_REQUEST: u16 = 1;
/// `NLM_F_DUMP` (`NLM_F_ROOT | NLM_F_MATCH`).
const NLM_F_DUMP: u16 = 0x300;
/// The genl message version every nl80211 request rides (host-verified).
const GENL_VERSION: u8 = 1;
/// `SO_RCVTIMEO` seconds — a wedged kernel degrades, never hangs the UI.
const RECV_TIMEOUT_SEC: i64 = 2;
/// Receive buffer (a full scan dump rides datagrams of ≤ this).
const RECV_BUF: usize = 65_536;
/// Family-resolve reply buffer.
const FAMILY_BUF: usize = 4096;
/// `NL80211_ATTR_IFINDEX` (the per-interface dump key).
const ATTR_IFINDEX: u16 = 3;

/// The live unprivileged `nl80211` collector (WIFI_FEASIBILITY §1.2).
///
/// One socket per sample (open → round-trips → close): cheap enough for
/// the 1–2 Hz poll tick and free of fd-lifetime hazards across threads.
/// The family id is resolved per sample — one ctrl round-trip, immune
/// to family re-registration across hotplugs.
#[derive(Debug, Clone, Copy)]
pub struct Nl80211WifiProvider {
    seq: u32,
}

impl Nl80211WifiProvider {
    /// A fresh provider (sequence counter starts at 1).
    pub fn new() -> Self {
        Self { seq: 1 }
    }
}

impl Default for Nl80211WifiProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl WifiProvider for Nl80211WifiProvider {
    fn sample(&mut self) -> WifiSample {
        match collect(&mut self.seq) {
            Ok(snapshot) => WifiSample::Data(snapshot),
            Err(reason) => WifiSample::Unavailable { reason },
        }
    }
}

/// Open the netlink socket, run the sweep, close the socket.
fn collect(seq: &mut u32) -> Result<WifiSnapshot, String> {
    let fd = open_socket()?;
    let mut genl = Genl {
        fd,
        family: 0,
        seq: *seq,
    };
    let outcome = genl.sweep();
    unsafe { libc::close(fd) };
    *seq = genl.seq;
    outcome
}

/// One bound generic-netlink connection: socket fd + resolved family +
/// request sequence counter.
struct Genl {
    fd: RawFd,
    family: u16,
    seq: u32,
}

impl Genl {
    /// The full sweep: family resolve → interface dump → per-radio
    /// sections.
    fn sweep(&mut self) -> Result<WifiSnapshot, String> {
        self.family = self.resolve_family()?;
        let mut buf = vec![0u8; RECV_BUF];
        let mut ifaces: Vec<IfaceInfo> = Vec::new();
        self.dump(CMD_GET_INTERFACE, None, &mut buf, |payload| {
            if let Some(info) = parse_interface(payload) {
                ifaces.push(info);
            }
        })?;
        // The kernel's row order is not contractual — sort for
        // determinism (the `detect()` precedent).
        ifaces.sort_by(|a, b| a.name.cmp(&b.name));
        let radios = ifaces
            .iter()
            .map(|info| self.sample_radio(info, &mut buf))
            .collect();
        Ok(WifiSnapshot {
            radios,
            rfkill: live_rfkill(),
        })
    }

    /// One radio's station / survey / scan-cache sections (each degrades
    /// to empty on its own failure — per-field honesty, §1.2).
    fn sample_radio(&mut self, info: &IfaceInfo, buf: &mut [u8]) -> WifiRadio {
        let mut station = None;
        let mut survey = Vec::new();
        let mut neighbors = Vec::new();
        let _ = self.dump(CMD_GET_STATION, Some(info.ifindex), buf, |payload| {
            if station.is_none() {
                station = parse_station(payload);
            }
        });
        let _ = self.dump(CMD_GET_SURVEY, Some(info.ifindex), buf, |payload| {
            if let Some(entry) = parse_survey(payload) {
                survey.push(entry);
            }
        });
        let _ = self.dump(CMD_GET_SCAN, Some(info.ifindex), buf, |payload| {
            if let Some(row) = parse_scan(payload) {
                neighbors.push(row);
            }
        });
        WifiRadio {
            name: info.name.clone(),
            ifindex: info.ifindex,
            iftype: info.iftype,
            mac: info.mac,
            association: association_of(info),
            station,
            survey,
            neighbors,
        }
    }

    /// Send one dump request and hand every reply row to `on_msg` until
    /// `NLMSG_DONE`; a negative `nlmsgerr` aborts with the errno.
    fn dump(
        &mut self,
        cmd: u8,
        ifindex: Option<u32>,
        buf: &mut [u8],
        mut on_msg: impl FnMut(&[u8]),
    ) -> Result<(), String> {
        self.seq += 1;
        let request = build_request(self.family, self.seq, cmd, ifindex);
        send(self.fd, &request)?;
        loop {
            let n = recv(self.fd, buf)?;
            if n == 0 {
                return Ok(()); // timeout — honest stop, rows so far kept
            }
            let mut iter = MsgIter::new(&buf[..n]);
            while let Some(msg) = iter.next() {
                match msg.hdr.nlmsg_type {
                    NLMSG_DONE => return Ok(()),
                    NLMSG_ERROR => {
                        return Err(format!(
                            "nl80211 cmd {cmd}: errno {}",
                            error_code(msg.payload)
                        ))
                    }
                    _ => on_msg(msg.payload),
                }
            }
        }
    }

    /// Resolve the nl80211 genl family id via `CTRL_CMD_GETFAMILY`.
    fn resolve_family(&mut self) -> Result<u16, String> {
        self.seq += 1;
        let request = build_family_request(self.seq);
        send(self.fd, &request)?;
        let mut buf = [0u8; FAMILY_BUF];
        let n = recv(self.fd, &mut buf)?;
        if n == 0 {
            return Err("nl80211 family resolve timed out".to_owned());
        }
        let msg = MsgIter::new(&buf[..n])
            .next()
            .ok_or("malformed family reply")?;
        if msg.hdr.nlmsg_type == NLMSG_ERROR {
            return Err(format!(
                "nl80211 family resolve: errno {}",
                error_code(msg.payload)
            ));
        }
        AttrIter::new(msg.attr_region())
            .get(CTRL_ATTR_FAMILY_ID)
            .and_then(attr_u16)
            .ok_or_else(|| "family reply without CTRL_ATTR_FAMILY_ID".to_owned())
    }
}

/// The `nlmsgerr.error` code of an `NLMSG_ERROR` payload.
fn error_code(payload: &[u8]) -> i32 {
    if payload.len() >= 4 {
        i32::from_ne_bytes(payload[0..4].try_into().unwrap_or([0; 4]))
    } else {
        0
    }
}

/// Build one nl80211 dump request (`nlmsghdr` + `genlmsghdr` + optional
/// `ATTR_IFINDEX`).
fn build_request(family: u16, seq: u32, cmd: u8, ifindex: Option<u32>) -> Vec<u8> {
    let attr_len = usize::from(ifindex.is_some()) * 8;
    let total = 16 + 4 + attr_len;
    let mut v = vec![0u8; total];
    v[0..4].copy_from_slice(&(total as u32).to_ne_bytes());
    v[4..6].copy_from_slice(&family.to_ne_bytes());
    v[6..8].copy_from_slice(&(NLM_F_REQUEST | NLM_F_DUMP).to_ne_bytes());
    v[8..12].copy_from_slice(&seq.to_ne_bytes());
    v[16] = cmd;
    v[17] = GENL_VERSION;
    if let Some(index) = ifindex {
        v[20..22].copy_from_slice(&8u16.to_ne_bytes());
        v[22..24].copy_from_slice(&ATTR_IFINDEX.to_ne_bytes());
        v[24..28].copy_from_slice(&index.to_ne_bytes());
    }
    v
}

/// Build the `CTRL_CMD_GETFAMILY "nl80211"` request.
fn build_family_request(seq: u32) -> Vec<u8> {
    let total = 20 + 4 + NL80211_NAME.len();
    let mut v = vec![0u8; total];
    v[0..4].copy_from_slice(&(total as u32).to_ne_bytes());
    v[4..6].copy_from_slice(&GENL_ID_CTRL.to_ne_bytes());
    v[6..8].copy_from_slice(&NLM_F_REQUEST.to_ne_bytes());
    v[8..12].copy_from_slice(&seq.to_ne_bytes());
    v[16] = CTRL_CMD_GETFAMILY;
    v[17] = GENL_VERSION;
    v[20..22].copy_from_slice(&((4 + NL80211_NAME.len()) as u16).to_ne_bytes());
    v[22..24].copy_from_slice(&CTRL_ATTR_FAMILY_NAME.to_ne_bytes());
    v[24..24 + NL80211_NAME.len()].copy_from_slice(NL80211_NAME);
    v
}

/// Open + bind the `NETLINK_GENERIC` socket with a receive timeout.
fn open_socket() -> Result<RawFd, String> {
    unsafe {
        let fd = libc::socket(
            libc::AF_NETLINK,
            libc::SOCK_RAW | libc::SOCK_CLOEXEC,
            libc::NETLINK_GENERIC,
        );
        if fd < 0 {
            return Err(format!("netlink socket: {}", io_error()));
        }
        let addr = SockaddrNl {
            nl_family: libc::AF_NETLINK as u16,
            ..Default::default()
        };
        let rc = libc::bind(
            fd,
            &addr as *const _ as *const libc::sockaddr,
            std::mem::size_of::<SockaddrNl>() as libc::socklen_t,
        );
        if rc < 0 {
            libc::close(fd);
            return Err(format!("netlink bind: {}", io_error()));
        }
        let tv = libc::timeval {
            tv_sec: RECV_TIMEOUT_SEC,
            tv_usec: 0,
        };
        libc::setsockopt(
            fd,
            libc::SOL_SOCKET,
            libc::SO_RCVTIMEO,
            &tv as *const _ as *const libc::c_void,
            std::mem::size_of::<libc::timeval>() as libc::socklen_t,
        );
        Ok(fd)
    }
}

/// Send one request to the kernel (port id 0).
fn send(fd: RawFd, request: &[u8]) -> Result<(), String> {
    let rc = unsafe {
        libc::sendto(
            fd,
            request.as_ptr() as *const libc::c_void,
            request.len(),
            0,
            std::ptr::null(),
            0,
        )
    };
    if rc < 0 {
        Err(format!("netlink send: {}", io_error()))
    } else {
        Ok(())
    }
}

/// Receive one datagram; `0` on timeout (honest stop), errno fatal.
fn recv(fd: RawFd, buf: &mut [u8]) -> Result<usize, String> {
    let n = unsafe { libc::recv(fd, buf.as_mut_ptr() as *mut libc::c_void, buf.len(), 0) };
    if n < 0 {
        let err = io_error();
        // EAGAIN/EWOULDBLOCK = the receive timeout fired: an honest stop.
        if err.raw_os_error() == Some(libc::EAGAIN) {
            Ok(0)
        } else {
            Err(format!("netlink recv: {err}"))
        }
    } else {
        Ok(n as usize)
    }
}

/// The last OS error as a readable string.
fn io_error() -> std::io::Error {
    std::io::Error::last_os_error()
}
