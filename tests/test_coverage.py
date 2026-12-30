"""Coverage diagnostics on a moving 3 by 3 grid with negative coordinates."""
import json
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
import record


class CoverageTest(unittest.TestCase):
    terrain = dict(frames=4, capture_hz=30, detail_radius=1, peak_fallback=2, final_fallback=1)
    log = ("FC COVER 0 2 -2 -1 2 2 14 5 0 0\n"
           "FC COVER 1 4 -1 -1 1 1 14 2 0 0\n"
           "FC COVER 2 6 -1 -1 0 0 14 0 0 0\n"
           "FC COVER 3 8 -1 -1 1 1 14 0 2 0\n")

    def test_world_coordinate_survives_shift_and_end_does_not_imply_resolution(self):
        result = record.coverage_metrics(self.log, self.terrain, 14)
        self.assertEqual(result["intervals"], [
            dict(chunk=[-3, -2], start=0, end=1, frames=1, reason="evicted"),
            dict(chunk=[-1, -2], start=0, end=2, frames=2, reason="resident"),
            dict(chunk=[-1, -1], start=3, end=4, frames=1, reason="end")])
        self.assertEqual((result["longest_run"], result["longest_chunk_run"], result["peak_pending"]), (2, 2, 2))
        self.assertEqual((result["chunk_frames"], result["frames_with_fallback"], result["center_missing"]), (4, 3, 1))
        self.assertEqual(json.loads(json.dumps(result)), result)

    def test_different_missing_chunks_do_not_form_one_long_wait(self):
        log = "".join(f"FC COVER {i} {2*(i+1)} 0 0 1 1 14 {1 << (i%2)} 0 0\n" for i in range(4))
        result = record.coverage_metrics(log, self.terrain | dict(peak_fallback=1), 14)
        self.assertEqual((result["longest_run"], result["longest_chunk_run"]), (4, 1))
        self.assertEqual(len(result["intervals"]), 4)

    def test_wait_percentiles_exclude_evictions_and_unfinished_requests(self):
        from frame_diff import wait_summary
        stats = wait_summary(record.coverage_metrics(self.log, self.terrain, 14))
        self.assertEqual(stats, dict(resolved=1, p50=2, p95=2, evicted=1, unfinished=1,
                                     longest_observed=2, nearest_ring=0, central_5x5_chunk_frames=4))

    def test_a_missing_edge_moves_into_the_central_square(self):
        from frame_diff import wait_summary
        # Same world key (3,0), now two cells away, never resolved.
        log = ("FC COVER 0 2 0 0 1 1 6 0 0 0 40 0 0 0\n"
               "FC COVER 1 4 1 0 1 1 6 0 0 0 20 0 0 0\n")
        info = self.terrain | dict(frames=2, detail_radius=3, peak_fallback=1)
        stats = wait_summary(record.coverage_metrics(log, info, 6))
        self.assertEqual(stats, dict(resolved=0, p50=None, p95=None, evicted=0, unfinished=1,
                                     longest_observed=2, nearest_ring=2, central_5x5_chunk_frames=1))

    def test_one_sample_per_simulation_tick(self):
        info = self.terrain | dict(capture_hz=60)
        log = "".join(f"FC COVER {i} {i+1} {row.split(' ', 4)[4]}\n"
                      for i, row in enumerate(self.log.splitlines()))
        stats = record.coverage_metrics(log, info, 14)
        self.assertEqual(stats["capture_hz"], 60)
        self.assertEqual([s["tick"] for s in stats["samples"]], [1, 2, 3, 4])
        with self.assertRaises(ValueError):
            record.coverage_metrics(log, self.terrain, 14)
        with self.assertRaises(ValueError):
            record.coverage_metrics(log, info | dict(capture_hz=90), 14)

    def test_no_missing_detail(self):
        row = "FC COVER 0 2 1 3 0 0 8 0 0 0"
        metrics = record.coverage_metrics(row, self.terrain | dict(frames=1, peak_fallback=0, final_fallback=0), 8)
        self.assertEqual(metrics["intervals"], [])
        self.assertEqual(metrics["longest_chunk_run"], 0)

    def test_partial_inconsistent_or_out_of_range_trace(self):
        for bad in [self.log.split("\n", 1)[1], self.log * 2,
                    *(self.log.replace(old, new, 1) for old, new in [
                        ("0 2 -2", "0 4 -2"), ("0 2 -2", "1 2 -2"), ("14 5 0", "14 9 0"),
                        ("14 5 0", "14 -1 0"), ("14 5 0", "14 1 0"), ("14 5 0", "14 5"),
                        ("2 2 14", "10 2 14"), ("14 5", "2 5")])]:
            with self.subTest(log=bad), self.assertRaises(ValueError):
                record.coverage_metrics(bad, self.terrain, 14)
        with self.assertRaises(ValueError):
            record.coverage_metrics(self.log.replace(" 14 ", " 0 "), self.terrain, 0)
        for bad in [dict(peak_fallback=1), dict(final_fallback=2), dict(capture_hz=60)]:
            with self.assertRaises(ValueError):
                record.coverage_metrics(self.log, self.terrain | bad, 14)

    def test_comparison_checks_source_intervals_and_camera_grid(self):
        from tempfile import TemporaryDirectory
        from frame_diff import check_coverage, SIZE

        def recording(folder, budget, x=-6, mask="1000", rate=30, pending=1):
            info = dict(terrain="balanced", detail_radius=6, slots=169, far_m=512, patches=361,
                        peak_fallback=1, final_fallback=1, frames=1, route="high", seed=7,
                        clip="standard", capture_hz=rate, budget_ms=budget)
            log = (f"FC COVER 0 {60//rate} {x} -4 {pending} 1 {budget} {mask}" + " 0"*12 + "\n"
                   "FC MOVIE 6 169 512 361 1 1\n")
            (folder / "terrain.json").write_text(json.dumps(info))
            (folder / "frames.rgba").write_bytes(bytes(SIZE))
            (folder / "run.log").write_text(log)
            (folder / "coverage.json").write_text(json.dumps(record.coverage_metrics(log, info, budget)))

        with TemporaryDirectory() as left, TemporaryDirectory() as right:
            a, b = Path(left), Path(right)
            recording(a, 14)
            recording(b, 4)
            self.assertEqual(check_coverage(a, b), [True])
            self.assertEqual(check_coverage(a, b, require_same=True), [True])
            recording(b, 4, pending=2)
            self.assertEqual(check_coverage(a, b), [True])
            with self.assertRaisesRegex(ValueError, "queue length at frame 0"):
                check_coverage(a, b, require_same=True)
            recording(b, 4, rate=60)
            with self.assertRaisesRegex(ValueError, "capture rate"):
                check_coverage(a, b)
            recording(b, 4, mask="800")
            self.assertEqual(check_coverage(a, b), [False])
            with self.assertRaisesRegex(ValueError, "detail grid at frame 0"):
                check_coverage(a, b, require_same=True)
            (b / "coverage.json").write_text("{}")
            with self.assertRaisesRegex(ValueError, "coverage summary"):
                check_coverage(a, b)
            recording(b, 4, x=-5)
            with self.assertRaisesRegex(ValueError, "trajectory"):
                check_coverage(a, b)

    def test_frame_trace_preserves_intervals_and_checks_totals(self):
        from metrics import frame_timeline
        row = [0, 2, 12000, 500, 5000, 15800, 100, 4000, 5000, 700, 1600, 30, 120, 4, 3, 2]
        shorter = [1, 1, 2000, 500, 5000, 9100, 100, 0, 0, 100, 1500, 31, 124, 5, 1, 1]
        totals = dict(cpu_us=15000, ge_wait_us=10000, vblank_us=24900, vblanks=3, missed_vblanks=1,
                      sim_us=200, survey_us=4000, meshing_us=5000, lod_us=800, submit_us=3100,
                      sum_faces=61, sum_vertices=244, sum_calls=9, sum_fallback=4,
                      sum_pending=3, peak_pending=2, peak_fallback=3, pending_frames=2)
        durations = [33367, 16683]
        trace = frame_timeline([row, shorter], durations, totals)
        self.assertEqual([r["frame_us"] for r in trace], durations)
        self.assertEqual([r["work_us"] for r in trace], [17500, 7500])
        self.assertEqual([r["tail_us"] for r in trace], [67, 83])
        self.assertEqual([r["missed_vblanks"] for r in trace], [1, 0])
        for rows in ([], [row], [row, row], [shorter, row], [row[:-1], shorter],
                     [row, shorter + [0]], [row, shorter[:-1]+[-1]]):
            with self.subTest(rows=rows), self.assertRaises(ValueError):
                frame_timeline(rows, durations, totals)
        for key in totals:
            with self.subTest(key=key), self.assertRaises(ValueError):
                frame_timeline([row, shorter], durations, totals | {key: totals[key]+1})
        with self.assertRaises(ValueError):
            frame_timeline([row, shorter], durations[::-1], totals)
        # A double-counted phase still fails even if its run total is altered too.
        overlapping = row.copy()
        overlapping[7] += 900
        with self.assertRaises(ValueError):
            frame_timeline([overlapping, shorter], durations, totals | dict(meshing_us=5900))

    def test_frame_trace_is_opt_in_and_rechecked_when_reading_a_run(self):
        import csv
        from tempfile import TemporaryDirectory
        from metrics import CROSSING_MODES, parse
        from render_baseline import trial
        log = ("PV id START build head\n"
               "PV id GE glide turn 120 60 30 4 2048 0 200 40 512 100 4 12500 5000 15800\n"
               "PV id STREAM 7 169 0 0 1024 0 1 100\n"
               "PV id LOD 512 6 4096 1 3 361\n"
               "PV id PLAYER 1 0 100 0 0 0\n"
               "PV id AIR 3000 1\n"
               "PV id PARTS 100 4000 5000 700 1600\n"
               "PV id DETAIL 30 120 4 2 2 100 3 2 2 2 1\n"
               "PV id FRAME 0 2 12000 500 5000 15800 100 4000 5000 700 1600 30 120 4 3 2\n"
               "PV id US 33367\n"
               "PV id END 1 33367 5000 3000 222 111 90 1 0 -1\n")
        args = ("id", "build", "head", 0, "glide", "turn")
        trace = []
        info = parse(log, *args, timeline=trace)
        self.assertEqual(info["peak_work_us"], 17500)
        self.assertNotIn("horizon_us", info)
        with_events = log.replace("PV id FRAME", "PV id PRELOAD 168 360 0\nPV id FRAME").replace(
            "4 3 2\nPV id US", "4 3 2 501 1 1 1 1 18\nPV id US")
        frames = []
        extra = parse(with_events, *args, timeline=frames)
        self.assertEqual((extra["horizon_us"], extra["marks_us"], extra["peak_horizon_us"],
                          extra["over_500us_frames"]), (501, 199, 501, 1))
        self.assertEqual(frames[0]["marks_us"], 199)
        self.assertEqual(frames[0]["deferred"], 18)
        self.assertEqual(parse(with_events.replace("501 ", "500 "), *args,
                               timeline=[])["over_500us_frames"], 0)
        for old, new in [("PRELOAD 168 360 0", x) for x in (
                "PRELOAD 169 360 0", "PRELOAD 168 361 0", "PRELOAD 168 360 1",
                "PRELOAD 168 360", "PRELOAD 168 360 -1", "PRELOAD 168 360 0 0",
                "PRELOAD 168 360 0\nPV id PRELOAD 168 360 0", "ignored")] + [
                ("501 1 1", "701 1 1"), ("501 1 1", "501 2 1"), ("501 1 1", "501 1 2"),
                ("1 18\nPV id US", "1\nPV id US")]:
            with self.subTest(new=new), self.assertRaises(ValueError):
                parse(with_events.replace(old, new), *args, timeline=[])
        from compare import horizon_table, regressions
        self.assertEqual(horizon_table(trace), "")
        # A cheap publication can still overrun 0.5 ms when the same
        # frame privately samples the next guard patch after submission.
        guarded = with_events.replace("501 1 1 1 1 18", "410 1 1 1 1 18 100").replace(
            "PV id PLAYER", "PV id GUARD 100 1 0\nPV id PLAYER")
        guard_rows = []
        result = parse(guarded, *args, renderer="splice-prepare", timeline=guard_rows)
        self.assertEqual((result["total_lod_us"], result["total_horizon_us"],
                          result["peak_total_horizon_us"]), (800, 510, 510))
        self.assertEqual((result["over_500us_frames"], result["total_over_500us_frames"]), (0, 1))
        self.assertEqual(guard_rows[0]["total_horizon_us"], 510)
        self.assertIn("遠景再生成 ＋ 先読み", horizon_table(guard_rows))
        self.assertIn("<td>510.0</td><td>510</td><td>1</td>", horizon_table(guard_rows))
        # A first-strip prediction must precede the queue, including misses.
        lead = parse(guarded.replace("18 100", "0 100"), *args, renderer="splice-lead", timeline=[])
        self.assertEqual(lead["total_horizon_us"], 510)
        self.assertEqual(lead["guard_used"], 0)
        for text in (guarded, guarded.replace("18 100", "0 100")):
            for mode in CROSSING_MODES:
                cross = parse(text, *args, renderer=mode, timeline=[])
                self.assertEqual(cross["total_horizon_us"], 510)
        with self.assertRaises(ValueError):
            parse(guarded, *args, renderer="splice-lead", timeline=[])
        for bad in [guarded.replace("GUARD 100", "GUARD 99"),
                    guarded.replace("18 100", "18"),
                    guarded.replace("18 100", "0 100"),
                    guarded.replace("GUARD 100 1", "GUARD 601 1").replace("18 100", "18 601"),
                    guarded.replace("PV id PRELOAD 168 360 0\n", "")]:
            with self.assertRaises(ValueError):
                parse(bad, *args, renderer="splice-prepare", timeline=[])
        self.assertIn("中心移動 ＋ 詳細反映 ＋ 遠景再生成", horizon_table(frames))
        self.assertIn("<td>501.0</td><td>501</td><td>1</td>", horizon_table(frames))
        with self.assertRaisesRegex(ValueError, "instrumentation"):
            regressions(info, extra)
        with self.assertRaises(ValueError):
            parse(log, *args)
        with self.assertRaises(ValueError):
            parse(log.replace("PV id FRAME", "ignored"), *args, timeline=[])
        info.update(run_id="id", build_id="build", git="head", duration_s=0, scenario="glide",
                    mode="turn", seed=7, view="full", detail_radius=6, far_m=512, renderer="stable",
                    timeline=True, phase="done", result="ok", target="ppsspp", budget_ms=6)
        with TemporaryDirectory() as tmp:
            folder = Path(tmp)
            (folder/"result.json").write_text(json.dumps(info))
            (folder/"stdout.log").write_text(log)
            output = folder/"timeline.csv"
            with output.open("w", newline="") as stream:
                writer = csv.DictWriter(stream, fieldnames=trace[0].keys())
                writer.writeheader()
                writer.writerows(trace)
            self.assertEqual(trial(folder), info)
            from compare import flight_chart, read, regressions
            samples = []
            timed, intervals = read(folder, frame_rows=samples)
            self.assertEqual(samples, trace)
            self.assertEqual(intervals, [33367])
            self.assertEqual(timed["peak_preparation_us"], 9000)
            self.assertEqual(timed["over_budget_frames"], 1)
            self.assertEqual(timed["final_pending"], 2)
            self.assertEqual(flight_chart(samples, 2).count("<polyline"), 2)
            with self.assertRaisesRegex(ValueError, "instrumentation"):
                regressions(timed, timed | dict(timeline=False))
            output.write_text(output.read_text().replace("17500", "17499"))
            with self.assertRaises(ValueError):
                trial(folder)
            with self.assertRaises(ValueError):
                read(folder)

    def test_matching_flight_events_do_not_require_the_same_number_of_draws(self):
        from compare import flight_issues
        idle = dict(moved=0, published=0, rebuilt=0, mask_changes=0, deferred=0, pending=0, fallback=0)
        move = idle | dict(moved=1, rebuilt=1, deferred=18, pending=13, fallback=13)
        detail = idle | dict(published=1, mask_changes=1, pending=12, fallback=12)
        run = dict(target="ppsspp", scenario="glide", capture=True, terrain="balanced",
                   budget_ms=14, rust_opt=None, clip="standard", ticks=3, frames=2,
                   player_x=0, player_y=200, player_z=-1, generated=170, switches=1,
                   tiles=362, peak_pending=13, peak_fallback=13, writeback_bytes=100,
                   center_misses=0, rejected=0, swaps_without_vblank=0)
        png = b"\x89PNG\r\n\x1a\nexample"
        def check(rows, image=png, **changes):
            return flight_issues(run, run | dict(frames=3) | changes, [move, detail], rows, png, image)
        exact = [idle, move, detail]
        self.assertEqual(check(exact), [])
        self.assertIn("final PNG", check(exact, png + b"x"))
        for rows in ([idle, detail, move], [move], [move, move, detail],
                     [move, detail | dict(deferred=2)], [move, detail | dict(mask_changes=2)]):
            self.assertIn("ordered terrain events", check(rows))
        for key in ("swaps_without_vblank", "center_misses", "rejected", "tiles", "ticks",
                    "writeback_bytes", "player_z"):
            self.assertTrue(check(exact, **{key: run[key]+1}))
        for rows in ([], [{}]):
            with self.assertRaises(ValueError):
                check(rows)
        with self.assertRaises(ValueError):
            check(exact, budget_ms=4)

    def test_postwait_counters(self):
        from metrics import postwait_metrics
        self.assertEqual(postwait_metrics("FC POSTWAIT 0 0 0 0", 4)["postwait_us"], 0)
        self.assertEqual(postwait_metrics("FC POSTWAIT 3 14 2 18001", 4)["postwait_completed"], 2)
        for bad in ["", "0 0 0 1", "5 5 0 10", "1 8 1 10", "2 1 2 10", "2 5 3 10",
                    "1 1 0 -1", "1 1 0 0", "1 1 0 1\nFC POSTWAIT 1 1 0 1"]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                postwait_metrics("FC POSTWAIT " + bad, 4)

    def test_no_trace_for_prepared_lists_or_unsupported_routes(self):
        from contextlib import redirect_stderr
        from io import StringIO
        for args in [["bend", "--duration", "4", "--budget-ms", "8"],
                     ["current", "--duration", "4", "--coverage"],
                     ["bend", "--duration", "4", "--coverage", "--renderer", "adaptive-15", "--budget-ms", "8"],
                     ["bend", "--duration", "4", "--coverage", "--renderer", "ahead"],
                     ["walk", "--coverage"], ["high", "--renderer", "ahead", "--coverage"],
                     ["walk", "--renderer", "carry"], ["walk", "--renderer", "aged"], ["build", "--renderer", "aged-ring"],
                     ["walk", "--renderer", "postwait"], ["high", "--renderer", "postwait30"],
                      ["high", "--renderer", "postwait", "--budget-ms", "6"],
                     ["turn", "--renderer", "staged", "--budget-ms", "4"]]:
            with patch.object(sys, "argv", ["record.py", *args]), redirect_stderr(StringIO()), \
                    patch.object(record.subprocess, "run") as run:
                with self.assertRaises(SystemExit):
                    record.main()
                run.assert_not_called()
