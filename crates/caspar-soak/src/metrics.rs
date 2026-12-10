//! What the process holds right now: resident memory, threads and open
//! handles. Read from `/proc/self` on Linux; elsewhere the readings are
//! `None` and the growth checks that need them are skipped.

/// One reading of the process.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProcessReading {
    /// Resident set size, KiB.
    pub rss_kib: Option<u64>,
    /// Threads of the process.
    pub threads: Option<u64>,
    /// Open file descriptors (sockets, files, pipes, epoll, eventfd...).
    pub handles: Option<u64>,
}

/// The process as it is now.
pub fn read_process() -> ProcessReading {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
        let (rss_kib, threads) = parse_status(&status);
        let handles = std::fs::read_dir("/proc/self/fd")
            .ok()
            .map(|entries| entries.count() as u64);
        ProcessReading {
            rss_kib,
            threads,
            handles,
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        ProcessReading::default()
    }
}

/// Another process (the window soak's client), by its id.
pub fn read_pid(pid: u32) -> ProcessReading {
    #[cfg(target_os = "linux")]
    {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let (rss_kib, threads) = parse_status(&status);
        let handles = std::fs::read_dir(format!("/proc/{pid}/fd"))
            .ok()
            .map(|entries| entries.count() as u64);
        ProcessReading {
            rss_kib,
            threads,
            handles,
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        ProcessReading::default()
    }
}

/// `VmRSS` (KiB) and `Threads` out of `/proc/<pid>/status`.
pub fn parse_status(status: &str) -> (Option<u64>, Option<u64>) {
    let field = |name: &str| {
        status.lines().find_map(|line| {
            let rest = line.strip_prefix(name)?.strip_prefix(':')?;
            rest.split_whitespace().next()?.parse().ok()
        })
    };
    (field("VmRSS"), field("Threads"))
}

/// The 50th and 99th percentile and the largest of some latencies (ms), by
/// nearest rank. `None` for an empty window.
pub fn percentiles(latencies_ms: &[f64]) -> Option<(f64, f64, f64)> {
    if latencies_ms.is_empty() {
        return None;
    }
    let mut sorted = latencies_ms.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = |p: f64| {
        let index = ((p * sorted.len() as f64).ceil() as usize).clamp(1, sorted.len()) - 1;
        sorted[index]
    };
    Some((rank(0.50), rank(0.99), sorted[sorted.len() - 1]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_fields() {
        let status = "Name:\tcaspar-soak\nVmPeak:\t  99999 kB\nVmRSS:\t   41236 kB\nThreads:\t12\n";
        assert_eq!(parse_status(status), (Some(41236), Some(12)));
        assert_eq!(parse_status(""), (None, None));
    }

    #[test]
    fn nearest_rank_percentiles() {
        assert_eq!(percentiles(&[]), None);
        assert_eq!(percentiles(&[3.0]), Some((3.0, 3.0, 3.0)));
        let window: Vec<f64> = (1..=100).map(f64::from).collect();
        assert_eq!(percentiles(&window), Some((50.0, 99.0, 100.0)));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn this_process_can_be_read() {
        let reading = read_process();
        assert!(reading.rss_kib.unwrap() > 0);
        assert!(reading.threads.unwrap() >= 1);
        assert!(reading.handles.unwrap() >= 3);
    }
}
