#!/usr/bin/env python3
"""Turn capture.py's recordings into a transcript and compare two of them.

    compare.py transcript CAPTURE_DIR            print one transcript
    compare.py CPP_DIR RUST_DIR [--report FILE]  compare, exit 1 on a difference

A transcript has two parts.

`== wire`: every event on the AMCP port in time order: connection attempts
(`SYN`), refusals (`RST`), connections opening and closing, the server going
`down` and `up`, and each line the client wrote, byte for byte
(`conn 1 > VERSION SERVER\\r\\n`). Each event carries `+<gap>`: seconds since
the event before it (the first: since the client was started). The gap is
what the order and the timing of the client's timers decide (polling
interval, thumbnail spacing, reconnect timer), and it does not depend on
how long the two programs take to start.

`== sockets`: every IPv4/IPv6 socket the client opened, with what it did to
it: `tcp connect amcp`, `udp bind OscMonitorPort`, `setsockopt SO_KEEPALIVE
1`, `sendto <port name>`, from strace. Ports are named from capture.py's
`ports` file; any other is `address:port`.

Two transcripts are the same when the events, conn numbers and bytes are
equal and in the same order; every gap of the client's own events differs
by at most 0.4 s or 1 %, whichever is more (4 s for the first of a stream,
counted from the start); and the two have the same distinct sockets. Socket
options that differ on purpose are in ALLOWED with the DIFFERENCES.md id
that approves them, options with no effect on the wire in NO_WIRE_EFFECT,
and differences still open in KNOWN.
"""
import os
import re
import sys
import time

# Differences approved in DIFFERENCES.md: (regex on the socket, regex on
# one of its actions, id).
ALLOWED = [
    (r"^tcp amcp:", r"^setsockopt (SO_KEEPALIVE|TCP_KEEPIDLE|TCP_KEEPINTVL|TCP_KEEPCNT|TCP_USER_TIMEOUT)\b",
     "amcp/tcp-keepalive"),
    (r"^tcp amcp:", r"^setsockopt TCP_NODELAY 1$", "amcp/tcp-nodelay"),
]

# Socket options that put nothing different on the wire: setting the
# default (Nagle on), and on HTTP sockets keepalive with the system's own
# two-hour idle time, which QNAM switches on after a proxy tunnel is up and
# reqwest before connecting: no probe within any recording.
NO_WIRE_EFFECT = [
    (r"^tcp ", r"^setsockopt TCP_NODELAY 0$"),
    (r"^tcp (?!amcp:)", r"^setsockopt (SO_KEEPALIVE 1|TCP_KEEPIDLE 7200)$"),
]


# Known differences not fixed yet, each with the note that tracks it:
# (regex on the C++ event, regex on the Rust event, note). A stream with one
# is compared only up to that event.
KNOWN = [
    (r"^proxy \d+ > Proxy-Connection: keep-alive", r"^proxy \d+ > Host: ",
     "updater CONNECT head is reqwest's (docs/parity/wire-traffic.md)"),
]


def read_ports(capture):
    names = {}
    with open(os.path.join(capture, "ports")) as f:
        for line in f:
            name, port = line.split()
            names[int(port)] = name
    return names


def stream_of(event):
    """`proxy` for the HTTP proxy's events, `amcp` for everything else."""
    return "proxy" if event.startswith("proxy ") else "amcp"


