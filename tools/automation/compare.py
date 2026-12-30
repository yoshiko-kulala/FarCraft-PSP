"""Compare two timed trials from the same platform, including historical logs."""
import argparse
import html
import json
from pathlib import Path

CONDITIONS = ("target", "scenario", "mode", "language", "seed", "duration_s", "capture",
              "cpu_mhz", "bus_mhz", "partition_bytes", "distance_m", "radius", "profile",
              "emulator", "firmware", "model_id", "sdk")


def read(folder, *, frame_rows=None):
    r = json.loads((folder / "result.json").read_text())
    if r.get("timeline"):
        from render_baseline import trial
        frames = []
        r = trial(folder, frame_rows=frames)
        prepared = [row["survey_us"] + row["meshing_us"] + row.get("guard_us", 0) for row in frames]
        if "horizon_us" in r and "guard_us" not in r:
            r.update(total_horizon_us=r["horizon_us"], peak_total_horizon_us=r["peak_horizon_us"],
                     total_over_500us_frames=r["over_500us_frames"])
        r.update(peak_preparation_us=max(prepared),
                 over_budget_frames=sum(t > r["budget_ms"] * 1000 for t in prepared),
                 final_pending=frames[-1]["pending"])
        if frame_rows is not None:
            frame_rows.extend(frames)
        samples = [row["frame_us"] for row in frames]
    else:
        prefix = f"PV {r['run_id']} US "
        samples = [int(us) for line in (folder / "stdout.log").read_text().splitlines()
                   if line.startswith(prefix) for us in line[len(prefix):].split()]
    if (r["result"] != "ok" or len(samples) != r["frames"] or
            sum(samples) != r["elapsed_us"] or min(samples) <= 0):
        raise ValueError("invalid samples")
    r["slow_fraction"] = sum(v >= 50000 for v in samples) / len(samples)
    if "lod_us" in r:
        for key in ("lod_us", "guard_us"):
            r[key + "_per_frame"] = r.get(key, 0) / r["frames"]
        r["total_lod_us_per_frame"] = r["lod_us_per_frame"] + r["guard_us_per_frame"]
    return r, samples


def regressions(a, b):
    if (bool(a.get("timeline")) != bool(b.get("timeline"))
            or ("horizon_us" in a) != ("horizon_us" in b)):
        raise ValueError("different flight instrumentation")
    if ("ahead_frames" in a) != ("ahead_frames" in b):
        raise ValueError("different simulation clocks")
    if a.get("view","full") != b.get("view","full"):
        raise ValueError("different view")
    different = [k for k in CONDITIONS if a.get(k) != b.get(k)]
    if different:
        raise ValueError(f"different conditions {different}")
    issues = [k for k in ("center_misses", "rejected") if b.get(k, 0)]
    for key, allowance in (("fps", .03), ("low_1pct_fps", .10)):
        if b[key] < a[key] * (1 - allowance):
            issues.append(key)
    if b["slow_fraction"] > a["slow_fraction"] + .03:
        issues.append("50 ms")
    if b.get("mesh_peak_bytes", 0) > 8 << 20:
        issues.append("mesh capacity")
    if b["target"] == "psp" and any(b[k+"_after"] < b[k+"_before"] for k in ("free", "largest")):
        issues.append("memory")
    return issues


def culling_issues(a, b, before, after, *, same_draws=False):
    """Check matched PPSSPP runs in which only invisible draws may be removed."""
    if any(r["target"] != "ppsspp" or not r["capture"] for r in (a, b)):
        raise ValueError("culling checks require two PPSSPP captures")
    if a.get("clip","standard") != b.get("clip","standard"):
        raise ValueError("different clipping precision")
    if any(a[k] != b[k] for k in ("terrain", "budget_ms", "rust_opt")):
        raise ValueError("different rendering conditions")
    issues = [k for k in ("frames", "ticks", "player_x", "player_y", "player_z",
                          "sum_pending", "sum_fallback", "generated", "switches") if a[k] != b[k]]
    if same_draws:
        issues += [k for k in ("sum_faces", "sum_vertices", "sum_calls", "matrix_sets", "texture_sets",
                               "writeback_bytes", "peak_fallback", "peak_pending", "tiles")
                   if a[k] != b[k]]
        if min(b["sum_faces"], b["sum_vertices"], b["sum_calls"]) <= 0:
            issues.append("empty draw")
    else:
        issues += [k for k in ("sum_faces", "sum_vertices") if b[k] > a[k] or b[k] <= 0]
    if a["center_misses"] or a["rejected"]:
        issues.append("invalid terrain reference")
    if not before.startswith(b"\x89PNG\r\n\x1a\n") or before != after:
        issues.append("final PNG")
    return issues


