"""The water A/B test must follow real pad intervals and verify both turns."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
from check_shallows import check_hint_changes, turn_inputs


def sample(step):
    return [dict(tick=t, buttons=8192 if 60 <= t < 84 else 32768 if 132 <= t < 156 else 0)
            for t in range(step, 277, step)]


class ShallowsTest(unittest.TestCase):
    def test_shore_hint_must_change_once_in_each_direction(self):
        frames = [b"walk"]*7 + [b"swim"]*62 + [b"walk"]*11
        self.assertEqual(check_hint_changes(frames), [7, 69])
        for broken in ([b"glide"]*80, frames[:-1], frames[:-1]+[b"swim"],
                       frames[4:] + frames[:4], frames[:25]+[b"walk"]+frames[26:]):
            with self.assertRaises(ValueError):
                check_hint_changes(broken)

    def test_pad_is_held_for_every_elapsed_tick(self):
        for step in (1, 2, 3):
            keys = turn_inputs(sample(step))
            self.assertEqual(len(keys), 276)
            self.assertEqual(keys.index(1), 60 - step)
            self.assertEqual(keys.index(2), 132 - step)
            self.assertEqual((keys.count(1), keys.count(2)), (24, 24))

    def test_missing_ticks_other_inputs_and_short_turns_are_rejected(self):
        for key in (0, 1, 8192, 32768):
            rows = sample(2)
            for row in rows[32:36]:
                row["buttons"] = key
            if key == 8192:
                del rows[32:36]
            with self.assertRaises(ValueError):
                turn_inputs(rows)