def wire_events(capture):
    events = []
    with open(os.path.join(capture, "server.log"), encoding="utf-8") as f:
        for raw in f:
            ms, event = raw.rstrip("\n").split("\t", 1)
            events.append((int(ms), 1, event))
    syn = os.path.join(capture, "syn.log")
    if os.path.exists(syn):
        with open(syn) as f:
            for raw in f:
                ms, event = raw.split()
                # A SYN goes before the open it leads to when they share a ms.
                events.append((int(ms), 0, event))
    events.sort(key=lambda e: (e[0], e[1]))
    with open(os.path.join(capture, "launched")) as f:
        launched = int(f.read().strip())
    # Gaps are counted within a stream: the update check's timer and the
    # AMCP timers do not wait for each other. What the server does (`up`,
    # `down` and the closes that go with it) is in the order but is no
    # client's timing, so it is no anchor for the next gap either.
    previous = {}
    out = []
    for ms, _, event in events:
        stream = stream_of(event)
        out.append((event, (ms - previous.get(stream, launched)) / 1000.0))
        if not server_side(event):
            previous[stream] = ms
    return out


def server_side(event):
    return event in ("up", "down") or event.endswith(" close")
    return out


SYSCALL = re.compile(r"^(?:\d+\s+)?[\d:.]+\s+(\w+)\((\d+|[A-Z_]+)?(.*)\)\s+=\s+(-?\d+)")


def socket_lifetimes(capture, names):
    """Every inet socket in strace.log as `kind target; actions`."""
    current = {}
    done = []
    path = os.path.join(capture, "strace.log")
    with open(path, encoding="utf-8", errors="replace") as f:
        lines = f.read().splitlines()
    # strace splits a call another thread interrupted into "unfinished" and
    # "resumed" halves; join them back.
    pending = {}
    joined = []
    for line in lines:
        m = re.match(r"^(\d+)\s+(.*)$", line)
        pid, rest = (m.group(1), m.group(2)) if m else ("0", line)
        if rest.endswith("<unfinished ...>"):
            pending[pid] = rest[:-len("<unfinished ...>")].rstrip()
            continue
        r = re.match(r"^[\d:.]+\s+<\.\.\. \w+ resumed>(.*)$", rest)
        if r and pid in pending:
            rest = pending.pop(pid) + r.group(1)
        joined.append(rest)
    ended = None
    ended_path = os.path.join(capture, "ended")
    if os.path.exists(ended_path):
        with open(ended_path) as f:
            stamp = int(f.read().strip()) / 1000.0
        local = time.localtime(stamp)
        ended = local.tm_hour * 3600 + local.tm_min * 60 + local.tm_sec + stamp % 1
    for rest in joined:
        m = re.match(r"^(\d+):(\d+):([\d.]+)\s+(\w+)\((.*)\)\s+=\s+(-?\d+)", rest)
        if not m:
            continue
        # What the client does after the recording ended (quitting) is not
        # connect or idle.
        at = int(m.group(1)) * 3600 + int(m.group(2)) * 60 + float(m.group(3))
        if ended is not None and at > ended:
            break
        m = re.match(r"^[\d:.]+\s+(\w+)\((.*)\)\s+=\s+(-?\d+)", rest)
        call, args, result = m.group(1), m.group(2), int(m.group(3))
        if call == "socket":
            if result < 0:
                continue
            family = args.split(",")[0].strip()
            kind = "tcp" if "SOCK_STREAM" in args else "udp" if "SOCK_DGRAM" in args else "other"
            if result in current:
                done.append(current[result])
            current[result] = {"family": family, "kind": kind, "target": None, "actions": []}
            continue
        fd = args.split(",")[0].strip()
        if not fd.isdigit() or int(fd) not in current:
            continue
        life = current[int(fd)]
        port = re.search(r"sin6?_port=htons\((\d+)\)", args)
        address = re.search(r'inet_(?:addr|pton)\((?:AF_INET6, )?"([^"]+)"', args)
        port_name = names.get(int(port.group(1)), "%s:%s" % (address.group(1) if address else "?", port.group(1))) if port else None
        if port and int(port.group(1)) == 0:
            port_name = "any"
        if call in ("connect", "bind") and port_name:
            life["target"] = life["target"] or port_name
            life["actions"].append("%s %s" % (call, port_name))
        elif call == "setsockopt":
            parts = [p.strip() for p in args.split(",")]
            option = parts[2] if len(parts) > 2 else "?"
            if option == "SO_OOBINLINE":
                continue  # Qt sets it on every TCP socket; it only changes how urgent data is read
            value = parts[3].strip("[]") if len(parts) > 3 else ""
            life["actions"].append("setsockopt %s %s" % (option, value))
        elif call in ("sendto", "sendmsg") and port_name:
            action = "%s %s" % (call.replace("sendmsg", "sendto"), port_name)
            if action not in life["actions"]:
                life["actions"].append(action)
    done.extend(current.values())
    out = []
    for life in done:
        if life["family"] not in ("AF_INET", "AF_INET6") or not life["actions"]:
            continue
        actions = sorted(set(life["actions"]))
        out.append("%s %s: %s" % (life["kind"], life["target"] or "-", "; ".join(actions)))
    return sorted(out)


