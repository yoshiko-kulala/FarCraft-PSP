"""Simulate out-of-order PSPLink shutdown observations without a USB connection."""
from pathlib import Path
import sys
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
import play_link
import preflight
import run_benchmark as runner


def fixture():
    return {
        "psp_device_info": dict(cpuMHz=222, busMHz=111, externalPower=True, charging=False,
                                batteryPercent=80, batteryMillivolts=4000, batteryCelsius=None),
        "psp_memory_info": dict(sizeBytes=24 << 20, totalFreeBytes=20 << 20, maxFreeBlockBytes=18 << 20),
        "psp_list_modules": dict(partial=False, reportedCount=1, modules=[dict(uid=3, name="system")]),
        "psp_get_exceptions": dict(exceptions=[]),
        "psp_get_logs": dict(text="FC LINK READY\nFC EXIT\n", nextCursor=0, droppedBytes=0),
        "psp_launch": dict(uid=9),
    }


class ReleaseTest(unittest.TestCase):
    def test_preflight_uses_the_checked_snapshot_for_count(self):
        link = Mock()
        link.call.side_effect = fixture().__getitem__
        result = preflight.observe(link, [], None)
        self.assertEqual(result["module_count"], 1)
        self.assertEqual([c.args[0] for c in link.call.call_args_list],
                         ["psp_list_modules", "psp_get_exceptions", "psp_device_info", "psp_memory_info"])

    def test_inconsistent_table_cannot_establish_idle(self):
        for change in [dict(reportedCount=2), dict(partial=True),
                       dict(reportedCount=2, modules=[dict(uid=9, name="FarCraft"),
                                                      dict(uid=9, name="system")])]:
            with self.subTest(change=change):
                link = Mock()
                data = fixture()
                data["psp_list_modules"].update(change)
                link.call.side_effect = data.__getitem__
                with self.assertRaises(RuntimeError):
                    runner.check_idle(link)
                link.call.assert_called_once_with("psp_list_modules")

    def test_fragmented_partition_stops_without_a_module_query(self):
        link = Mock()
        link.call.side_effect = fixture().__getitem__
        row = dict(partition_bytes=24 << 20, free_before=20 << 20, largest_before=19 << 20)
        with patch.object(runner, "monotonic", side_effect=[0, 6]):
            with self.assertRaisesRegex(RuntimeError, "memory not released"):
                runner.verify_release(link, 9, row)
        self.assertFalse(row["release_confirmed"])
        self.assertEqual(row["largest_after"], 18 << 20)
        link.call.assert_called_once_with("psp_memory_info")

    def test_play_waits_for_both_memory_counters_before_checking_release_once(self):
        for outcome in ["ok", "timeout", "partial", "resident", "exception"]:
            with self.subTest(outcome=outcome), patch.object(runner, "sleep"), patch.object(play_link, "sleep"):
                link = Mock()
                data = fixture()
                calls = []
                memory = iter([(20, 18), (19, 17), (20, 17), (20, 18)])

                def call(name, **kwargs):
                    calls.append(name)
                    if name == "psp_memory_info":
                        free, largest = next(memory)
                        return dict(sizeBytes=24 << 20, totalFreeBytes=free << 20, maxFreeBlockBytes=largest << 20)
                    if "psp_launch" in calls:
                        if name == "psp_list_modules":
                            self.assertEqual(calls.count("psp_memory_info"), 4)
                            if outcome == "timeout":
                                raise TimeoutError
                            if outcome == "partial":
                                return data[name] | dict(partial=True)
                            if outcome == "resident":
                                return data[name] | dict(modules=[dict(uid=9, name="app")])
                        if name == "psp_get_exceptions" and outcome == "exception":
                            return dict(exceptions=[{}])
                    return data[name]

                link.call.side_effect = call
                result = {}
                if outcome == "ok":
                    play_link.play(link, None, result)
                    self.assertEqual(result["phase"], "complete")
                    self.assertEqual(calls.count("psp_get_exceptions"), 2)
                else:
                    with self.assertRaises((RuntimeError, TimeoutError)):
                        play_link.play(link, None, result)
                    self.assertEqual(result["phase"], "release")
                self.assertEqual(result["release_confirmed"], outcome == "ok")
                self.assertEqual(calls.count("psp_list_modules"), 2)
                self.assertEqual(calls.count("psp_launch"), 1)
                self.assertFalse(set(calls) - data.keys())
