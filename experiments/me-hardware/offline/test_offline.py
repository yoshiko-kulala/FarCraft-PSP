"""PC-only regression and fault tests. No mocking of real hardware libraries."""
import ast
import csv
import io
import json
import sys
import unittest
from dataclasses import replace
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import memory
import monitor
import run


class Offline(unittest.TestCase):
    def test_observation_sources_do_not_have_transport(self):
        allowed = {"ast", "csv", "collections", "dataclasses", "html", "io", "json",
                   "os", "pathlib", "sys", "typing", "memory", "monitor"}
        for filename in ("run.py", "memory.py", "monitor.py"):
            tree = ast.parse((HERE / filename).read_text(encoding="utf8"))
            for node in ast.walk(tree):
                if isinstance(node, ast.Import):
                    self.assertTrue({n.name for n in node.names} <= allowed)
                if isinstance(node, ast.ImportFrom):
                    self.assertIn(node.module, allowed)
                if isinstance(node, ast.Call):
                    if isinstance(node.func, ast.Name):
                        self.assertNotIn(node.func.id, {"eval", "exec", "__import__", "open"})
                    if isinstance(node.func, ast.Attribute):
                        self.assertNotIn(node.func.attr, {"system", "popen", "connect", "getenv",
                                                         "read_bytes", "read_text", "glob"})
        for source in (monitor.FakeHostFS, monitor.FakePSPLink):
            self.assertEqual([n for n in vars(source) if not n.startswith("_")], ["take"])

    def test_closed_cli(self):
        for args in (["--live"], ["--target"], ["--path"], ["--dry-run", "live"], ["anything"]):
            with self.assertRaises(SystemExit):
                run.main(args)

    def test_all_cases_are_single_use(self):
        tokens = {monitor.clean(stage, mib).token for stage in monitor.STAGES
                  for mib in monitor.OBSERVED}
        self.assertEqual(len(tokens), 33)
        rows = list(run.simulate())
        self.assertEqual(len(rows), 75)
        self.assertEqual(len(set(c["name"] for c in rows)), len(rows))
        for c in rows:
            self.assertTrue(c["passed"], c)
            self.assertFalse(c["deployment"] or c["advance"])
            if c["reason"] == "review_only":
                self.assertEqual(c["observations"], 8)
                self.assertEqual(c["receipts"], 1)
                i = monitor.STAGES.index(c["stage"]) + 1
                self.assertEqual(c["review_candidate"], monitor.STAGES[i] if i < 11 else None)
            else:
                self.assertIsNone(c["review_candidate"])
                self.assertEqual(c["observations"], monitor.PHASES.index(c["phase"]) + 1)
                if c["observations"] < 5:
                    self.assertEqual(c["receipts"], 0)

    def test_truncated_at_every_event(self):
        for stage in monitor.STAGES:
            case = monitor.clean(stage)
            for cut in range(len(case.events)):
                trial = replace(case, events=case.events[:cut]).trial(memory.required(stage))
                self.assertEqual(trial.evaluate().reason, "disconnected")
                self.assertEqual(trial.evaluate().phase, monitor.PHASES[cut])
                self.assertEqual(trial.observations.reads, cut + 1)

    def test_power_boundary_and_glitches(self):
        power = monitor.Power(True, 11, 44)
        self.assertEqual(power.check([]), "")
        for pct in (10, -1, True, None, 101, float("nan")):
            self.assertEqual(replace(power, percent=pct).check([]), "power_charge")
        for t in (None, False, -1, 45, float("inf"), float("nan")):
            self.assertEqual(replace(power, celsius=t).check([]), "temperature")
        changes = []
        for pct in (80, 79, 79, 81, 80, 80):
            self.assertEqual(replace(power, percent=pct).check(changes), "")
        self.assertEqual(replace(power, percent=79).check(changes), "power_dropping")

    def test_no_stage_advance_with_abnormal_data(self):
        for stage in monitor.STAGES:
            case = monitor.clean(stage)
            for index, event in enumerate(case.events):
                faults = [dict(clean_history=None), dict(exclusive=False),
                              dict(reply_ms=float("nan")), dict(link_ok=1), dict(ge_released=None),
                              dict(memory=None), dict(power=None), dict(fault=True),
                              dict(resident_match=False), dict(outstanding=False)]
                if index >= 4:
                    faults.extend((dict(start_returned=None), dict(callbacks_quiet=False),
                                   dict(final_reference_gone=False), dict(system_restored=None)))
                for fault in faults:
                    events = list(case.events)
                    events[index] = replace(event, **fault)
                    trial = replace(case, events=tuple(events)).trial(memory.required(stage))
                    first = trial.evaluate()
                    self.assertIs(first, trial.evaluate())
                    self.assertIsNone(first.review_candidate)
                    self.assertNotEqual(first.reason, "review_only")
                    self.assertEqual(trial.observations.reads, index + 1)

    def test_cpu_must_never_acquire_me(self):
        case = monitor.clean("HW-T00")
        for fault in (dict(me="running"), dict(outstanding=1)):
            events = list(case.events)
            events[3] = replace(events[3], **fault)
            t = replace(case, events=tuple(events)).trial(memory.required(case.stage))
            self.assertNotEqual(t.evaluate().reason, "review_only")
            self.assertEqual(t.results.reads, 0)

    def test_fatal_source_error_is_sticky(self):
        class Broken:
            reads = 0

            def take(self):
                self.reads += 1
                raise ValueError("malformed")

        for source, failure in (("observations", "source_error"), ("results", "result_error")):
            trial = monitor.clean("HW-T01").trial(memory.required("HW-T01"))
            reader = Broken()
            setattr(trial, source, reader)
            self.assertEqual(trial.evaluate().reason, failure)
            self.assertEqual(trial.evaluate().reason, failure)
            self.assertEqual(reader.reads, 1)

    def test_bad_plan_cannot_begin(self):
        for token, stage, need in ((1, "T01", 10), (-1, "HW-T01", 10), (1, "HW-T01", 0)):
            trial = monitor.Trial(stage, token, need, monitor.FakePSPLink(()), monitor.FakeHostFS(()))
            self.assertEqual(trial.evaluate().reason, "bad_plan")
            self.assertEqual(trial.observations.reads, 0)

    def test_reserve_and_largest_are_independent(self):
        case = monitor.clean("HW-T01")
        self.assertEqual(case.trial(monitor.OBSERVED[24] - monitor.RESERVE).evaluate().reason,
                         "review_only")
        self.assertEqual(case.trial(monitor.OBSERVED[24] - monitor.RESERVE + 1).evaluate().reason,
                         "no_space")
        fragmented = monitor.Memory(24, monitor.OBSERVED[24], 1234)
        low = replace(case.events[0], memory=fragmented)
        self.assertEqual(replace(case, events=(low,)).trial(1235).evaluate().reason, "no_space")

    def test_cited_log_excerpts(self):
        # Only two fixed, committed local documents. The runner reads neither.
        docs = HERE.parents[2] / "docs" / "benchmarks"
        phase = (docs / "phase-0.md").read_text(encoding="utf8")
        experiments = (docs / "experiments.md").read_text(encoding="utf8")
        for mib, free in monitor.OBSERVED.items():
            self.assertIn(f"| {mib} MiB | {free:,} B |", phase)
        for quote in ("1 秒 × 100", "60 秒 × 3", "12%、3,600 mV", "温度は API が負値"):
            self.assertIn(quote, phase)
        self.assertIn("100%、4,150 mV、温度不明", experiments)
        self.assertIn("10 回すべてでモジュールが消え、空きと最大連続領域が 57,655,296 B", experiments)
        history = list(run.historical())
        self.assertEqual([h["trials"] for h in history], [100, 3, 2, 10])
        self.assertEqual([h["memory_status"] for h in history],
                         ["recovered", "recovered", "unknown", "recovered"])
        self.assertTrue(all(h["reason"] == "incomplete_history" and h["celsius"] is None
                            and not h["advance"] and not h["deployment"] for h in history))

    def test_geometry_and_partition_identity(self):
        self.assertEqual(memory.SLOT, 66048)
        self.assertEqual(memory.SLOT % 64, 0)
        self.assertEqual(memory.VRAM, 1392640)
        self.assertEqual([memory.far_geometry(d) for d in memory.DISTANCES],
                         [739328, 627200, 2298368])
        self.assertLess(memory.REFERENCE_CPU - memory.GE, memory.MIB)
        rows = list(memory.budgets())
        self.assertEqual(len(rows), 39)
        kinds = set(memory.probe("HW-T00"))
        self.assertEqual(kinds, set(memory.game(2048, "peak")))
        for row in rows:
            self.assertEqual(sum(row[k] for k in kinds), row["planned_p2"])
            self.assertEqual(row["resident_p2"] + row["planned_p2"] + row["margin"] + row["reserve"],
                             row["partition_mib"] * memory.MIB)
        self.assertEqual([(r["partition_mib"], r["distance_m"], r["phase"])
                          for r in rows if r["margin"] < 0], [(24, 2048, "peak")])

    def test_minimal_and_quarantine(self):
        cpu = memory.probe("HW-T00")
        self.assertEqual(cpu["me_code"] + cpu["me_stack"] + cpu["shared"], 0)
        self.assertEqual(memory.probe("T01_ONE")["shared"], memory.SLOT)
        for phase in memory.PHASES:
            b = memory.game(512, phase)
            self.assertEqual(b["shared"], memory.SLOT * 4)
            self.assertGreater(b["isolation"], 0)
            self.assertGreater(b["me_stack"], 0)

    def test_consistent_reports(self):
        result = run.report()
        outputs = run.outputs(result)
        self.assertEqual(outputs, run.outputs(run.report()))
        self.assertEqual(json.loads(outputs["report.json"]), result)
        for key in ("memory", "cases", "history"):
            records = list(csv.DictReader(io.StringIO(outputs[key + ".csv"])))
            self.assertEqual(len(records), len(result[key]))
            self.assertIn(key + ".csv", outputs["index.html"])
        self.assertNotIn("<script", outputs["index.html"])
        self.assertNotIn("://", outputs["index.html"])


if __name__ == "__main__":
    if sys.argv[1:]:
        raise SystemExit("no arguments allowed")
    result = unittest.TextTestRunner(verbosity=2).run(
        unittest.TestLoader().loadTestsFromTestCase(Offline))
    raise SystemExit(0 if result.wasSuccessful() else 1)
