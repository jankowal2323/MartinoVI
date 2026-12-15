#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Summarise a LARP_FRAMETIME_LOG csv: average FPS, 1% / 0.1% low, frame-time
percentiles, pacing against a target interval, and memory peaks.

    python scripts/frametime_stats.py run.csv [--skip-s 20] [--target-fps 30] [--markdown]

--skip-s drops the first seconds (loading, shader warm-up) from the frame
statistics; memory peaks cover the whole run.
"""
import argparse
import csv
import statistics


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("csv")
    ap.add_argument("--skip-s", type=float, default=20.0)
    ap.add_argument("--until-s", type=float, default=None)
    ap.add_argument("--target-fps", type=float, default=30.0)
    ap.add_argument("--markdown", action="store_true")
    a = ap.parse_args()

    dts, mem = [], {k: [] for k in ("vram_used_mb", "vram_budget_mb", "shared_used_mb", "working_set_mb", "commit_mb", "avail_phys_mb")}
    with open(a.csv, newline="") as f:
        for row in csv.DictReader(f):
            for k in mem:
                if row.get(k):
                    mem[k].append(int(row[k]))
            t = float(row["t_ms"]) / 1000.0
            if int(row["frame"]) == 1 or t < a.skip_s or (a.until_s is not None and t > a.until_s):
                continue
            dts.append(float(row["dt_ms"]))
    if len(dts) < 100:
        raise SystemExit(f"only {len(dts)} frames after --skip-s; run longer")

    s = sorted(dts)
    n = len(s)
    q = lambda p: s[min(n - 1, round((n - 1) * p))]
    worst = lambda frac: statistics.fmean(s[-max(1, int(n * frac)):])
    budget = 1000.0 / a.target_fps
    seconds = sum(dts) / 1000.0
    r = {
        "frames": n,
        "seconds": round(seconds, 1),
        "avg_fps": round(n / seconds, 2),
        "1%_low_fps": round(1000.0 / worst(0.01), 2),
        "0.1%_low_fps": round(1000.0 / worst(0.001), 2),
        "frametime_avg_ms": round(statistics.fmean(dts), 2),
        "frametime_p50_ms": round(q(0.5), 2),
        "frametime_p99_ms": round(q(0.99), 2),
        "frametime_max_ms": round(s[-1], 2),
        "frametime_stdev_ms": round(statistics.pstdev(dts), 2),
        f"frames_over_{budget * 1.1:.1f}ms_%": round(100.0 * sum(d > budget * 1.1 for d in dts) / n, 2),
        "stutters_over_100ms": sum(d > 100.0 for d in dts),
    }
    for k, v in mem.items():
        if v:
            r[f"{k}_max"] = max(v)
            r[f"{k}_min" if k == "avail_phys_mb" else f"{k}_median"] = min(v) if k == "avail_phys_mb" else int(statistics.median(v))
    if a.markdown:
        print("| metric | value |\n|---|---|")
        for k, v in r.items():
            print(f"| {k} | {v} |")
    else:
        for k, v in r.items():
            print(f"{k:28} {v}")


if __name__ == "__main__":
    main()
