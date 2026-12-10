//! CPU time and memory of a process, from `/proc` (Linux only: the gates
//! run on the Linux CI runner; elsewhere these read nothing and the
//! workloads that need them are skipped).

/// One reading of a process.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Reading {
    /// User + system CPU time so far, in milliseconds.
    pub cpu_ms: f64,
    /// Resident memory, in MB (MiB).
    pub rss_mb: f64,
}

/// `pid` = None reads this process.
pub fn read(pid: Option<u32>) -> Option<Reading> {
    #[cfg(target_os = "linux")]
    {
        let dir = match pid {
            Some(pid) => format!("/proc/{pid}"),
            None => "/proc/self".to_string(),
        };
        let stat = std::fs::read_to_string(format!("{dir}/stat")).ok()?;
        let status = std::fs::read_to_string(format!("{dir}/status")).ok()?;
        Some(Reading {
            cpu_ms: cpu_ticks(&stat)? as f64 * 1000.0 / CLOCK_TICKS,
            rss_mb: rss_kib(&status)? as f64 / 1024.0,
        })
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        None
    }
}

/// `sysconf(_SC_CLK_TCK)`, which is 100 on every Linux the CI runs.
#[cfg(target_os = "linux")]
const CLOCK_TICKS: f64 = 100.0;

/// utime + stime (fields 14 and 15) out of `/proc/<pid>/stat`. The command
/// name (field 2) is in parentheses and may hold spaces, so fields are
/// counted from after its closing parenthesis.
pub fn cpu_ticks(stat: &str) -> Option<u64> {
    let rest = &stat[stat.rfind(')')? + 1..];
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // After ")": field 3 (state) is index 0, so field n is index n - 3.
    let utime: u64 = fields.get(14 - 3)?.parse().ok()?;
    let stime: u64 = fields.get(15 - 3)?.parse().ok()?;
    Some(utime + stime)
}

/// `VmRSS` in KiB out of `/proc/<pid>/status`.
pub fn rss_kib(status: &str) -> Option<u64> {
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse().ok())
}

/// UDP datagrams the kernel dropped for want of receive buffer space, all
/// sockets (`Udp: ... RcvbufErrors` in `/proc/net/snmp`).
pub fn udp_receive_buffer_errors() -> Option<u64> {
    #[cfg(target_os = "linux")]
    {
        let snmp = std::fs::read_to_string("/proc/net/snmp").ok()?;
        udp_field(&snmp, "RcvbufErrors")
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// A `Udp:` counter out of `/proc/net/snmp`: a header line of names and a
/// line of values.
pub fn udp_field(snmp: &str, name: &str) -> Option<u64> {
    let mut udp = snmp.lines().filter(|l| l.starts_with("Udp:"));
    let names = udp.next()?;
    let values = udp.next()?;
    let index = names.split_whitespace().position(|n| n == name)?;
    values.split_whitespace().nth(index)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stat_with_spaces_in_the_name() {
        let stat = "4242 (caspar client) S 1 4242 4242 0 -1 4194304 1234 0 0 0 250 37 0 0 20 0 9 0 100 1000 2000";
        assert_eq!(cpu_ticks(stat), Some(287));
    }

    #[test]
    fn rss() {
        assert_eq!(
            rss_kib("Name:\tx\nVmRSS:\t  123456 kB\nThreads: 3\n"),
            Some(123_456)
        );
        assert_eq!(rss_kib("Name:\tx\n"), None);
    }

    #[test]
    fn snmp() {
        let snmp = "Ip: Forwarding DefaultTTL\nIp: 1 64\nUdp: InDatagrams NoPorts InErrors OutDatagrams RcvbufErrors SndbufErrors\nUdp: 10 0 3 9 2 0\nUdpLite: InDatagrams\nUdpLite: 0\n";
        assert_eq!(udp_field(snmp, "RcvbufErrors"), Some(2));
        assert_eq!(udp_field(snmp, "Nope"), None);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_process() {
        let r = read(None).unwrap();
        assert!(r.rss_mb > 0.0);
        assert!(udp_receive_buffer_errors().is_some());
    }
}