def splice_issues(a, b, before, after):
    """Keep the exact reference draw stream while allowing smaller dirty ranges."""
    issues = culling_issues(a, b, before, after)
    for key in ("sum_faces", "sum_vertices", "sum_calls", "matrix_sets", "texture_sets",
                "peak_fallback", "peak_pending", "tiles", "vertex_bytes", "index_bytes"):
        if a[key] != b[key] and key not in issues:
            issues.append(key)
    if not 0 < b["writeback_bytes"] <= a["writeback_bytes"]:
        issues.append("writeback_bytes")
    if b["center_misses"] or b["rejected"] or b["sum_calls"] <= 0:
        issues.append("incomplete terrain")
    if b["lod_bytes"] > a["lod_bytes"] + 2048:
        issues.append("seam scratch")
    return issues


def grid_issues(a, b, before, after):
    """Identical triangle submission, with fewer distinct far vertices."""
    issues = culling_issues(a, b, before, after)
    for key in ("sum_faces", "sum_calls", "matrix_sets", "texture_sets",
                "peak_fallback", "peak_pending", "tiles"):
        if a[key] != b[key] and key not in issues:
            issues.append(key)
    for key in ("sum_vertices", "lod_bytes", "vertex_bytes"):
        if not 0 < b[key] < a[key] and key not in issues:
            issues.append(key)
    if b["writeback_bytes"] > a["writeback_bytes"]:
        issues.append("writeback_bytes")
    if b["center_misses"] or b["rejected"] or b["sum_calls"] <= 0:
        issues.append("incomplete terrain")
    return issues


def building_issues(a, b, before, after):
    """Compare completed edits independently of the number of frames presented."""
    if any(r["target"] != "ppsspp" or r["scenario"] != "build" or not r["capture"] for r in (a, b)):
        raise ValueError("building checks require two PPSSPP build captures")
    if any(a[k] != b[k] for k in ("view", "terrain", "budget_ms", "rust_opt", "clip")):
        raise ValueError("different building conditions")
    issues = [k for k in ("ticks", "player_x", "player_y", "player_z", "edits", "changes",
                          "ram_save_version", "ram_save_bytes", "ram_extension_bytes")
              if a[k] != b[k]]
    if a.get("initial_changes", 0) != b.get("initial_changes", 0):
        issues.append("initial changes")
    for r in (a, b):
        if (r["rejected"] or r["center_misses"] or not r["ram_restored"]
                or min(r["edits"], r["edit_batches"], r["sum_faces"], r["sum_calls"]) <= 0):
            issues.append("incomplete building run")
            break
    if not before.startswith(b"\x89PNG\r\n\x1a\n") or before != after:
        issues.append("final PNG")
    return issues


def flight_events(rows):
    """Compare changes in order, without pairing frames across different rates."""
    if not rows or "rebuilt" not in rows[0]:
        raise ValueError("requires a flight timeline with terrain counters")
    fields = ("moved", "published", "rebuilt", "mask_changes", "deferred", "pending", "fallback")
    return [tuple(r[k] for k in fields) for r in rows
            if r["moved"] or r["published"] or r["rebuilt"] or r["mask_changes"]]


def flight_issues(a, b, left, right, before, after):
    if any(r["target"] != "ppsspp" or r["scenario"] != "glide" or not r["capture"] for r in (a, b)):
        raise ValueError("requires two PPSSPP flight captures")
    if any(a[k] != b[k] for k in ("terrain", "budget_ms", "rust_opt", "clip")):
        raise ValueError("different flight conditions")
    issues = [k for k in ("ticks", "player_x", "player_y", "player_z", "generated", "switches",
                          "tiles", "peak_pending", "peak_fallback", "writeback_bytes")
              if a[k] != b[k]]
    first, second = flight_events(left), flight_events(right)
    if not first or first != second:
        issues.append("ordered terrain events")
    for row in (a, b):
        if row["center_misses"] or row["rejected"] or row["swaps_without_vblank"]:
            issues.append("incomplete or unsynchronized flight")
            break
    if not before.startswith(b"\x89PNG\r\n\x1a\n") or before != after:
        issues.append("final PNG")
    return issues


def flight_chart(rows, queue_limit):
    """Show measured work and outstanding terrain on separate shared scales."""
    total = sum(r["frame_us"] for r in rows)
    elapsed = 0
    work, queue = [], []
    for row in rows:
        elapsed += row["frame_us"]
        x = 40 + 840 * elapsed / total
        work.append(f'{x:.2f},{153 - min(row["work_us"], 32000) * 0.004:.2f}')
        queue.append(f'{x:.2f},{268 - row["pending"] * 75 / queue_limit:.2f}')
    return ('<svg viewBox="0 0 900 280" role="img" aria-label="画面交換前の処理時間と生成待ち">'
            '<g fill="white" font-size="14"><text x="40" y="17">CPU 処理と GE 完了待ち　上限 32 ms</text>'
            '<text x="2" y="91">16.68</text><text x="40" y="185">詳細地形の生成待ち</text>'
            f'<text x="5" y="202">{queue_limit}</text><text x="20" y="270">0</text></g>'
            '<path d="M40 86.27h840 M40 153h840 M40 193h840 M40 268h840" stroke="#617a88"/>'
            f'<polyline stroke="#c0a9f5" fill="none" points="{" ".join(work)}"/>'
            f'<polyline stroke="#88dfc5" fill="none" points="{" ".join(queue)}"/></svg>')


