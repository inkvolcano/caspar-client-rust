# Machines that sleep, move and change (work items 295, 297, 298, 299)

How the C++ client and the Rust client behave when the machine sleeps, the
network changes under them, a proxy is configured, or the user may not write
where the client wants to. Clock jumps are `docs/clocks.md`.

## Sleep and resume (295)

`tools/sleep-resume/run.py --cpp <C++ binary> --rust <Rust binary>` runs both
full applications under Xvfb against a scripted server and simulates a sleep
the way Linux allows: the client process is stopped (SIGSTOP) while the
network around it changes, then continued. Result (Linux, 2026-12-10, Qt
6.4.2 build of `073ece6` against this branch):

| Case | C++ client | Rust client |
|---|---|---|
| Awake, server drops and refuses 3 s (baseline) | back after 4.8 s | back after 5.0 s |
| Asleep 12 s, server restarted meanwhile | back 5.3 s after waking | back 5.0 s after waking |
| Asleep 20 s, nothing changed | connection kept, no reconnect | connection kept, no reconnect |

Both notice the drop when they wake and retry five seconds later. One
difference in timing only: the C++ reconnect timer is started by the first
connection attempt and still runs for five seconds after it, so a drop inside
those first five seconds is retried when it fires (sooner); the port always
waits one interval from the drop. The harness waits past that window.

What else happens at wake, by component:

| Component | C++ client | Rust client |
|---|---|---|
| AMCP | Qt sees the closed socket, reconnects 5 s later (`QTimer`, monotonic) | Same. TCP keepalive (port only) also notices a server that vanished without closing within ~20 s; the C++ client noticed when the next write failed |
| Timers that fell due while asleep (item Delay, Duration, Auto Play, auto-save, timed locks) | A `QTimer` that is overdue fires once, then carries on | caspar-onair and the window fire overdue timers once. Tokio intervals are set to `MissedTickBehavior::Delay` so a stall gives one tick, not one per missed period: timed channel locks (`caspar-core`, test `a_stall_gives_one_timed_lock_tick_not_one_per_missed_second`; before this item a 30 s stall sent 30 ticks at once) and the sheets resolver's 10 s tick |
| Time triggers that fell inside the sleep | Not fired: more than a minute since the last look | Same rule (`TimeTriggerRules::due`), differential in `crates/caspar-ops/tests/dst_differential.rs` |
| Countdowns, Ends label | Recomputed from the clock at the next tick | Same |
| OSC listeners | UDP sockets bound to 0.0.0.0 keep receiving; datagrams sent while asleep are lost | Same (`tests/resilience/tests/osc.rs` covers a silent gap) |
| GPI box | Keep-alive every 2 s, answer expected within 500 ms (`steady_timer`); at wake the overdue check and the buffered answer race, a lost race reconnects the box | Same timings on `Instant` (`caspar-gpi` engine); not exercised against a stopped process |

Not simulated: a real suspend on Windows or macOS (hosted CI runners cannot
sleep). On Linux `CLOCK_MONOTONIC`, which both `QTimer` and tokio use, stops
during suspend, so after a real sleep both clients see less time pass than
the wall clock did; the table holds.

## IPv6, host names and network changes (297)

What Qt does is pinned by `oracle/network_env/net_oracle.cpp` (`connect`,
`lookup`):

