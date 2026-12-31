"""The playable trace omits menus and never guesses a missing frame."""
import sys
import unittest
from tempfile import TemporaryDirectory
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
from play_timing import EDIT_TIMES, FIELDS, edit_responses, focus, paired_views, parse_play, summary


def sample(i=0, **kw):
    row = dict.fromkeys(FIELDS, 0)
    row.update(index=i, segment=1, tick=i+1, elapsed_us=16683, vblanks=1,
               cpu_us=5000, ge_wait_us=2000, vblank_us=9600, swap_us=83,
               horizon_us=496, guard_us=4, chunk_x=0xffffffff)
    row.update(kw)
    return "FC PLAY " + " ".join(str(row[f]) for f in FIELDS) + "\n"


END = "FC INTERVALS stable 1 0\n"


class PlayTiming(unittest.TestCase):
    def test_bucket_comparison_skips_crafting_and_reload(self):
        rows = [dict(segment=k, buttons=b) for k, b in
                ((1, 0), (2, 8), (3, 16384), (3, 512), (3, 512), (3, 0), (4, 8))]
        for liquid in ("water", "lava", "roof-lava"):
            self.assertEqual(focus(liquid+"-fill", rows), rows[2:6])
            second = [rows[0]] + [dict(r, segment=r["segment"]-1) for r in rows[2:]]
            self.assertEqual(focus(liquid+"-pour", second), second[1:5])
            for bad in (rows[:-1], rows[:3]+rows[5:], rows[:4]+[rows[5]]+rows[4:]):
                with self.assertRaises(ValueError):
                    focus(liquid+"-fill", bad)

    def test_quarry_checks_presented_states_between_screenshots(self):
        from play_timing import quarry_delays
        rows = [dict(tick=t, pending=0, center_miss=0, fallback=0, rejected=0,
                     terrain_faces=100 if t//6 % 2 else 103) for t in range(18)]
        self.assertEqual(quarry_delays(rows), [])
        rows[6].update(pending=1, terrain_faces=103)
        self.assertEqual(quarry_delays(rows), [6])
        for bad in ([], rows[:6], rows[:6]+rows[12:], [dict(r, terrain_faces=100) for r in rows],
                    [dict(r, center_miss=1) for r in rows]):
            with self.assertRaises(ValueError):
                quarry_delays(bad)

    def test_busy_lighting_requires_a_settled_quarry_reference(self):
        from play_timing import quarry_delays
        ref = [dict(tick=t, pending=0, center_miss=0, fallback=0, rejected=0,
                    terrain_faces=101 + t//6 % 2) for t in range(18)]
        lit = [dict(r, pending=1) for r in ref]
        with self.assertRaises(ValueError):
            quarry_delays(lit)
        self.assertEqual(quarry_delays(lit, ref), [])
        lit[8]["terrain_faces"] = 101
        self.assertEqual(quarry_delays(lit, ref), [8])
        for bad in (ref[1:], lit, [], ref[:-1], [dict(r, rejected=1) for r in ref]):
            with self.assertRaises(ValueError):
                quarry_delays(lit, bad)

    def test_quarry_extra_swap_needs_an_identical_replay_and_known_faces(self):
        from play_timing import quarry_tail
        ref = [dict(tick=t, pending=0, center_miss=0, fallback=0, rejected=0,
                    terrain_faces=101 + t//6 % 2) for t in range(18)]
        last = dict(ref[0], tick=18, terrain_faces=102, pending=2)
        self.assertEqual(quarry_tail(ref+[last], ref, ref), [])
        for bad in (dict(last, tick=19), dict(last, terrain_faces=101), dict(last, fallback=1)):
            with self.assertRaises(ValueError):
                quarry_tail(ref+[bad], ref, ref)
        for short in (ref[:-1], [dict(ref[0], pending=1)]+ref[1:], []):
            with self.assertRaises(ValueError):
                quarry_tail(ref+[last], short, ref)

    def test_lit_mesh_reuse_requires_the_exact_policy_and_counters(self):
        from play_timing import LAVA_REUSE, lava_reuse
        base = "FC LAVA LIGHT\nFC LAVA BOUNDS\nFC EDIT PREFIX\n"
        self.assertIsNone(lava_reuse(base, None))
        for mode in LAVA_REUSE:
            record = f"FC LAVA REUSE {mode} 3145728 24000\n"
            counts = "FC RECALLED 0 304\n"
            trace = base + counts + record
            self.assertEqual(lava_reuse(trace, mode), (0, 304, 3145728, 24000))
            for bad in (base, base + record, counts + record, trace + record, trace + counts,
                        trace.replace("24000", "-1"), trace.replace("3145728", "0"),
                        trace.replace("FC LAVA BOUNDS", ""), trace.replace("FC EDIT PREFIX", "")):
                with self.assertRaises(ValueError):
                    lava_reuse(bad, mode)
            for wrong in (None, *LAVA_REUSE):
                if mode != wrong:
                    with self.assertRaises(ValueError):
                        lava_reuse(trace, wrong)

    def test_machine_reuse_and_foundry_window(self):
        from play_timing import recall_counts
        self.assertEqual(recall_counts("FC RECALLED 37 208"), (37, 208))
        for text in ("", "FC RECALLED -1 3", "FC RECALLED 4 3",
                     "FC RECALLED 1 2\nFC RECALLED 1 2", "FC RECALLED 3"):
            with self.assertRaises(ValueError):
                recall_counts(text)
        rows = [{"segment": v} for v in (1, 2, 2, 3)]
        self.assertEqual(focus("foundry", rows), rows[1:3])
        with self.assertRaises(ValueError):
            focus("foundry", rows[:-1])

    def test_playable_machine_variants_cannot_be_mixed(self):
        from play_timing import EDIT_PREVIEWS, check_preview
        rows = [{"segment": v} for v in (1, 2, 2, 3)]
        self.assertEqual(focus("cutters", rows), rows[1:3])
        self.assertEqual(focus("quarry", rows), rows[1:3])
        for name in EDIT_PREVIEWS:
            trace = f"FC PREVIEW {name.upper()}\n"
            check_preview(trace, name)
            for bad in ("", trace + trace, trace + "FC PREVIEW QUADS"):
                with self.assertRaises(ValueError):
                    check_preview(bad, name)
            for wrong in ("stable", "splice-quads", *EDIT_PREVIEWS):
                if wrong != name:
                    with self.assertRaises(ValueError):
                        check_preview(trace, wrong)

    def test_infer_only_fixed_three_cutter_publications(self):
        from play_timing import cutter_work
        rows = [dict.fromkeys(FIELDS, 0) | dict(tick=2952+i, chunk_x=1, chunk_z=1,
                x_bits=1083179008, y_bits=1119748096, z_bits=1098383360, pitch_bits=3205287117,
                vblanks=1, buttons=8 if i < 6 else 0, cpu_us=4000, ge_wait_us=8500)
                for i in range(1, 241)]
        # Three changed, then one published. Two are still waiting when
        # the same three keys change again. The last change is unfinished.
        for i in range(5, 11):
            rows[i]["pending"] = 3 if i == 5 else 2
        rows[5]["vblanks"] = 2
        rows[-1]["pending"] = 1
        result = cutter_work(rows)
        self.assertEqual((result["cycles"], result["superseded"], result["remaining"]), (40, 2, 1))
        self.assertEqual(result["inferred_publications"], 117)
        groups = result["by_count"]
        self.assertEqual(groups["3"]["frames"], 38)
        self.assertEqual(groups["partial"]["missed_vblanks"], 1)
        self.assertEqual(groups["idle"]["peak_cpu_ge_us"], 12500)
        self.assertEqual(sum(g["frames"] for g in groups.values()), 240)
        for field, value in (("buttons", 8), ("tick", 3112), ("fallback", 1),
                             ("center_miss", 1), ("pending", 1), ("pending", 4),
                             ("x_bits", 1), ("rejected", 1), ("chunk_x", 2)):
            changed = list(rows)
            changed[20] = rows[20] | {field: value}
            with self.assertRaises(ValueError):
                cutter_work(changed)
        for invalid in ([], rows[1:], rows[:-1], [r | {"y_bits": 0} for r in rows],
                        [r | {"buttons": 0} for r in rows],
                        rows[:1]+[rows[1] | {"buttons": 0}]+rows[2:]):
            with self.assertRaises(ValueError):
                cutter_work(invalid)

    def test_multiple_play_segments_and_combined_costs(self):
        rows = parse_play(sample(0, tick=302) + sample(1, segment=2, vblanks=2,
                          elapsed_us=33366, cpu_us=21683, guard_us=5)
                          + sample(2, segment=2, vblanks=0) + "FC INTERVALS stable 3 0\n", "stable")
        self.assertEqual(rows[0]["chunk_x"], -1)
        d = summary(rows)
        self.assertEqual((d["frames"], d["segments"], d["over_500us"]), (3, 2, 1))
        self.assertEqual(d["missed_vblanks"], 1)
        self.assertEqual(d["swaps_without_vblank"], 1)
        self.assertFalse(d["one_vblank_per_swap"])
        self.assertEqual(d["peak_work_us"], 23683)
        self.assertAlmostEqual(d["low_1pct_fps"], 1e6/33366)

    def test_rejects_truncated_unordered_or_inconsistent_samples(self):
        for log in (sample(), END, sample(1)+END, sample()+END+END, END+sample(),
                    sample()+END.replace("1 0", "1 1"), sample()+END.replace("stable", "splice-quads"),
                    sample(guard_us=4800)+END, sample(ge_wait_us=1000)+END, sample(swap_us=-1)+END,
                    sample(tick=20)+sample(1)+END.replace("1 0","2 0")):
            with self.subTest(log=log), self.assertRaises(ValueError):
                parse_play(log, "stable")

    def test_pairs_require_the_same_relative_tick_view_and_buttons(self):
        def rows(first, delta=0):
            log = (sample(tick=first, segment=1) + sample(1, segment=2, tick=first+1)
                   + sample(2, segment=2, tick=first+1, terrain_faces=1+delta)
                   + sample(3, segment=2, tick=first+2, x_bits=delta)
                   + sample(4, segment=2, tick=first+3, buttons=delta)
                   + sample(5, segment=3) + "FC INTERVALS stable 6 0")
            return parse_play(log, "stable")
        a, b = rows(10), rows(55, 1)
        self.assertEqual(paired_views(focus("archive", a), focus("archive", b)),
                         {"left": 4, "right": 4, "same_view": 2, "same_view_and_counts": 1})
        with self.assertRaises(ValueError):
            focus("race", b)

    def test_edit_frames_distinguish_first_change_from_settled_image(self):
        log = (sample() + sample(1, buttons=512, vblanks=2, pending=1)
               + sample(2, buttons=512, terrain_faces=12) + "FC INTERVALS stable 3 0")
        rows = parse_play(log, "stable")
        with TemporaryDirectory() as tmp:
            folder = Path(tmp)
            for t, value in zip(EDIT_TIMES, b"aabcbcccc", strict=True):
                path = folder / f"archive-edit-0-{t:+04d}.png"
                path.write_bytes(bytes([value]))
            self.assertEqual(edit_responses("archive", folder, rows),
                             [dict(input_tick=2, swaps=2, vblanks=3, settled_capture_ms=68)])
            rows[2]["pending"] = 1
            with self.assertRaises(ValueError):
                edit_responses("archive", folder, rows)
            rows[2]["pending"] = 0
            path.write_bytes(b"x")
            with self.assertRaises(ValueError):
                edit_responses("archive", folder, rows)

    def test_offline_report_pairs_all_capture_requests_and_escapes_labels(self):
        from unittest.mock import patch
        from edit_report import report
        response = dict(vblanks=2, settled_capture_ms=68)
        meta = dict(summary(parse_play(sample()+END, "stable")), sha256="a"*64,
                    edits=[response, response])
        with (
            patch("edit_report.compare_play", return_value={"before": meta, "after": meta}),
            patch("edit_report.screen", return_value="image") as capture,
        ):
            page = report(Path("left"), Path("right"), "<unsafe>", "second")
            self.assertNotIn("<unsafe>", page)
            self.assertIn("&lt;unsafe&gt;", page)
            self.assertEqual(capture.call_count, 54)
            self.assertEqual(page.count(" checked>"), 3)
            for group in ("archive-0", "workshop-0", "workshop-1"):
                for i in range(len(EDIT_TIMES)):
                    self.assertIn(f'#t-{group}-{i}:checked~#p-{group}-{i}', page)
                    self.assertIn(f'for="t-{group}-{i}"', page)
                    self.assertIn(f'id="p-{group}-{i}"', page)
