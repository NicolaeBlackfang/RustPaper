#!/usr/bin/env python3
"""Measure RustPaper's real memory (PSS/RSS) and CPU on Linux.

Usage:
  python3 tools/bench.py --label idle --pid 752 --seconds 3
  python3 tools/bench.py --label layer-shell --seconds 8 -- \
      ./target/release/rustpaper --file /path/to/video.mp4
  python3 tools/bench.py --label plasma --pid <plasmashell-pid> --seconds 8

PSS (proportional set size) is the fair number for shared libraries; RSS
overstates memory because it counts shared pages in full for every process.
"""

import argparse
import os
import subprocess
import sys
import time

HZ = os.sysconf("SC_CLK_TCK")
PAGE_KB = os.sysconf("SC_PAGE_SIZE") // 1024


def proc_stat(pid):
    try:
        with open(f"/proc/{pid}/stat", "r") as f:
            data = f.read()
    except OSError:
        return None
    # comm can contain spaces/parentheses; split after the last ')'
    end = data.rfind(")")
    if end < 0:
        return None
    fields = data[end + 2 :].split()
    # fields[0] = state, [1] = ppid, [11] = utime, [12] = stime
    try:
        return {
            "comm": data[data.find("(") + 1 : end],
            "state": fields[0],
            "ppid": int(fields[1]),
            "utime": int(fields[11]),
            "stime": int(fields[12]),
        }
    except (IndexError, ValueError):
        return None


def smaps_rollup(pid):
    rss = pss = None
    try:
        with open(f"/proc/{pid}/smaps_rollup", "r") as f:
            for line in f:
                if line.startswith("Rss:"):
                    rss = int(line.split()[1])
                elif line.startswith("Pss:"):
                    pss = int(line.split()[1])
    except OSError:
        pass
    return rss, pss


def tree(roots):
    """Return live root PIDs plus all their descendants."""
    all_stats = {}
    for entry in os.listdir("/proc"):
        if entry.isdigit():
            st = proc_stat(int(entry))
            if st:
                all_stats[int(entry)] = st
    children = {}
    for pid, st in all_stats.items():
        children.setdefault(st["ppid"], []).append(pid)
    found = set()
    stack = [p for p in roots if p in all_stats]
    while stack:
        pid = stack.pop()
        if pid in found:
            continue
        found.add(pid)
        stack.extend(children.get(pid, []))
    return sorted(found)


def snapshot(roots):
    pids = tree(roots)
    rows = []
    total_rss = total_pss = total_ticks = 0
    for pid in pids:
        st = proc_stat(pid)
        rss, pss = smaps_rollup(pid)
        rss = rss or 0
        pss = pss or 0
        ticks = st["utime"] + st["stime"]
        rows.append((pid, st["comm"], rss, pss, ticks))
        total_rss += rss
        total_pss += pss
        total_ticks += ticks
    return rows, total_rss, total_pss, total_ticks


def fmt_mb(kb):
    return f"{kb / 1024:.1f}"


def run(label, roots, seconds, interval=0.5, command=None):
    proc = None
    if command:
        proc = subprocess.Popen(command, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
        roots = list(roots) + [proc.pid]

    t0 = time.monotonic()
    s0 = snapshot(roots)
    rss_samples, pss_samples = [], []
    cpu_prev = s0[3]
    cpu_time_prev = t0
    cpu_pcts = []
    last_rows = s0[0]

    try:
        while True:
            time.sleep(min(interval, max(0.05, seconds - (time.monotonic() - t0))))
            now = time.monotonic()
            s = snapshot(roots)
            if s[0]:
                last_rows = s[0]
                rss_samples.append(s[1])
                pss_samples.append(s[2])
                dt = now - cpu_time_prev
                if dt > 0 and s[3] >= cpu_prev:
                    cpu_pcts.append(((s[3] - cpu_prev) / HZ / dt) * 100.0)
                cpu_prev, cpu_time_prev = s[3], now
            if now - t0 >= seconds or (proc is not None and proc.poll() is not None):
                break
    finally:
        if proc is not None and proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                proc.kill()
                proc.wait()
        if proc is not None:
            err = proc.stderr.read().decode(errors="replace").strip()
            if err:
                print(f"  player stderr: {err[:400]}", file=sys.stderr)

    print(f"=== {label} ({seconds:.1f}s) ===")
    for pid, comm, rss, pss, _ in last_rows:
        print(f"  {pid:>7}  {comm:<24} RSS {fmt_mb(rss):>7} MB   PSS {fmt_mb(pss):>7} MB")
    if not rss_samples:
        print("  (no processes found)")
        return
    print(
        f"  TOTAL avg/peak: RSS {fmt_mb(sum(rss_samples)/len(rss_samples))}"
        f"/{fmt_mb(max(rss_samples))} MB   "
        f"PSS {fmt_mb(sum(pss_samples)/len(pss_samples))}/{fmt_mb(max(pss_samples))} MB   "
        f"CPU avg/peak {sum(cpu_pcts)/max(1,len(cpu_pcts)):.1f}%/{max(cpu_pcts, default=0):.1f}%"
    )


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--label", default="measure")
    ap.add_argument("--pid", type=int, action="append", default=[])
    ap.add_argument("--seconds", type=float, default=6.0)
    ap.add_argument("command", nargs=argparse.REMAINDER)
    args = ap.parse_args()
    cmd = args.command
    if cmd and cmd[0] == "--":
        cmd = cmd[1:]
    run(args.label, args.pid, args.seconds, command=cmd or None)


if __name__ == "__main__":
    main()
