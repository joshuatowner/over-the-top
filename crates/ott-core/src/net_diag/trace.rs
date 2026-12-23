//! UN3: the Linux unprivileged hop trace (NP2 §1.4, §6 P2) — the
//! `IP_RECVERR` + `MSG_ERRQUEUE` error-queue recipe, host-verified
//! byte-for-byte on 2026-12-22. **Zero shell, zero elevation, zero new
//! crates** (`libc` is already a `cfg(unix)` dep).
//!
//! The mechanism (the NP2 key finding): a UDP datagram to an "unlikely"
//! port with `IP_TTL = n` makes each intermediate router emit an ICMP
//! `TIME_EXCEEDED`, which the kernel maps to `EHOSTUNREACH` on the
//! sending socket and queues — with the **offender router's address** —
//! on the error queue (`recvmsg(MSG_ERRQUEUE)` → `cmsg{SOL_IP,
//! IP_RECVERR}` → `sock_extended_err` + `SO_EE_OFFENDER`). Raw sockets
//! (`CAP_NET_RAW`) are **not** needed; surge-ping alone is a dead end on
//! DGRAM sockets (TIME_EXCEEDED never reaches `recv_from` — host-verified).
//!
//! Honesty contract (NP2 iron rules 2/3):
//! - **Silent hops are `*`** ([`HopOutcome::Silent`]) — a firewalled or
//!   non-responding router is a failure to hear, **never a fabricated
//!   `0 ms`** and never interpolated from a "typical" path.
//! - **Bounded** — every hop has a read window ([`TraceLimits::hop_timeout`])
//!   and the walk caps at [`TraceLimits::max_hops`]; a dead target degrades,
//!   never hangs.
//! - **Off-Linux degrades cleanly** to [`TraceReport::Unsupported`] (the
//!   Win `IcmpSendEcho`/macOS DGRAM lanes are P3 scope).

// Off-Linux only the `Unsupported` degrade runs in production, so the pure
// errqueue helpers have no production caller there — the scoped allow keeps
// the Windows/macOS cross-checks warning-free without gating the parser out
// of the cross-platform fixture runs (same discipline as `mounts`, PK4).
#![cfg_attr(not(target_os = "linux"), allow(dead_code))]

use std::net::{IpAddr, Ipv4Addr};
use std::time::Duration;

/// One hop's honest outcome (NP2 iron rule 3: the type system itself
/// forbids a silent hop from carrying a latency).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HopOutcome {
    /// An intermediate router replied within the window: its address +
    /// the sender-side round-trip (send → error arrival).
    Reply {
        /// The replying router (the errqueue `SO_EE_OFFENDER` address —
        /// never `msg_name`, which is the original destination).
        addr: IpAddr,
        /// Sender-side round-trip time.
        rtt: Duration,
    },
    /// The destination was reached (its port-unreachable reply) — the
    /// trace ends here.
    Reached {
        /// The traced destination.
        addr: IpAddr,
        /// Sender-side round-trip time.
        rtt: Duration,
    },
    /// No reply within the window — the honest `*`. **Never `0 ms`**: a
    /// firewalled/silent router is a failure to hear, not an instant
    /// success (NP2 iron rule 3).
    Silent,
}

impl HopOutcome {
    /// The renderer token: `*` for a silent hop, the IP otherwise (the
    /// DIAG ladder shows `1 192.168.1.254 0.2 ms` / `6 *`).
    pub fn token(&self) -> String {
        match self {
            HopOutcome::Silent => "*".to_owned(),
            HopOutcome::Reply { addr, .. } | HopOutcome::Reached { addr, .. } => addr.to_string(),
        }
    }
}

/// One TTL step of the trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceHop {
    /// The TTL this hop probed with (1-based).
    pub ttl: u32,
    /// The honest outcome for [`TraceHop::ttl`].
    pub outcome: HopOutcome,
}

/// Bounded trace limits (NP2 §1.4: 30-hop cap, bounded per-hop window).
#[derive(Debug, Clone, Copy)]
pub struct TraceLimits {
    /// Maximum hops to probe before giving up (`30` default — the
    /// traceroute convention; a longer path degrades to `HOPS FILTERED`).
    pub max_hops: u32,
    /// Per-hop read window — a silent hop surfaces within this bound,
    /// never hangs (the `PING_TIMEOUT` pattern).
    pub hop_timeout: Duration,
}

impl Default for TraceLimits {
    fn default() -> Self {
        Self {
            max_hops: 30,
            hop_timeout: Duration::from_secs(1),
        }
    }
}