| Server address | Qt (C++ client) | Rust client |
|---|---|---|
| `::1`, `2001:db8::5` | an IPv6 literal | Same (`an_ipv6_literal_server_connects_and_plays`, needs `::1` on the loopback; GitHub's Linux runners have it) |
| `fe80::1%eth0` | a literal with its scope | Same (system resolver; `a_scoped_ipv6_literal_connects` with `::1%lo`) |
| `[::1]` (with brackets) | treated as a name, HostNotFound, retried every 5 s | Same (`a_bracketed_ipv6_address_is_not_a_host`) |
| A name with several addresses | tried in order; one that does not answer is given up after 30 s (`QT_CONNECT_TIMEOUT`) for the next; the last waits for the system's timeout. Oracle: a name whose first address drops SYNs connected to the second after 29 s | AMCP: each address gets the 5 s attempt limit, then the next (**fixed** here: the whole attempt used to time out on the first address and the second was never tried; `a_name_whose_first_address_is_dead_connects_to_the_next`). Web items and the repository: 30 s per address as Qt (`caspar_web::client::connect_in_order`, `caspar-repository`) |
| Name lookups on Linux | `getaddrinfo` with `AI_ADDRCONFIG`: on a machine without a non-loopback IPv6 address, AAAA records are dropped | Without `AI_ADDRCONFIG`: the IPv6 address is also tried and fails at once (no route), then IPv4. Same server reached, no delay |
| Web item `http://[::1]:8080/` | Host header `[::1]:8080` | Same (`crates/caspar-web/tests/ipv6.rs`) |
| OSC to and from IPv6 | oscpack is IPv4 only: listeners bind 0.0.0.0, OSC Output names are looked up with `gethostbyname` | Same (kept; `caspar-osc` binds IPv4 only, `OscSender` resolves IPv4 only) |

Network changes while connected:

- **Cable out and in, Wi-Fi gap, shorter than the keepalive window:** TCP
  carries on in both clients; a command written meanwhile arrives when the
  path is back, on the same connection
  (`a_short_network_outage_keeps_the_connection_and_delivers_late`, a relay
  that stops passing bytes).
- **Longer, or the client's address changed (new DHCP lease, VPN up):** the
  old connection is dead without a word. The C++ client shows it connected
  until a write times out (about 15 minutes on Linux); the port's keepalive
  drops it within about 20 s and reconnects from the new address
  (`amcp/tcp-keepalive` in `crates/caspar-amcp/DIFFERENCES.md`).
- **OSC after an address change:** both listen on 0.0.0.0, so they keep
  receiving; the server sends OSC to the address of the AMCP connection, so
  it follows once AMCP has reconnected.

## HTTP proxies (298)

The C++ client never sets a proxy, and Qt 6 uses the system's by default
(`QT_USE_SYSTEM_PROXIES`), for every `QNetworkAccessManager` request and every
`QTcpSocket`. The Rust client asks the same system settings through
`qtcompat::proxy`:

| System | Qt 6 (C++ client) | Rust client |
|---|---|---|
| Linux (distribution Qt with libproxy) | `http_proxy`, `https_proxy` (falls back to `http_proxy` only when unset), `ftp_proxy`, `no_proxy`; lower case wins even when set but empty (empty = direct / no exceptions); `http://`, `socks://`, `socks5://` with `user:password@` kept; `all_proxy`, `socks_proxy` ignored; `localhost` and loopback addresses always direct | `qtcompat::proxy::EnvRules`, which matches all 85 oracle cases (`crates/qtcompat/tests/proxy.rs`, golden `crates/qtcompat/tests/golden/proxy.txt`, from `oracle/network_env/proxy_cases.txt`) |
| Windows | WinHTTP's copy of the user's Internet Options: static proxy (`http=...;https=...;socks=...` or one for all; a scheme without its own entry takes the whole list in order), bypass list with `<local>` (names without a dot, and addresses in a subnet of this machine's interfaces), shortened subnets (`10/8`, `192.168`) and wildcards; automatic detection (WPAD) and setup scripts (PAC) | The static proxy and bypass list from the registry (`WindowsRules`, Qt's `parseServerList` and `isBypassed` ported, unit tests). **WPAD and PAC are not run**: a venue that relies on them goes direct |
| macOS | The network service's proxies (`SCDynamicStoreCopyProxies`, top level only): the scheme's proxy, then SOCKS, then the HTTPS proxy; exceptions (with `QHostAddress::parseSubnet`, so the default `169.254/16` works), "Exclude simple hostnames", PAC | `scutil --proxy` read by `MacRules` (root dictionary only; re-read at most every 5 s off the request path, `scutil` killed after 2 s; unit tests). **PAC is not run** |

Which connections use it:

| Connection | C++ client | Rust client |
|---|---|---|
| Web items (HTTP GET/POST), Open Rundown from URL | system proxy | system proxy (`caspar-web`): plain HTTP as `GET http://host/path` to the proxy, HTTPS through `CONNECT host:443` with Qt's headers, SOCKS 5 with the host name (`crates/caspar-web/tests/proxy.rs`; request bytes as Qt sent them to a recording proxy) |
| Check for Updates, server downloads, bug report relay, sheets | system proxy | system proxy (`reqwest` given `qtcompat::proxy` for each URL in `caspar-updater` and `caspar-sheets`); SOCKS proxies are not used there |
| Scanner media details | system proxy | system proxy (`caspar_ops::media_info_client::fetch`) |
| AMCP, rundown repository, NDI LIST | **system proxy too**: on Linux with `http_proxy` set they are tunnelled as `CONNECT host:5250`, which most proxies refuse (known issue 78) | **never a proxy** (deliberate difference) |
| CasparCG Template Push (separate tool) | system proxy | not changed by this item |

Proxy authentication: the C++ client has no handler for
`proxyAuthenticationRequired`, but Qt fills the proxy's authenticator with
the user name and password the proxy setting carries (on Linux,
`http_proxy=http://user:pw@proxy:3128`) and answers the proxy's 407 with
them (Basic, Digest or NTLM, as the proxy asks); for SOCKS 5 it logs in with
them. The port sends them as Basic `Proxy-Authorization` with the first
request (caspar-web, media info, and reqwest in the updater and sheets) and
logs in to SOCKS 5 the same way (`web/proxy-credentials-sent-first`). Windows
and macOS settings carry no credentials (Qt on macOS also looks in the
keychain after a 407; the port does not).

## Locked-down machines (299)

`oracle/failure_modes/build.sh` runs the C++ `DatabaseManager` as an ordinary
user (`nobody` when the script runs as root) on each case; the `perm ...`
cases of `crates/caspar-e2e/tests/failure_modes/golden/original.txt` are its
answers and `crates/caspar-e2e/tests/failure_modes/permissions.rs` holds the
port to them.

| Case | C++ client | Rust client |
|---|---|---|
| Database file read-only | Opens; every settings write logs `[C] Failed to execute sql query: UPDATE ... attempt to write a readonly database Unable to fetch row` and the old value stays | Same line, same value |
| Database folder read-only (no journal can be made) | Same as above | Same |
| Database the user may not read | `[C] Unable to open database`, then `qFatal` at `CREATE TABLE BlendMode` with an empty error: the client closes at start | Reported in the window ("unable to open database file"), the window stays up (`core/clientcore-main-cpp-s-start-stop`) |
| Home folder where `.CasparCG` cannot be made | Same as the unreadable database: closes at start | Same as the unreadable database: reported |
| Home path with spaces and non-ASCII (`Thé Studio/ホーム dir`) | Works | Works |
| Installed where the user may not write (Program Files without admin rights) | The update staging folder cannot be made: "Could not write to <folder>", no install offered | Same text (`an_install_folder_the_user_may_not_write_says_so` in `crates/caspar-updater/tests/client_update.rs`) |
| Rundown saved to a read-only file or folder | `QFile::open` fails silently: nothing is said | "Could not save <file>" (item 144, `rundown-io/save-cannot-written-says-so`) |
| Log folder not writable | No log file, nothing said | No log file; the client runs |

The permission tests need file modes to be enforced, so they run on CI (an
ordinary user) and say "skipped" when run as root. Windows ACLs (a non-admin
user on a locked-down image) are not exercised on CI; the cases above are the
ones Windows refuses the same way (`ERROR_ACCESS_DENIED` where Unix gives
`EACCES`), and the messages come from the same code paths.
