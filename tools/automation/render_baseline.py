"""Read an existing 11-case stable Balanced baseline. Never launches a program."""
import argparse
import csv
import json
from pathlib import Path

from metrics import parse

CASES = {
    "still": ("walk", "baseline", "still"),
    "spin": ("walk", "baseline", "spin"),
    "walk": ("walk", "baseline", "full"),
    "build": ("build", "baseline", "full"),
    "coast": ("glide", "coast", "full"),
    "high": ("glide", "high", "full"),
    **{view: ("walk", "baseline", view) for view in ("fixed", "faronly", "nearonly", "nohud", "sky")},
}
# Treat firmware and available memory configuration as part of a hardware run.
CONDITIONS = ("git", "target", "language", "seed", "duration_s", "capture", "profile", "rust_opt",
              "clip", "budget_ms", "cpu_mhz", "bus_mhz", "sdk", "emulator", "firmware", "model_id",
              "partition_bytes")
REQUIRED = ("git", "target", "seed", "duration_s", "capture", "profile", "clip", "budget_ms",
            "cpu_mhz", "bus_mhz", "sdk")
TIMINGS = ("cpu_us", "submit_us", "ge_wait_us", "vblank_us", "meshing_us", "lod_us")
COUNTERS = ("sum_faces", "sum_vertices", "sum_calls", "matrix_sets", "texture_sets", "writeback_bytes")


def trial(folder, *, frame_rows=None):
    info = json.loads((folder / "result.json").read_text())
    if info["result"] != "ok" or info["phase"] != "done":
        raise ValueError("incomplete trial")
    # Re-read the PSP's counters, identity and all raw frame intervals.
    timeline = [] if info.get("timeline") else None
    measured = parse((folder / "stdout.log").read_text(), info["run_id"], info["build_id"],
                     info["git"][:12], info["duration_s"], info["scenario"], info["mode"], info["seed"],
                     info["view"], info["detail_radius"], info["far_m"], info["renderer"],
                     timeline=timeline)
    if timeline is not None:
        with (folder / "timeline.csv").open(newline="") as stream:
            actual = list(csv.reader(stream))
        expected = [list(timeline[0]), *[list(map(str, r.values())) for r in timeline]]
        if info.get("target") != "ppsspp" or actual != expected:
            raise ValueError("frame timeline does not match PPSSPP log")
    for key, value in measured.items():
        if key not in info or info[key] != value:
            raise ValueError(f"{folder.name}: {key} differs from raw log")
    expected = (*TIMINGS, *COUNTERS, "mesh_peak_bytes", "free_bytes", "peak_fallback", "peak_pending",
                "center_misses", "rejected", "missed_vblanks", "swaps_without_vblank")
    if not measured.keys() >= set(expected):
        raise ValueError(f"{folder.name}: missing raw counters")
    if frame_rows is not None:
        if timeline is None:
            raise ValueError("missing flight timeline")
        frame_rows.extend(timeline)
    return info


def suite(rows):
    table = {}
    reference = None
    for row in rows:
        if row.get("timeline"):
            raise ValueError("a frame timeline is not a baseline measurement")
        route = (row["scenario"], row["mode"], row["view"])
        name = next((k for k, v in CASES.items() if route == v), None)
        if not name or name in table:
            raise ValueError(f"unexpected or duplicate case {route}")
        if (row["dirty"] or row["language"] != "rust" or row["target"] not in ("ppsspp", "psp")
                or row["renderer"] != "stable" or row["terrain"] != "balanced"
                or (row["detail_radius"], row["far_m"], row["radius"], row["distance_m"]) != (6, 512, 6, 512)):
            raise ValueError(f"{name}: expected a clean Rust stable Balanced trial")
        keys = ("emulator",) if row["target"] == "ppsspp" else ("firmware", "model_id", "partition_bytes")
        if any(row.get(k) is None for k in REQUIRED + keys):
            raise ValueError(f"{name}: missing platform or build identity")
        identity = tuple(row.get(k) for k in CONDITIONS)
        if reference is not None and reference != identity:
            raise ValueError(f"{name}: different build, system or workload settings")
        reference = identity
        table[name] = row
    missing = CASES.keys() - table.keys()
    if missing:
        raise ValueError(f"missing cases {sorted(missing)}")
    return table


def markdown(table):
    output = []

    def line(fields):
        output.append("| " + " | ".join(map(str, fields)) + " |")

    def header(names):
        fields = names.split()
        line(fields)
        line(["---"] + ["---:"] * (len(fields)-1))

    header("場面 枚 fps Low p50 p95 p99 CPU 送信 GE待 縦待 面生成 遠景 逸失 帰線なし")
    for name in CASES:
        r = table[name]
        n = r["frames"]
        line([name, n, *(f"{r[k]:.3f}" for k in ("fps", "low_1pct_fps", "median_ms", "p95_ms", "p99_ms")),
              *(f"{r[k]/n/1000:.3f}" for k in TIMINGS), r["missed_vblanks"], r["swaps_without_vblank"]])
    output.append("")
    header("場面 面 頂点 Draw 行列 Tex WB 容量 空き 補完 待ち 中心欠落 拒否")
    for name in CASES:
        r = table[name]
        line([name, *(f"{r[k]/r['frames']:.1f}" for k in COUNTERS),
              *(f"{r[k]/1024:.1f}" for k in ("mesh_peak_bytes", "free_bytes")),
              r["peak_fallback"], r["peak_pending"], r["center_misses"], r["rejected"]])
    return "\n".join(output)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folders", type=Path, nargs="+", help="trial folders containing result.json and stdout.log")
    args = parser.parse_args()
    print(markdown(suite(trial(path) for path in args.folders)))