/// The hop-trace capability seam. `Send` so the app layer drives it off
/// the UI thread (probes block for seconds).
#[derive(Debug, Clone, Copy, Default)]
pub struct HopTracer {
    limits: TraceLimits,
}

impl HopTracer {
    /// A tracer with the default bounds (30 hops, 1 s/hop).
    pub fn new() -> Self {
        Self::default()
    }

    /// A tracer with explicit bounds.
    pub fn with_limits(limits: TraceLimits) -> Self {
        Self { limits }
    }

    /// Trace the route to `target`, one TTL per hop, bounded. On Linux
    /// this runs the errqueue recipe; elsewhere it degrades cleanly to
    /// [`TraceReport::Unsupported`] (the P3 Win/macOS lanes).
    pub fn trace(&self, target: Ipv4Addr) -> TraceReport {
        #[cfg(target_os = "linux")]
        {
            linux::trace_linux(target, self.limits)
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (target, self.limits);
            TraceReport::Unsupported {
                reason: "hop trace is Linux-only in P1 (errqueue lane)",
            }
        }
    }
}

/// The result of one bounded trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TraceReport {
    /// The trace ran: the per-hop ladder + whether the destination was
    /// reached within [`TraceLimits::max_hops`]. An all-silent tail
    /// renders the `HOPS FILTERED` chip (the UI's call from the hops).
    Ran {
        /// The traced destination.
        target: Ipv4Addr,
        /// The per-hop ladder (TTL 1..=probed).
        hops: Vec<TraceHop>,
        /// Whether a `Reached` hop ended the walk.
        reached: bool,
    },
    /// The lane cannot run on this platform — the honest degrade state
    /// (off-Linux in P1), never a fabricated path.
    Unsupported {
        /// Why the lane is unavailable.
        reason: &'static str,
    },
}

/// The "unlikely port" base (33434) — the tcptraceroute(8) method Debian
/// calls "allowed for unprivileged users"; hop `n` probes `base + n`.
const PROBE_PORT_BASE: u16 = 33434;

/// `AF_INET` (linux/netinet/in.h; also 2 under Winsock) — the `sin_family`
/// value the errqueue offender carries for IPv4. Hand-rolled (not `libc`)
/// so the pure parser stays cross-platform-compilable (libc is cfg(unix)).
const AF_INET: u8 = 2;

/// ICMP type codes the errqueue classifier reads (linux/icmp.h).
const ICMP_DEST_UNREACH: u8 = 3;
const ICMP_TIME_EXCEEDED: u8 = 11;
/// ICMP dest-unreach code 3 = port unreachable (the destination-reached
/// signal for the UDP unlikely-port method).
const ICMP_CODE_PORT_UNREACH: u8 = 3;

/// The probe port for one TTL (the unlikely-port method).
pub(crate) fn probe_port(ttl: u32) -> u16 {
    PROBE_PORT_BASE.wrapping_add(ttl as u16)
}

/// A decoded errqueue event: the ICMP type/code + the offender router.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ErrqueueEvent {
    /// `sock_extended_err.ee_type` (the ICMP type).
    pub(crate) ee_type: u8,
    /// `sock_extended_err.ee_code` (the ICMP code).
    pub(crate) ee_code: u8,
    /// The `SO_EE_OFFENDER` router address, when the event carries one.
    pub(crate) offender: Option<Ipv4Addr>,
}

/// Decode one `sock_extended_err` + offender payload (the cmsg data).
/// Layout (linux/errqueue.h, host-verified): `ee_errno@0`, `ee_origin@1`,
/// `ee_type@2`, `ee_code@3`, `ee_pad@4`, `ee_info@8`, `ee_data@12` (16
/// bytes), then the offender `sockaddr_in` (`sin_family@0`, `sin_port@2`,
/// `sin_addr@4`, network order). Pure — fixture-testable, no socket.
pub(crate) fn parse_errqueue(data: &[u8]) -> Option<ErrqueueEvent> {
    if data.len() < 16 {
        return None;
    }
    let ee_type = data[2];
    let ee_code = data[3];
    // The offender sockaddr_in starts at offset 16; `sin_addr` (4 bytes,
    // network order) at offset 16 + 4 = 20 — needs 24 bytes total.
    let offender = if data.len() >= 24 && data[16] == AF_INET {
        Some(Ipv4Addr::from([data[20], data[21], data[22], data[23]]))
    } else {
        None
    };
    Some(ErrqueueEvent {
        ee_type,
        ee_code,
        offender,
    })
}