def horizon_table(rows):
    """Separate center changes, new detail meshes and far patch generation."""
    if not rows or "horizon_us" not in rows[0]:
        return ""
    buckets = {}
    for r in rows:
        key = (bool(r["moved"]), bool(r["published"]), bool(r["rebuilt"]))
        if "guard_us" in r:
            key += (r["guard_us"] > 0,)
        buckets.setdefault(key, []).append(r.get("total_horizon_us", r["horizon_us"]))
    cost = "遠景同期と転送、先読みの合計" if "guard_us" in rows[0] else "遠景同期と転送"
    lines = [f'<table><caption>{cost}　µs</caption>'
             '<tr><th>同じフレームで発生した更新</th><th>枚数</th><th>平均</th>'
             '<th>最大</th><th>500 µs 超</th></tr>']
    for flags, times in sorted(buckets.items()):
        label = " ＋ ".join(k for k, active in zip(("中心移動", "詳細反映", "遠景再生成", "先読み"), flags)
                           if active) or "更新なし"
        lines.append(f"<tr><td>{label}</td><td>{len(times)}</td><td>{sum(times)/len(times):.1f}</td>"
                     f"<td>{max(times)}</td><td>{sum(t > 500 for t in times)}</td></tr>")
    lines.append("</table>")
    return "".join(lines)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("--out", type=Path, required=True)
    checks = parser.add_mutually_exclusive_group()
    checks.add_argument("--check-same-draws", action="store_true",
                        help="require equal PPSSPP draw, state and upload counts as well as final PNG")
    checks.add_argument("--check-flight-events", action="store_true",
                        help="compare ordered terrain counters and final PNG across PPSSPP flight rates")
    checks.add_argument("--check-culling", action="store_true",
                        help="also compare PPSSPP simulation, mesh counts and final PNG")
    checks.add_argument("--check-splice", action="store_true",
                        help="require equal PPSSPP draws and final PNG with no additional cache writes")
    checks.add_argument("--check-grid", action="store_true",
                        help="require unchanged PPSSPP geometry, reduced vertex storage and identical final PNG")
    checks.add_argument("--check-building", action="store_true",
                        help="compare PPSSPP building counters, RAM restore and final PNG across frame rates")
    args = parser.parse_args()
    before_frames, after_frames = [], []
    a, first = read(args.before, frame_rows=before_frames)
    b, last = read(args.after, frame_rows=after_frames)
    issues = regressions(a, b)
    if args.check_flight_events:
        issues += flight_issues(a, b, before_frames, after_frames,
                                (args.before / "screen.png").read_bytes(),
                                (args.after / "screen.png").read_bytes())
    if args.check_splice:
        issues += splice_issues(a, b, (args.before / "screen.png").read_bytes(),
                                (args.after / "screen.png").read_bytes())
    if args.check_grid:
        issues += grid_issues(a, b, (args.before / "screen.png").read_bytes(),
                              (args.after / "screen.png").read_bytes())
    if args.check_building:
        issues += building_issues(a, b, (args.before / "screen.png").read_bytes(),
                                  (args.after / "screen.png").read_bytes())
    if args.check_culling or args.check_same_draws:
        issues += culling_issues(a, b, (args.before / "screen.png").read_bytes(),
                                 (args.after / "screen.png").read_bytes(), same_draws=args.check_same_draws)
    title = html.escape(f"{a['target']}  /  {a['scenario']}  /  {a['mode']}  /  {a['duration_s']} s")
    report = ['<!doctype html><meta charset="utf-8"><title>FarCraft PSP</title>',
              '<style>body{margin:4% auto;max-width:900px;background:#142634;color:#eff9ff;font:16px system-ui}td,th{padding:6px;text-align:right}svg{width:100%;background:#20394a}</style>',
              f"<h1>FarCraft PSP</h1><h2>{title}</h2>"]
    for row, times, samples, label, color in [
            (a, first, before_frames, "変更前", "#ffe19a"),
            (b, last, after_frames, "変更後", "#86e5d3")]:
        renderer = html.escape(str(row.get("renderer", "stable")))
        if samples:
            renderer += f'　{int(row["budget_ms"])} ms'
        if row.get("clip","standard") != "standard":
            renderer += " / clip " + html.escape(row["clip"])
        report.append(f'<h3>{label}　{renderer}　{row["fps"]:.2f} fps　1% Low {row["low_1pct_fps"]:.2f}　'
                      f'50 ms 以上 {row["slow_fraction"]:.2%}</h3>')
        t = 0
        points = []
        for us in times:
            t += us
            points.append(f"{40+840*t/row['elapsed_us']:.2f},{168-min(160,us/400):.2f}")
        report.append('<svg viewBox="0 0 900 188">')
        for y in (16, 33, 50):
            report.append(f'<path d="M40 {168-y*2.5}h840" stroke="#617a88"/><text x="4" y="{172-y*2.5}" fill="white">{y}</text>')
        report.append(f'<polyline stroke="{color}" fill="none" points="{" ".join(points)}"/></svg>')
        if samples:
            report.append(flight_chart(samples, max(1, a["peak_pending"], b["peak_pending"])))
            report.append(horizon_table(samples))
    if before_frames:
        report.append("<p>各条件の上段は画面交換間隔、紫は VBlank 待ちに入るまでの時間、緑は生成待ちの区画数。GE 完了待ちは CPU が同期待ちした時間。GPU の実行時間は未測定。予算超過は測量とメッシュ生成、遠景先読みの合計と設定値で比較し、繰り越しで使える分も超過に含める。</p>")
        change = b["sum_fallback"] / b["frames"] - a["sum_fallback"] / a["frames"]
        peak = b["peak_work_us"] - a["peak_work_us"]
        report.append(f'<p>変更前からの差　1 枚あたりの平均補完 {change:+.2f} 区画　最長処理 {peak:+d} µs</p>')
    report.append("<p>画面交換間隔は ms 単位で経過時間順に表示し、上限は 64 ms。</p><table>")
    report.append("<tr><th>指標</th><th>変更前</th><th>変更後</th></tr>")
    for key in ("frames", "sum_faces_per_frame", "sum_vertices_per_frame", "sum_calls_per_frame",
                "outside_vblank_wait_ms", "low_1pct_fps", "p95_ms", "p99_ms", "max_ms", "mesh_peak_bytes", "free_bytes",
                "cpu_us_per_frame", "ge_wait_us_per_frame", "vblank_us_per_frame", "peak_fallback",
                "peak_work_frame", "peak_work_us", "peak_preparation_us", "over_budget_frames",
                "missed_vblanks", "peak_pending", "pending_frames", "sum_fallback", "final_pending",
                "center_misses", "rejected", "sim_us", "survey_us", "meshing_us", "lod_us", "submit_us",
                "horizon_us", "marks_us", "peak_horizon_us", "over_500us_frames",
                "total_horizon_us", "peak_total_horizon_us", "total_over_500us_frames",
                "lod_us_per_frame", "guard_us_per_frame", "total_lod_us_per_frame",
                "guard_prepared", "guard_used", "display_list_bytes", "matrix_sets_per_frame",
                "partial_matrix_sets", "saved_matrix_bytes", "terrain_format_sets",
                "reused_formats", "saved_format_bytes", "ticks", "initial_changes", "changes",
                "edits", "edit_batches", "edit_max_us", "max_update_us", "ram_save_bytes"):
        if key in a or key in b:
            cells = "".join(f'<td>{round(r[key], 3) if key in r else "—"}</td>' for r in (a, b))
            report.append(f'<tr><th>{key}</th>{cells}</tr>')
    report.append("</table>")
    if args.check_flight_events:
        report.append(f"<p>地形更新のあるフレームは {len(flight_events(before_frames))} 枚と "
                      f"{len(flight_events(after_frames))} 枚。中心移動、詳細反映、遠景再生成、"
                      "マスクの変化、外周の残り、生成待ち、補完の件数を発生順に比較し、"
                      "最終画像と転送量を検査。途中の座標と画素は固定進行の録画で別に照合する。</p>")
    elif args.check_same_draws:
        report.append("<p>終点の PNG、地形の補完と生成待ち、描画回数、面、頂点、状態変更、書き戻し量の一致を検査。途中の画像は録画から別に比較する。</p>")
    elif args.check_splice:
        report.append("<p>終点の PNG、地形と描画量、状態変更、書き戻し量の増加がないことを検査。接続面の作業領域は 2 KiB まで。</p>")
    elif args.check_culling:
        report.append("<p>最終画像とシミュレーション、送信する地形の量を検査。途中の画像は別途比較する。</p>")
    report.append("<p>" + ("要確認　" + html.escape(", ".join(issues)) if issues else "検査合格") + "</p>")
    args.out.parent.mkdir(exist_ok=True, parents=True)
    args.out.write_text("\n".join(report))
    print(args.out, issues)
    if issues:
        raise SystemExit(1)


if __name__ == "__main__":
    main()
