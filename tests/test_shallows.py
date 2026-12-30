"""The water A/B test must follow real pad intervals and verify both turns."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
from check_shallows import bank_shift, check_drift_wall, check_hint_changes, turn_inputs


def sample(step):
    return [dict(tick=t, buttons=8192 if 60 <= t < 84 else 32768 if 132 <= t < 156 else 0)
            for t in range(step, 277, step)]


class ShallowsTest(unittest.TestCase):
    def test_drift_wall_detects_fine_background_detail_and_missing_images(self):
        def frame(step):
            pixels = bytearray(480*272*3)
            for y in range(176, 226):
                for x in range(364, 387):
                    pixels[(y*480+x)*3+1] = 100 + (x//step % 2)*10
            return pixels

        wall = frame(16)
        self.assertEqual(check_drift_wall([wall]*80), (100, 100))
        for broken in (frame(2), frame(512), b""):
            with self.assertRaises(ValueError):
                check_drift_wall([wall]*79+[broken])

    def test_current_tracking_ignores_the_floor_and_rejects_static_water(self):
        # Repeat a four-frame sequence. The last two are shifted by nine
        # pixels and the stripe beneath them never moves.
        def frame(dx):
            pixels = bytearray(480*160*3)
            for y in range(120, 160, 4):
                for x in range(80, 400):
                    i = (480*y+x)*3+1
                    pixels[i] = (x*17) % 160
                    if dx is not None and (x-dx) % 31 < 4:
                        pixels[i] += 25
            return pixels

        floor = frame(None)
        for dx in (9, -9):
            self.assertEqual(bank_shift([floor, frame(0), floor, frame(dx)]*20), dx)
        with self.assertRaises(ValueError):
            bank_shift([floor]*80)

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