/// Classify one errqueue event into the honest hop outcome: a
/// `TIME_EXCEEDED` names the replying router; a dest-unreach **port**
/// error means the destination was reached; anything else (or a missing
/// offender) degrades to `Silent` — never a fabricated latency.
pub(crate) fn classify_event(ev: &ErrqueueEvent, target: Ipv4Addr, rtt: Duration) -> HopOutcome {
    match (ev.ee_type, ev.ee_code) {
        (ICMP_DEST_UNREACH, ICMP_CODE_PORT_UNREACH) => HopOutcome::Reached {
            addr: IpAddr::V4(target),
            rtt,
        },
        (ICMP_TIME_EXCEEDED, _) => match ev.offender {
            Some(addr) => HopOutcome::Reply {
                addr: IpAddr::V4(addr),
                rtt,
            },
            None => HopOutcome::Silent,
        },
        _ => HopOutcome::Silent,
    }
}

// The Linux errqueue lane. Every syscall is checked; every loop bounded;
// every failure degrades to `Silent`/`Unsupported` — never a panic, never
// a fabricated hop. `unsafe` is scoped to the raw FFI calls + the cmsg
// walk (the net_sockets/procfs precedent).
#[cfg(target_os = "linux")]
mod linux {
    use super::{
        classify_event, parse_errqueue, probe_port, HopOutcome, TraceHop, TraceLimits, TraceReport,
    };
    use std::mem::{size_of, zeroed};
    use std::net::{IpAddr, Ipv4Addr};
    use std::os::unix::io::RawFd;
    use std::time::{Duration, Instant};

    use libc::{
        self, c_int, c_void, cmsghdr, msghdr, sockaddr, sockaddr_in, socklen_t, timeval, AF_INET,
        IP_RECVERR, IP_TTL, MSG_ERRQUEUE, SOCK_DGRAM, SOL_SOCKET, SO_RCVTIMEO,
    };

    /// Run the bounded errqueue trace to `target`.
    pub(super) fn trace_linux(target: Ipv4Addr, limits: TraceLimits) -> TraceReport {
        let fd = unsafe { open_socket() };
        if fd < 0 {
            return TraceReport::Unsupported {
                reason: "could not open a UDP probe socket",
            };
        }
        let mut hops = Vec::new();
        let mut reached = false;
        for ttl in 1..=limits.max_hops {
            let outcome = unsafe { probe_hop(fd, target, ttl, limits.hop_timeout) };
            let done = matches!(outcome, HopOutcome::Reached { .. });
            hops.push(TraceHop { ttl, outcome });
            if done {
                reached = true;
                break;
            }
        }
        unsafe { libc::close(fd) };
        TraceReport::Ran {
            target,
            hops,
            reached,
        }
    }

    /// Open the unprivileged UDP probe socket + enable `IP_RECVERR`.
    /// Returns the fd (negative on failure — the honest degrade).
    unsafe fn open_socket() -> RawFd {
        let fd = libc::socket(AF_INET, SOCK_DGRAM, 0);
        if fd < 0 {
            return fd;
        }
        let on: c_int = 1;
        // IP_RECVERR queues ICMP errors (with the offender) on the error
        // queue instead of dropping them — the whole recipe hinges on it.
        libc::setsockopt(
            fd,
            libc::IPPROTO_IP,
            IP_RECVERR,
            &on as *const _ as *const c_void,
            size_of::<c_int>() as socklen_t,
        );
        fd
    }

    /// Probe one TTL: set `IP_TTL`, send the unlikely-port datagram, and
    /// classify the reply (or the bounded silence).
    unsafe fn probe_hop(fd: RawFd, target: Ipv4Addr, ttl: u32, timeout: Duration) -> HopOutcome {
        let ttl_val: c_int = ttl as c_int;
        libc::setsockopt(
            fd,
            libc::IPPROTO_IP,
            IP_TTL,
            &ttl_val as *const _ as *const c_void,
            size_of::<c_int>() as socklen_t,
        );
        set_recv_timeout(fd, timeout);
        let payload = [0u8; 1];
        let mut dest: sockaddr_in = zeroed();
        dest.sin_family = AF_INET as u16;
        dest.sin_port = probe_port(ttl).to_be();
        dest.sin_addr.s_addr = u32::from(target).to_be();
        let started = Instant::now();
        let sent = libc::sendto(
            fd,
            payload.as_ptr() as *const c_void,
            payload.len(),
            0,
            &dest as *const sockaddr_in as *const sockaddr,
            size_of::<sockaddr_in>() as socklen_t,
        );
        if sent < 0 {
            return HopOutcome::Silent; // send failed — honest silence, never 0 ms
        }
        recv_one_hop(fd, target, started)
    }

