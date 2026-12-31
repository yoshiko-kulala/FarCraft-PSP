"""The water A/B test must follow real pad intervals and verify both turns."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
from check_shallows import (
    check_cascade, check_returned_water, check_water_menu,
    bank_shift, cascade_shift, check_bend_bank, check_drift_wall, check_hint_changes, check_refill, check_spring_hud, turn_inputs, water_row,
)


def sample(step):
    return [dict(tick=t, buttons=8192 if 60 <= t < 84 else 32768 if 132 <= t < 156 else 0)
            for t in range(step, 277, step)]


class ShallowsTest(unittest.TestCase):
    def test_camera_shortcut_is_for_creative_only(self):
        frame = bytearray(480*272*3)
        def write(y, x=252):
            offset = (y*480+x)*3
            frame[offset:offset+90] = b"\xff"*90

        for row in (67, 82, 122, 137):
            write(row)
        with self.assertRaises(ValueError):
            check_water_menu(frame, False, flow=False)
        write(152)
        check_water_menu(frame, False, flow=False)
        with self.assertRaises(ValueError):
            check_water_menu(frame, True, flow=False)
        write(100)
        check_water_menu(frame, True, flow=False)
        with self.assertRaises(ValueError):
            check_water_menu(frame, False, flow=False)
        write(122, 380)
        check_water_menu(frame, True, flow=True)
        with self.assertRaisesRegex(ValueError, "wrong water effect"):
            check_water_menu(frame, True, flow=False)

    def test_refill_allows_a_new_current_phase_but_not_an_opaque_source(self):
        wet = bytearray(480*272*3)
        i = (110*480+230)*3
        wet[i:i+3] = bytes((110, 166, 192))
        other = wet.copy()
        other[(110*480+351)*3] = 130
        check_returned_water(wet, other)
        for at in (i, (24*480+320)*3, (175*480+440)*3):
            damaged = other.copy()
            damaged[at] += 1
            with self.assertRaises(ValueError):
                check_returned_water(wet, damaged)
        wet[i:i+3] = bytes((66, 155, 197))
        with self.assertRaises(ValueError):
            check_returned_water(wet, wet)

    def test_lower_bank_rejects_one_bright_pixel_and_short_captures(self):
        f = bytes([64, 96, 118]) * (480*272)
        frames = [f]*80
        check_bend_bank(frames)
        hole = bytearray(f)
        i = (480*176+289)*3
        hole[i:i+3] = bytes((146, 159, 149))
        frames[42] = hole
        with self.assertRaisesRegex(ValueError, "frame 42, pixel 289,176"):
            check_bend_bank(frames)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            check_bend_bank(frames[:42])
        with self.assertRaisesRegex(ValueError, "missing submerged"):
            check_bend_bank([bytes(len(f))]*80)

    def test_source_actions_are_relative_to_the_settled_channel(self):
        for step in (1, 2, 3):
            rows = [dict(tick=90+t, buttons=256 if 51 <= t < 81 else 512 if 165 <= t < 171 else 0)
                    for t in range(step, 277, step)]
            keys = turn_inputs(rows, refill=True)
            self.assertEqual(len(keys), 276)
            self.assertEqual((keys.count(3), keys.count(4)), (30, 6))
            with self.assertRaises(ValueError):
                turn_inputs(rows)
            for row in rows:
                if row["buttons"] == 512:
                    row["buttons"] = 0
            with self.assertRaises(ValueError):
                turn_inputs(rows, refill=True)

    def test_drain_and_refill_rejects_a_single_flash_or_a_stuck_source(self):
        def source(rgb):
            f = bytearray(480*272*3)
            i = (110*480+230)*3
            f[i:i+3] = bytes(rgb)
            return f

        wet = source((110, 166, 192))
        dry = source((190, 187, 190))
        solid = source((66, 155, 197))
        frames = [wet]*30 + [dry]*22 + [wet]*28
        check_refill(frames)
        self.assertEqual(water_row(wet, 230, 100, 140), 110)
        with self.assertRaises(ValueError):
            water_row(dry, 230, 100, 140)
        for broken in ([wet]*80, frames[:-1], frames[:20]+[solid]+frames[21:], frames[:52]+[dry]*28):
            with self.assertRaises(ValueError):
                check_refill(broken)

    def test_two_collections_need_both_source_and_inventory_changes(self):
        def stage(source, count):
            f = bytearray(480*272*3)
            f[(18*480+230)*3] = int(source)
            f[(212*480+136)*3] = count
            return bytes(f)

        off = [stage(True, 0)]*25 + [stage(False, 1)]*55
        on = [stage(True, 0)]*25 + [stage(True, 1)]*35 + [stage(True, 2)]*20
        check_spring_hud(off, on)
        for broken in (off, on[:-1], on[:70]+[stage(True, 1)]*10, on[:70]+[stage(False, 2)]*10):
            with self.assertRaises(ValueError):
                check_spring_hud(off, broken)

    def test_spring_rejects_a_missing_or_interrupted_second_hold(self):
        rows = [dict(tick=90+t, buttons=256 if 51 <= t < 81 or 165 <= t < 195 else 0)
                for t in range(1, 277)]
        self.assertEqual(turn_inputs(rows, spring=True).count(3), 60)
        rows[175]["buttons"] = 0
        with self.assertRaises(ValueError):
            turn_inputs(rows, spring=True)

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

    def test_cascade_detects_up_and_down_with_static_edges(self):
        def frame(offset):
            buf = bytearray(480*124*3)
            for y in range(56, 124):
                for x in range(210, 270, 4):
                    buf[(480*y+x)*3] = ((y-offset)*17) % 256
            return buf

        for motion in (-10, 0, 10):
            self.assertEqual(cascade_shift([frame(0), frame(motion)]), motion)
        with self.assertRaises(ValueError):
            cascade_shift([bytes(480*124*3)]*2)

    def test_lower_outlet_preserves_the_outline_and_sky(self):
        frame = bytearray(480*272*3)
        for y in range(200, 216):
            end = 396 + (y-200)*4 if y < 205 else 326
            frame[(y*480+285)*3:(y*480+end)*3] = bytes((64, 152, 190))*(end-285)
        moving = frame.copy()
        for y in range(200, 216):
            moving[(y*480+290)*3] = 110
        with self.assertRaisesRegex(ValueError, "outside"):
            check_cascade([frame]*80, [moving]*80)
        for x, y, reason in ((284, 203, "outline"), (326, 205, "outside"), (411, 112, "outside")):
            broken = moving.copy()
            broken[(y*480+x)*3] = 255
            with self.assertRaisesRegex(ValueError, reason):
                check_cascade([frame]*80, [broken]*80, outlet_visible=True)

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