def transcript(capture):
    names = read_ports(capture)
    lines = ["== wire"]
    lines += ["%s\t+%.3f" % (event, gap) for event, gap in wire_events(capture)]
    lines += ["== sockets"]
    lines += socket_lifetimes(capture, names)
    return lines


def known(cpp_line, rust_line):
    """Whether a differing pair of events is a known open difference."""
    return any(re.search(a, cpp_line) and re.search(b, rust_line) for a, b, _ in KNOWN)


def allowed(head, action):
    for socket_pattern, action_pattern, ident in ALLOWED:
        if re.search(socket_pattern, head) and re.search(action_pattern, action):
            return ident
    return None


def strip_allowed(line):
    """A sockets line without the actions DIFFERENCES.md approves or that
    change nothing on the wire."""
    head, _, actions = line.partition(": ")
    kept = [a for a in actions.split("; ")
            if not allowed(head + ":", a)
            and not any(re.search(sp, head + ":") and re.search(ap, a) for sp, ap in NO_WIRE_EFFECT)]
    return "%s: %s" % (head, "; ".join(kept))


def compare(cpp_dir, rust_dir):
    problems = []
    for stream in ("amcp", "proxy"):
        cpp = [e for e in wire_events(cpp_dir) if stream_of(e[0]) == stream]
        rust = [e for e in wire_events(rust_dir) if stream_of(e[0]) == stream]
        for i in range(max(len(cpp), len(rust))):
            a = cpp[i] if i < len(cpp) else None
            b = rust[i] if i < len(rust) else None
            if a is None or b is None or a[0] != b[0]:
                if not (a and b and known(a[0], b[0])):
                    problems.append("%s event %d: C++ %r, Rust %r" % (stream, i + 1, a, b))
                break
            # The first event of a stream is counted from the start, which
            # each program takes its own time over.
            tolerance = 4.0 if i == 0 else max(0.4, 0.01 * a[1])
            if not server_side(a[0]) and abs(a[1] - b[1]) > tolerance:
                problems.append("%s event %d %s: C++ +%.3f s, Rust +%.3f s" % (stream, i + 1, a[0], a[1], b[1]))
    cs = [strip_allowed(line) for line in socket_lifetimes(cpp_dir, read_ports(cpp_dir))]
    rs = [strip_allowed(line) for line in socket_lifetimes(rust_dir, read_ports(rust_dir))]
    # Distinct sockets, not how many: Qt tries again on the same socket, a
    # tokio connect takes a new one each time; the attempts are in the wire
    # part (SYN).
    for line in sorted(set(cs) ^ set(rs)):
        problems.append("socket %r: %s only" % (line, "C++" if line in cs else "Rust"))
    return problems


def main():
    if sys.argv[1] == "transcript":
        print("\n".join(transcript(sys.argv[2])))
        return
    problems = compare(sys.argv[1], sys.argv[2])
    for p in problems:
        print(p)
    if not problems:
        print("same wire traffic")
    sys.exit(1 if problems else 0)


if __name__ == "__main__":
    main()