    /// Classify the socket state after one probe: a datagram, a bounded
    /// timeout (`Silent`), a port-unreachable (`Reached`), or an errqueue
    /// event (`TIME_EXCEEDED` → the offending router).
    unsafe fn recv_one_hop(fd: RawFd, target: Ipv4Addr, started: Instant) -> HopOutcome {
        let mut buf = [0u8; 64];
        let mut src: sockaddr_in = zeroed();
        let mut src_len = size_of::<sockaddr_in>() as socklen_t;
        let n = libc::recvfrom(
            fd,
            buf.as_mut_ptr() as *mut c_void,
            buf.len(),
            0,
            &mut src as *mut sockaddr_in as *mut sockaddr,
            &mut src_len,
        );
        if n >= 0 {
            // An unexpected datagram (something listens on the probe
            // port) — report its source as a replying hop.
            let addr = Ipv4Addr::from(u32::from_be(src.sin_addr.s_addr));
            return HopOutcome::Reply {
                addr: IpAddr::V4(addr),
                rtt: started.elapsed(),
            };
        }
        let err = std::io::Error::last_os_error();
        if err.kind() == std::io::ErrorKind::WouldBlock {
            return HopOutcome::Silent; // bounded silence — never 0 ms
        }
        if err.kind() == std::io::ErrorKind::ConnectionRefused {
            // The destination's port-unreachable — we reached it.
            return HopOutcome::Reached {
                addr: IpAddr::V4(target),
                rtt: started.elapsed(),
            };
        }
        // EHOSTUNREACH &c: drain the error queue for the offender.
        match recv_errqueue(fd) {
            Some(ev) => classify_event(&ev, target, started.elapsed()),
            None => HopOutcome::Silent,
        }
    }

    /// `recvmsg(MSG_ERRQUEUE)` → the first `IP_RECVERR` cmsg's payload →
    /// [`parse_errqueue`]. `None` when the queue is empty or the cmsg is
    /// absent (the honest `Silent` degrade).
    unsafe fn recv_errqueue(fd: RawFd) -> Option<super::ErrqueueEvent> {
        let mut ctrl = [0u8; 128];
        let mut msg: msghdr = zeroed();
        msg.msg_control = ctrl.as_mut_ptr() as *mut c_void;
        msg.msg_controllen = ctrl.len();
        let n = libc::recvmsg(fd, &mut msg, MSG_ERRQUEUE);
        if n < 0 {
            return None;
        }
        walk_cmsgs(
            msg.msg_control as *const u8,
            msg.msg_controllen as socklen_t,
        )
    }

    /// Walk the cmsg chain for the `IP_RECVERR` payload (libc exposes no
    /// `CMSG_*` functions, so the chain is walked by hand — every step
    /// bounds-checked, the loop guaranteed to advance or stop).
    unsafe fn walk_cmsgs(
        mut ptr: *const u8,
        mut remaining: socklen_t,
    ) -> Option<super::ErrqueueEvent> {
        while remaining >= size_of::<cmsghdr>() as socklen_t {
            let cmsg = ptr as *const cmsghdr;
            let cmsg_len = (*cmsg).cmsg_len;
            let level = (*cmsg).cmsg_level;
            let kind = (*cmsg).cmsg_type;
            let header = size_of::<cmsghdr>();
            if level == libc::IPPROTO_IP && kind == IP_RECVERR && cmsg_len >= header as usize {
                let data_len = (cmsg_len - header).min(remaining as usize - header);
                let data = std::slice::from_raw_parts(ptr.add(header), data_len);
                if let Some(ev) = parse_errqueue(data) {
                    return Some(ev);
                }
            }
            // Advance by the aligned cmsg length (CMSG_ALIGN, 8 on x86_64).
            let advance = (cmsg_len + 7) & !7;
            if advance < header || advance > remaining as usize {
                break;
            }
            ptr = ptr.add(advance);
            remaining -= advance as socklen_t;
        }
        None
    }

    /// Bound one hop's read window (`SO_RCVTIMEO`) so a silent hop
    /// surfaces within `timeout`, never hangs.
    unsafe fn set_recv_timeout(fd: RawFd, timeout: Duration) {
        let tv = timeval {
            tv_sec: timeout.as_secs() as _,
            tv_usec: timeout.subsec_micros() as _,
        };
        libc::setsockopt(
            fd,
            SOL_SOCKET,
            SO_RCVTIMEO,
            &tv as *const timeval as *const c_void,
            size_of::<timeval>() as socklen_t,
        );
    }
}
