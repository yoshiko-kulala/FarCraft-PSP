import struct
import sys
import tempfile
from pathlib import Path
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools/automation"))
import run_benchmark as runner
from metrics import parse, check_power

LOG = ("PV old END 0\nPV abc START build head\nPV abc US 100000 200000 300000 400000\n"
       "PV abc END 4 1000000 2000 1500 222 111 55 1 0 -1\n")


def sfo(keys):
    names = bytearray()
    entries = bytearray()
    for key in keys:
        entries.extend(struct.pack("<HHIII", len(names), 0x204, 2, 4, 0))
        names.extend(key + b"\0")
    start = 20 + len(entries)
    header = b"\0PSF" + struct.pack("<4I", 0x101, start, start + len(names), len(keys))
    return header + entries + names + b"x\0\0\0"


class AutomationTest(unittest.TestCase):
    def test_loaded_wagon_needs_the_correct_action_and_margin(self):
        from check_demo import check_wagon_strip
        dark = bytes.fromhex("182332")
        for full, action in [(True, "936  FREE UP 1"), (False, "935  UP UNLOAD")]:
            title = ("WATER PAIL X64  BAG " + action).ljust(35)
            label = b"".join(dark*8 if c == " " else b"\xff"*24 for c in title)
            strip = dark*(294*5 + 11) + label + dark*(294*12 + 3)
            check_wagon_strip(strip, full)
            with self.assertRaises(ValueError):
                check_wagon_strip(strip, not full)
            for bad in (strip[:-1], dark*294*18, strip[:-3] + b"\xff"*3):
                with self.assertRaises(ValueError):
                    check_wagon_strip(bad, full)

    def test_camp_marker_needs_a_change_of_label_and_color(self):
        from check_demo import check_camp_strip
        dark = bytes.fromhex("182332")
        for active, blocked, color, label in (
                (False, False, "ffdc80", "CAMP   UP SET HOME"),
                (True, False, "65eba2", "CAMP   HOME SET"),
                (False, True, "f47975", "CAMP   BLOCKED  CHECK ABOVE"),
                (True, True, "f47975", "CAMP   HOME BLOCKED  CHECK ABOVE")):
            row = bytes.fromhex(color)*4 + dark*290
            strip = bytearray(row*18)
            for i, c in enumerate(label):
                if c != " ":
                    at = (294*6+11+i*8)*3
                    strip[at:at+9] = b"\xff"*9
            check_camp_strip(strip, active, blocked=blocked)
            with self.assertRaises(ValueError):
                check_camp_strip(strip, not active, blocked=blocked)
            with self.assertRaises(ValueError):
                check_camp_strip(strip, active, blocked=not blocked)
            for bad in (strip[:-1], row*18, strip[:-3]+b"\xff"*3):
                with self.assertRaises(ValueError):
                    check_camp_strip(bad, active, blocked=blocked)

    def test_camp_icons_require_distinct_shapes_on_both_panels(self):
        from check_demo import check_camp_icons
        def icon(color, size):
            return bytes.fromhex(color)*size + bytes.fromhex("162130")*(256-size)

        pack = [icon("d9f2fa", 70), icon("ffce69", 110), icon("ffbc70", 150)]
        check_camp_icons(pack, pack)
        with self.assertRaises(ValueError):
            check_camp_icons(pack, pack[::-1])
        for tile in (pack[0][:-1], icon("d9f2fa", 106), icon("d9f2fa", 256), icon("ffffff", 70)):
            bad = [tile, *pack[1:]]
            with self.assertRaises(ValueError):
                check_camp_icons(bad, bad)

    def test_crop_icons_require_distinct_shapes_and_matching_hotbar(self):
        from check_harvest import check_meal_icons
        def tile(color, size):
            return bytes.fromhex(color)*size + bytes.fromhex("162130")*(256-size)

        shades = ("f3c37b", "c4ef7b", "ffe480", "ffefae", "223245")
        pack = [tile(color, 90+i) for i, color in enumerate(shades)]
        selected = (pack[1], pack[3], pack[4])
        check_meal_icons(pack, selected)
        for first in (bytes(768), pack[0][:-1], tile(shades[0], 92), tile(shades[1], 90)):
            with self.assertRaises(ValueError):
                check_meal_icons([first, *pack[1:]], selected)
        with self.assertRaises(ValueError):
            check_meal_icons(pack, selected[::-1])

    def test_camp_compares_the_view_after_resuming(self):
        from check_demo import survival_route, START
        sample = "0 30 surface"
        for prefix in ("first", "forged", "armored"):
            buttons, shots, _ = survival_route(sample, prefix)
            times = {label: t for t, label in shots}
            self.assertLess(times[prefix+"-surface"], buttons[-9][0])
            if prefix == "armored":
                self.assertEqual(buttons[-4][1], START)
                self.assertAlmostEqual(times["armored-resumed"] - buttons[-4][0], 0.25)
                self.assertLess(times["armored-resumed"], buttons[-3][0])
            else:
                self.assertNotIn(prefix+"-resumed", times)

    def test_food_change_requires_all_four_rows(self):
        from check_harvest import check_meal_food
        for food in [0, 9, 10, 15, 16, 20]:
            row = bytes.fromhex("f8d474")*(3*food) + bytes.fromhex("182332")*(60-3*food)
            check_meal_food(row*4, food)
            with self.assertRaises(ValueError):
                check_meal_food(row*3 + bytes(180), food)
            with self.assertRaises(ValueError):
                check_meal_food(row*4, food+1)

    def test_field_hints_fit_the_backing_strip_and_change_at_harvest(self):
        from check_harvest import check_crop_strip, check_growth
        dark = bytes.fromhex("182332")
        for ready, color in [(False, "ffdc80"), (True, "65eba2")]:
            row = bytes.fromhex(color)*4 + dark*290
            blank = row*18
            hint = row[:45] + b"\xff"*60 + row[105:]
            frame = row*5 + hint*8 + row*5
            check_crop_strip(frame, green=ready)
            with self.assertRaises(ValueError):
                check_crop_strip(frame, green=not ready)
            for bad in (blank, frame[:-3], frame[:-3]+b"\xff"*3, dark+frame[3:]):
                with self.assertRaises(ValueError):
                    check_crop_strip(bad, green=ready)

        def glyph(x):
            i = (294*6+x)*3
            return frame[:i]+b"\xff"*3+frame[i+3:]
        check_growth(frame, glyph(54), glyph(76))
        for second, last in [(frame, glyph(76)), (glyph(54), glyph(54)), (glyph(60), glyph(76))]:
            with self.assertRaises(ValueError):
                check_growth(frame, second, last)

    def test_overflow_hint_needs_consistent_quantity_and_clear_margins(self):
        from check_recovery import check_line
        red, dark, white = (bytes.fromhex(c) for c in ("f47975", "182332", "ffffff"))

        def draw(text):
            raw = bytearray((red*4 + dark*192)*18)
            for j, c in enumerate(text):
                if c != " ":
                    slot = ord(c)-32
                    start = (196*(5+slot//8)+10+j*8+slot%8)*3
                    raw[start:start+3] = white
            return raw

        pail = "STORE WATER PAIL X999"
        check_line(draw(pail), 196, pail, red)
        for broken in (draw(pail)[:-3], white+draw(pail)[3:], draw(pail)[:-3]+white,
                       draw("STORE WATER PAIL X99 "), draw("STORE WATER PAIL X991")):
            with self.assertRaises(ValueError):
                check_line(broken, 196, pail, red)
        with self.assertRaises(ValueError):
            check_line(draw("STORE BASALT X11"), 196, "STORE BASALT X12", red)

    def test_recovery_hint_tracks_the_view_and_stays_inside_its_stripe(self):
        from check_camp import check_banner, check_turn

        def label(word):
            raw = bytearray((bytes.fromhex("ffdc80")*4 + bytes.fromhex("182332")*204)*18)
            for j, c in enumerate(f"RECOVER {word}  31 21 6"):
                if c != " ":
                    start = (208*5+10+j*8+ord(c)%8)*3
                    raw[start:start+3] = b"\xff"*3
            return bytes(raw)

        frames = [label("RIGHT")]*65
        for i, word in ((18, "AHEAD"), (31, "LEFT"), (45, "BEHIND")):
            frames[i] = label(word)
        check_turn(frames)
        for strip in (frames[0][:-3], frames[31], b"\0"*3 + frames[0][3:], frames[0][:-3]+b"\xff"*3):
            with self.assertRaises(ValueError):
                check_banner(strip, "RIGHT")
        frames[18] = frames[0]
        with self.assertRaises(ValueError):
            check_turn(frames)

    def test_drowning_cannot_damage_health_with_air_or_on_the_return_swim(self):
        from check_camp import check_vitals

        def frame(hp, air):
            row = [bytes.fromhex("182332")]*208
            row[8:8+hp*4] = [bytes.fromhex("f47975")]*(hp*4)
            row[161:161+air] = [bytes.fromhex("80e3fc")]*air
            return bytes(38*208*3) + b"".join(row)*4

        full = frame(20, 40)
        home = [None, full] + [frame(i, 0) for i in range(18, 0, -2)] + [full]
        back = [None, full, frame(20, 35), full]
        check_vitals(home, back)
        for end in (back[:-1], [None, full, full], [None, frame(20, 0), full],
                    [None, frame(19, 35), full], [None, full[:-3]]):
            with self.assertRaises(ValueError):
                check_vitals(home, end)
        with self.assertRaises(ValueError):
            check_vitals([None, full] + [frame(i, 0) for i in range(19, 0, -1)] + [full], back)
        home[2] = frame(18, 1)
        with self.assertRaises(ValueError):
            check_vitals(home, back)

    def test_oxygen_reload_requires_a_single_respawn_or_an_uninjured_ascent(self):
        from check_camp import check_air_reload

        def frame(hp, air, marker=False):
            raw = bytearray(38*208*3)
            if marker:
                raw[:208*18*3] = (bytes.fromhex("ffdc80")*4 + bytes.fromhex("182332")*204)*18
                for j, c in enumerate("RECOVER RIGHT  31 21 6"):
                    if c != " ":
                        off = (208*5+10+j*8)*3
                        raw[off:off+3] = b"\xff"*3
            row = [bytes.fromhex("182332")]*208
            row[8:8+hp*4] = [bytes.fromhex("f47975")]*(hp*4)
            row[161:161+air] = [bytes.fromhex("80e3fc")]*air
            return bytes(raw) + b"".join(row)*4

        wait = [frame(18, 0)]*3
        for hp in range(16, 0, -2):
            wait.extend([frame(hp, 0)]*5)
        wait.extend([frame(20, 40, True)]*15)
        rise = [frame(18, 0)]*3 + [frame(18, 20)]*12 + [frame(18, 40)]*14 + [frame(19, 40)]*29
        check_air_reload(wait, rise)
        for a, b in ((wait[1:], rise), (wait[2:]+wait[-2:], rise), (wait, wait),
                     (wait[:-1]+[frame(20, 40)], rise), (wait, rise[:-1]+[frame(19, 0)])):
            with self.assertRaises(ValueError):
                check_air_reload(a, b)

    def test_camp_trip_checks_both_crossings_without_hiding_a_missing_chunk(self):
        from check_camp import check_trip
        log = "FC CAMP\nFC EXIT\n"
        home = dict(chunk_x=0, chunk_z=0, center_miss=0, rejected=0, fallback=0, pending=0)
        sea = dict(home, chunk_x=1)
        check_trip(log, [sea, sea], False, submerged=True)
        with self.assertRaises(ValueError):
            check_trip(log, [sea, home], False, submerged=True)
        for returning, a, b in ((False, sea, home), (True, home, sea)):
            edge = dict(b, fallback=13, pending=13)
            check_trip(log, [a, edge, edge, b], returning)
            for rows in ([], [a], [b, a], [a, b, a, b], [a, dict(a, fallback=1), b],
                         [a, dict(edge, center_miss=1), b], [a, dict(edge, rejected=1), b],
                         [a, b, edge, b], [a, dict(edge, fallback=14), b], [a, edge],
                         [a, dict(b, pending=1)]):
                with self.assertRaises(ValueError):
                    check_trip(log, rows, returning)
        for trace in ("FC CAMP\nFC EXIT ERROR", "FC EXIT", log*2, log+"FC SHORE\n"):
            with self.assertRaises(ValueError):
                check_trip(trace, [sea, home], False)

    def test_shore_coverage_needs_one_crossing_and_an_empty_queue(self):
        from check_shore import check_coverage
        start = dict(chunk_x=0, chunk_z=0, center_miss=0, rejected=0, fallback=0, pending=0)
        end = dict(start, chunk_x=1)
        row = [dict(end, fallback=i, pending=i) for i in range(13, -1, -1)]
        self.assertEqual(check_coverage([start, *row], False), 13)
        self.assertEqual(check_coverage([end], True), 0)
        for rows in ([start], [start, *row[:-1]], [start, row[0], *row],
                     [start, dict(end, fallback=14), *row], [start, *row, dict(end, pending=1)],
                     [dict(start, center_miss=1), end], [start, dict(end, rejected=1)]):
            with self.assertRaises(ValueError):
                check_coverage(rows, False)
        with self.assertRaises(ValueError):
            check_coverage(row, True)

    def test_water_stops_before_the_earth_can_be_recovered(self):
        from check_intake import check_plug_colors
        water = bytes.fromhex("60a1bd")
        earth = bytes.fromhex("997c4c")
        slate = bytes.fromhex("797a7f")
        for a, b, first, second in ((water, water, "water", "water"), (earth, water, "earth", "water"),
                                    (earth, slate, "earth", "slate"), (slate, slate, "slate", "slate")):
            raw = (a*8 + bytes(104*3) + b*8 + bytes(24))*8
            check_plug_colors(raw, first, second)
            with self.assertRaises(ValueError):
                check_plug_colors(raw, first, "earth")
            with self.assertRaises(ValueError):
                check_plug_colors(raw[:-1], first, second)

    def test_channel_requires_two_separate_held_buttons(self):
        from check_intake import stroke_starts
        rows = [dict(tick=660+t, buttons=256 if 48 < t <= 84 else 512 if 135 < t <= 171 else 0)
                for t in range(277)]
        self.assertEqual(stroke_starts(rows), [48, 135])
        plug = [dict(tick=r["tick"]-480, buttons={256: 512, 512: 256, 0: 0}[r["buttons"]]) for r in rows]
        self.assertEqual(stroke_starts(plug, True), [48, 135])
        with self.assertRaises(ValueError):
            stroke_starts(plug)
        # A missing swap carries the next input over two ticks.
        self.assertEqual(stroke_starts(rows[:50] + rows[51:]), [48, 135])
        for t, key in [(50, 0), (90, 768), (137, 256), (172, 512)]:
            with self.assertRaises(ValueError):
                stroke_starts(rows[:t] + [dict(rows[t], buttons=key)] + rows[t+1:])
        with self.assertRaises(ValueError):
            stroke_starts(rows[10:])

    def test_sea_pail_message_replaces_the_placement_hint_only_while_mining(self):
        from check_shore import check_pail_hint
        row = bytes.fromhex("ffdc80")*4 + bytes.fromhex("182332")*134
        raw = bytearray(row*19)
        for i, c in enumerate("USE EMPTY PAIL"):
            if c != " ":
                x = (138*8 + 12 + 8*i)*3
                raw[x:x+3] = b"\xff"*3
        check_pail_hint(raw, "USE EMPTY PAIL")
        with self.assertRaises(ValueError):
            check_pail_hint(raw, "AIM AT LAND")
        raw[-3:] = b"\xff"*3
        with self.assertRaises(ValueError):
            check_pail_hint(raw, "USE EMPTY PAIL")

    def test_shore_replay_requires_the_chosen_water_renderer(self):
        from check_shore import check_stage
        base = "FC SHORE\nFC EXIT\n"
        surf = "FC SHALLOWS 4 49368 0\n"
        self.assertEqual(check_stage(base, 0), 0)
        trial = base + surf + "FC SEA REFILL\n"
        self.assertEqual(check_stage(trial, 4, True), 49368)
        pail = trial + "FC SEA PAIL\n"
        self.assertEqual(check_stage(pail, 4, True, "sea"), 49368)
        placed = pail + "FC WATER PAIL\n"
        self.assertEqual(check_stage(placed, 4, True, "all"), 49368)
        with self.assertRaises(ValueError):
            check_stage(placed, 4, True, "sea")
        with self.assertRaises(ValueError):
            check_stage(pail, 4, True, "all")
        with self.assertRaises(ValueError):
            check_stage(pail, 4, True)
        with self.assertRaises(ValueError):
            check_stage(trial, 4, True, "sea")
        with self.assertRaises(ValueError):
            check_stage(base + surf + "FC SEA PAIL\n", 4, False, "sea")
        with self.assertRaises(ValueError):
            check_stage(trial, 4)
        with self.assertRaises(ValueError):
            check_stage(base + surf, 4, True)
        self.assertEqual(check_stage(base + surf, 4), 49368)
        for bad, radius in ((base, 4), (base + surf, 8), (base + surf, 0),
                            (base + surf + surf, 4), (base + surf.replace(" 0", " 1"), 4),
                            (base + "FC WADE\n", 0), (base + "FC RENEW\n", 0), (surf, 4)):
            with self.assertRaises(ValueError):
                check_stage(bad, radius)

    def test_sea_surface_after_using_the_bucket_and_reopening(self):
        from check_shore import check_water_patch
        water = bytes([70, 155, 200]) * (36*12)
        gap = bytes([44, 101, 125]) * (36*12)
        check_water_patch(water, gap, gap, False)
        check_water_patch(water, water, water, True)
        for bad in [(gap, gap, True), (water, water, False), (gap, water, False),
                    (water, gap, True), (water[1:], water, True)]:
            with self.assertRaises(ValueError):
                check_water_patch(water, *bad)

    def test_mining_the_refilled_source_counts_ticks_not_swaps(self):
        from check_shore import check_dig
        rows = [dict(tick=t+2803, buttons=512 if t == 303 else 256 if 341 < t <= 368 else 0)
                for t in range(302, 370) if t != 366]
        check_dig(rows)
        for bad in [rows[:1], rows[2:], rows[:-2], [*rows[:-1], dict(rows[-1], buttons=256)]]:
            with self.assertRaises(ValueError):
                check_dig(bad)

    def test_open_lane_requires_the_nighttime_crossing(self):
        from check_demo import check_deck_pixels
        empty = bytes(148 * 40 * 3)
        a, b = bytearray(empty), bytearray(empty)
        a[60*3:80*3] = b"x" * 60
        b[45*3:65*3] = b"x" * 60
        def flow(first, last):
            return empty * 5 + first * 3 + last * 3 + empty * 49
        check_deck_pixels(empty * 60, False)
        check_deck_pixels(flow(a, b), True)
        for data, night in [(empty * 59, False), (flow(a, b), False),
                            (empty * 60, True), (flow(b, a), True), (flow(a, a), True)]:
            with self.assertRaises(ValueError):
                check_deck_pixels(data, night)

    def test_tower_pack_has_only_generated_first_generations(self):
        from check_demo import export_tower
        from zipfile import ZipFile
        inputs = {k: k.encode() for k in "ACE"}
        with tempfile.TemporaryDirectory() as tmp:
            archive = Path(tmp) / "tower.zip"
            for bad, slots in (("../DEV", inputs), ("FARCRAFT_DEV", {"A": b""}),
                               ("FARCRAFT_PREVIEW", inputs | {"B": b""})):
                with self.assertRaises(ValueError):
                    export_tower(archive, bad, slots, "0"*64)
                self.assertFalse(archive.exists())
            for folder in ("FARCRAFT_PREVIEW", "FARCRAFT_DEV"):
                archive = Path(tmp) / (folder + ".zip")
                export_tower(archive, folder, inputs, "a"*64)
                with self.assertRaises(FileExistsError):
                    export_tower(archive, folder, inputs, "b"*64)
                with ZipFile(archive) as z:
                    self.assertEqual(set(z.namelist()), {"README.txt"} |
                                     {f"memstick/PSP/{folder}/{k}.FCS" for k in inputs})
                    self.assertIn(b"a"*64, z.read("README.txt"))
                    for key, data in inputs.items():
                        self.assertEqual(z.read(f"memstick/PSP/{folder}/{key}.FCS"), data)

    def test_natural_pack_maps_only_new_slots_and_labels_the_two_skies(self):
        from check_demo import export_tower
        from zipfile import ZipFile
        with tempfile.TemporaryDirectory() as tmp:
            archive = Path(tmp) / "natural.zip"
            inputs = {"A": b"night", "C": b"day", "E": b"underground"}
            export_tower(archive, "FARCRAFT_DEV", inputs, "1"*64, natural=True)
            with ZipFile(archive) as z:
                self.assertEqual(len(z.namelist()), 4)
                guide = z.read("README.txt").decode()
                self.assertIn("1   Open channel at night", guide)
                self.assertIn("2   同じ高床の昼", guide)
                self.assertNotIn("lever", guide)
                for key, data in inputs.items():
                    self.assertEqual(z.read(f"memstick/PSP/FARCRAFT_DEV/{key}.FCS"), data)

    def test_held_mining_hides_the_placement_warning_and_returns_the_block(self):
        from check_demo import check_quarry_placement
        full = bytearray(480*272*3)
        for x in (134, 142, 150):
            pos = (213*480+x)*3
            full[pos:pos+3] = bytes.fromhex("ffffff")
        placed = full.copy()
        placed[pos+3:pos+6] = bytes.fromhex("ffffff")
        frames = [full] * 24 + [placed] * 96
        check_quarry_placement(frames, False)
        with self.assertRaises(ValueError):
            check_quarry_placement(frames, True)
        frames[100:] = [full] * 20
        mining = placed.copy()
        bar = (153*480+215)*3
        mining[bar:bar+3] = bytes.fromhex("ffdc80")
        frames[84:94] = [mining] * 10
        check_quarry_placement(frames, True)
        for pos in ((210*480+326)*3, bar):
            bad = mining.copy()
            bad[pos:pos+3] = bytes.fromhex("ffdc80") if pos != bar else bytes(3)
            frames[85] = bad
            with self.assertRaises(ValueError):
                check_quarry_placement(frames, True)

    def test_lava_warms_both_banks_and_cools_after_filling_the_pail(self):
        from check_demo import check_roof_lava
        dry = bytes([50])*(480*272*3)
        bright = bytearray(dry)
        for x, y in ((120, 96), (205, 95), (360, 100), (308, 39)):
            i = (480*y+x)*3
            bright[i:i+54] = bytes([165])*54
        check_roof_lava(bright, dry, True)
        check_roof_lava(dry, dry, False)
        for wet, empty, active in ((bright, dry, False), (dry, dry, True), (bright, bright, True),
                                   (bright[:-1], dry, True), (bytes([255])*len(dry), dry, True)):
            with self.assertRaises(ValueError):
                check_roof_lava(wet, empty, active)
        bright[(480*120+13)*3] = 230
        with self.assertRaisesRegex(ValueError, "shore"):
            check_roof_lava(bright, dry, True)

    def test_lava_shoulders_keep_the_source_visible_and_detect_color_reversal(self):
        from check_demo import check_roof_lava
        dry = bytes([50]) * (480*272*3)
        wet = bytearray(bytes([205, 160, 110]) * (480*272))
        edge = (480*120+13)*3
        wet[edge:edge+54] = dry[edge:edge+54]
        check_roof_lava(wet, dry, True, variant="hue")
        with self.assertRaisesRegex(ValueError, "hue"):
            check_roof_lava(wet, dry, True, variant="tone")
        source = (480*70+194)*3
        for value in (255, 90):
            wet[source] = value
            with self.assertRaisesRegex(ValueError, "source"):
                check_roof_lava(wet, dry, True, variant="hue")
        wet[source] = 205
        for y in range(46, 62):
            i = (y*480+194)*3
            wet[i:i+92*3] = bytes([192, 211, 150])*92
        check_roof_lava(wet, dry, True, variant="tone")
        with self.assertRaisesRegex(ValueError, "hue"):
            check_roof_lava(wet, dry, True, variant="hue")

    def test_lava_motion_requires_rightward_drift_with_stationary_shores(self):
        from check_demo import lava_shift

        def shifted(offset):
            frame = bytearray(480*272*3)
            for y in range(65, 163):
                for x in range(308, 480):
                    frame[3*(y*480+x)] = 175 + ((x-offset)**2 + y) % 71
            return frame

        a, b = shifted(0), shifted(14)
        self.assertEqual(lava_shift(a, b), 14)
        for l, r in ((a, a), (b, a), (a, shifted(6)), (a, a[:-1])):
            with self.assertRaises(ValueError):
                lava_shift(l, r)
        for x, y in ((285, 96), (301, 161), (380, 64), (367, 163), (27, 15)):
            bad = b.copy()
            bad[3*(y*480+x)] ^= 1
            with self.assertRaisesRegex(ValueError, "outside"):
                lava_shift(a, bad)

    def test_bend_and_wall_move_in_opposite_directions_and_leave_the_source_still(self):
        from check_demo import lava_course_shift

        def sample(bend, dy, lip):
            frame = bytearray(480 * 272 * 3)

            def fill(x, y, width, height, shift):
                for r in range(y, y + height):
                    for c in range(x, x + width):
                        frame[3 * (r*480+c)] = 175 + ((r-shift)**2 + 3*c) % 71

            if bend:
                fill(280, 90, 11, 33, dy)
            else:
                fill(294, 148, 21, 80, dy)
                fill(289, 124, 30, 17, lip)
            return frame

        for channel, speed in (("lava-bend", -2), ("lava-drop", 6)):
            bend = channel == "lava-bend"
            a, b = sample(bend, 0, 0), sample(bend, speed, 1)
            self.assertEqual(lava_course_shift(a, b, channel, True), speed)
            for prev, next_frame in ((a, a), (b, a), (a, a[:-3]), (a, sample(bend, 4, 1))):
                with self.assertRaises(ValueError):
                    lava_course_shift(prev, next_frame, channel, True)
            for x, y in ((240, 120), (271, 145), (380, 138), (301, 255), (10, 20)):
                bad = b.copy()
                bad[3*(480*y+x)] ^= 1
                with self.assertRaisesRegex(ValueError, "outside"):
                    lava_course_shift(a, bad, channel, True)
        lip_only = sample(False, 0, 1)
        self.assertEqual(lava_course_shift(a, lip_only, "lava-drop", False), 0)
        with self.assertRaisesRegex(ValueError, "vertical"):
            lava_course_shift(a, b, "lava-drop", False)
        with self.assertRaisesRegex(ValueError, "reversed"):
            lava_course_shift(a, lip_only, "lava-drop", True)
        with self.assertRaisesRegex(ValueError, "lip"):
            lava_course_shift(a, sample(False, 6, 0), "lava-drop", True)

    def test_lava_motion_requires_matching_phases_and_a_dry_interval(self):
        from check_demo import verify_lava_cycle
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)

            def shot(step, i):
                return root / f"roof-lava-{step}-{i:03}.png"

            for step, start, stop in (("fill", 31, 44), ("pour", 68, 80)):
                for i in range(start, stop):
                    shot(step, i).write_bytes(bytes([min((i-start)//2, 5)]))
            for step, start, stop in (("fill", 53, 80), ("pour", 0, 10)):
                for i in range(start, stop):
                    shot(step, i).write_bytes(b"dry")

            def check():
                verify_lava_cycle(root, bytes([3]), bytes([5]), b"dry")

            with patch("check_demo.water_rgb"), patch("check_demo.lava_shift", return_value=14) as motion:
                check()
                self.assertEqual(motion.call_count, 5)
            shot("pour", 7).write_bytes(b"bright")
            with self.assertRaisesRegex(ValueError, "empty channel"):
                check()
            shot("pour", 7).write_bytes(b"dry")
            shot("pour", 72).write_bytes(b"wrong")
            with self.assertRaisesRegex(ValueError, "phases"):
                check()

    def test_quarry_distinguishes_the_rendered_rock_from_the_target(self):
        from check_demo import quarry_frame
        frame = bytearray(480*272*3)

        def fill(x, y, n, color):
            i = (y*480+x)*3
            frame[i:i+n*3] = bytes.fromhex(color) * n

        for y in range(90, 110):
            fill(210, y, 60, "2a2a49")
        fill(190, 72, 100, "ffff87")
        self.assertEqual(quarry_frame(frame), (True, True, 0))
        # The 999-count block must not display even one tick of progress.
        fill(215, 153, 1, "ffdc80")
        with self.assertRaises(ValueError):
            quarry_frame(frame)
        fill(215, 153, 12, "1e2735")
        fill(177, 13, 1, "60b3e3")
        with self.assertRaises(ValueError):
            quarry_frame(frame)
        fill(190, 72, 100, "000000")
        self.assertEqual(quarry_frame(frame), (True, False, 0))
        for y in range(90, 110):
            fill(210, y, 60, "363f3e")
        self.assertEqual(quarry_frame(frame), (False, False, 0))
        with self.assertRaises(ValueError):
            quarry_frame(frame, lava_light=True)
        for y in range(90, 110):
            fill(210, y, 60, "4d3b4e")
        self.assertEqual(quarry_frame(frame, lava_light=True), (True, False, 0))
        for y in range(90, 110):
            fill(210, y, 60, "534b42")
        self.assertEqual(quarry_frame(frame, lava_light=True), (False, False, 0))
        # Red-only compression makes stone green, whereas hue-preserving
        # compression can quantize its blue and green to the same value.
        for mode, rgb in (("tone", "373c39"), ("hue", "373535")):
            for y in range(90, 110):
                fill(210, y, 60, rgb)
            self.assertEqual(quarry_frame(frame, lava_light=True, variant=mode), (False, False, 0))
            for other in (None, "tone", "hue"):
                if other != mode:
                    with self.assertRaisesRegex(ValueError, "surface"):
                        quarry_frame(frame, lava_light=True, variant=other)
        for bad in (frame[:-3], bytearray(len(frame))):
            with self.assertRaises(ValueError):
                quarry_frame(bad)

    def test_harvester_panel_requires_an_unbroken_indicator(self):
        from check_demo import machine_accent
        frame = bytearray(480*272*3)
        for y in range(12, 58):
            i = (y*480+292)*3
            frame[i:i+12] = bytes.fromhex("65eba2")*4
        self.assertEqual(machine_accent(frame), "65eba2")
        frame[i+11] = 0
        for bad in (frame, frame[:-3]):
            with self.assertRaises(ValueError):
                machine_accent(bad)

    def test_den_panel_requires_matching_signal_and_light(self):
        from check_demo import check_den_pixels
        frame = bytearray(480*272*3)
        for y in range(12,74):
            i=(y*480+292)*3
            frame[i:i+12] = bytes.fromhex("f47975") * 4
        for y in range(45,49):
            i=(y*480+302)*3
            frame[i:i+450] = (bytes.fromhex("f47975")*40 + b"\xff"*3
                              + bytes.fromhex("f47975")*89 + bytes.fromhex("3a4659")*20)
        check_den_pixels(frame, "lamp")
        for case in ("live","wall","stop"):
            with self.assertRaises(ValueError):
                check_den_pixels(frame, case)
        frame[(46*480+342)*3] = 0
        with self.assertRaises(ValueError):
            check_den_pixels(frame, "lamp")

    def test_junction_map_checks_the_direction_and_passenger_clearance(self):
        from check_demo import check_junction_pixels
        frame = bytearray(480*272*3)

        def dot(x, y, rgb):
            pos = (y*480 + x)*3
            frame[pos:pos+3] = bytes.fromhex(rgb)

        dot(325, 61, "ffdc80")
        dot(311, 61, "647996")
        dot(325, 75, "182332")
        for chosen, blocked in [(0, False), (1, True)]:
            dot(325, 47, "647996" if chosen else "65eba2")
            dot(339, 61, "ff7168" if chosen else "647996")
            check_junction_pixels(frame, chosen, blocked=blocked)
            for direction, wait in [(1-chosen, blocked), (chosen, not blocked)]:
                with self.assertRaisesRegex(ValueError, "junction marker"):
                    check_junction_pixels(frame, direction, blocked=wait)
        dot(325, 61, "000000")
        with self.assertRaisesRegex(ValueError, "junction marker"):
            check_junction_pixels(frame, 1, blocked=True)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            check_junction_pixels(frame[:-1], 1, blocked=True)

    def test_equipped_pick_does_not_show_an_empty_slot_warning(self):
        from check_demo import check_gear_stock
        frame = bytearray(480*272*3)
        check_gear_stock(frame)
        for y in range(205, 224):
            pos = (y*480 + 326)*3
            frame[pos:pos+12] = bytes.fromhex("ffdc80")*4
        check_gear_stock(frame, empty=True)
        with self.assertRaisesRegex(ValueError, "warning"):
            check_gear_stock(frame)
        frame[pos] = 0
        for expected in (True, False):
            with self.assertRaisesRegex(ValueError, "warning"):
                check_gear_stock(frame, empty=expected)
        with self.assertRaisesRegex(ValueError, "incomplete"):
            check_gear_stock(frame[:-1])

    def test_guard_hud_after_landing_checks_health_action_and_empty_warning(self):
        from check_demo import check_guard_pixels
        frame = bytearray(480*272*3)
        for y in range(201, 205):
            pos = (y*480 + 20)*3
            frame[pos:pos+192] = bytes.fromhex("f47975")*64
        for i, char in enumerate("GUARD  R EQUIP"):
            if char != " ":
                pos = (241*480 + 248 + 8*i)*3
                frame[pos:pos+3] = bytes.fromhex("ffffff")
        check_guard_pixels(frame, 16, "EQUIP")
        for hp, action in [(15, "EQUIP"), (17, "EQUIP"), (16, "EQUIPPED"), (16, "EMPTY")]:
            with self.subTest(hp=hp, action=action), self.assertRaises(ValueError):
                check_guard_pixels(frame, hp, action)
        frame[(204*480 + 83)*3] = 0
        with self.assertRaisesRegex(ValueError, "health bar"):
            check_guard_pixels(frame, 16, "EQUIP")

    def test_ascent_button_spacing_and_capture_names(self):
        from check_demo import ascent_route
        presses, shots, _ = ascent_route("0 12 bottom\n768 10 jump\n512 5", [], [], "shaft-7")
        self.assertEqual(presses[0][1], 768)
        self.assertEqual(presses[1][1], 512)
        self.assertAlmostEqual(presses[1][0] - presses[0][0], 17 / 59.94, places=4)
        self.assertEqual([name for _,name in shots],
                         ["shaft-7-bottom", "shaft-7-jump", "shaft-7-controls", "shaft-7-save"])

    def test_reuse_requires_exact_package_before_launch(self):
        import check_demo
        from contextlib import redirect_stdout, redirect_stderr
        from io import StringIO
        argv = ["check_demo.py", "--group", "survival", "--reuse-pbp", "0"*64]
        with tempfile.TemporaryDirectory() as tmp:
            pbp = Path(tmp) / "build/demo/EBOOT.PBP"
            pbp.parent.mkdir(parents=True)
            pbp.write_bytes(b"different package")
            with patch.object(check_demo, "ROOT", Path(tmp)), patch.object(sys, "argv", argv), \
                    patch.object(check_demo.subprocess, "run") as run, patch.object(check_demo.os, "umask"), \
                    redirect_stderr(StringIO()), redirect_stdout(StringIO()), self.assertRaises(SystemExit) as err:
                check_demo.main()
            self.assertEqual(err.exception.code, 2)
            run.assert_not_called()

    def test_shared_world_trace_is_complete_and_checks_payload_not_just_counts(self):
        from check_adhoc import read_worlds, validate_worlds
        from contextlib import redirect_stdout
        from io import StringIO
        def sample(tick):
            return struct.pack("<IIBII", tick, 7, 1, 0, 1) + bytes(170)
        def emit(tick):
            raw = sample(tick)
            return "".join(f"FC DATA {tick} {i} {len(raw)} {raw[i:i+160].hex()}\n"
                           for i in range(0, len(raw), 160))
        flow = [[3100, 133, 4, 13]]
        log = emit(3100) + emit(3103) + "FC FINAL 3103 1\n"
        state = read_worlds(log, flow)
        for bad in (log.replace(" 160 ", " 159 "), log.replace("FC FINAL", "ignored"),
                    log.replace("3103 1\n", "3103 2\n"), log + emit(3103),
                    log.replace(emit(3100), ""), log.replace(log.splitlines()[1], "")):
            with self.assertRaises(RuntimeError):
                read_worlds(bad, flow)
        reference = "".join(f"WORLD {t} {sample(t).hex()}\n" for t in (3100, 3103))
        with patch("check_adhoc.subprocess.check_output", return_value=reference), redirect_stdout(StringIO()):
            validate_worlds([state])
            for i in (26, 160):
                damaged = read_worlds(log, flow)
                damaged[3100][i] ^= 1
                with self.assertRaisesRegex(RuntimeError, f"byte {i}"):
                    validate_worlds([state, damaged])

    def test_preview_checks_both_the_wire_and_warning(self):
        from check_adhoc import check_shoulder_frame
        rgb = bytearray(480 * 272 * 3)
        check_shoulder_frame(rgb, "idle")
        with self.assertRaises(ValueError):
            check_shoulder_frame(rgb, "blocked")
        for y in range(205, 224):
            start = 3 * (480 * y + 326)
            rgb[start:start+12] = bytes.fromhex("ffdc80") * 4
        check_shoulder_frame(rgb, "blocked")
        top = 480 * 60 * 3
        rgb[top:top+480*3*2] = bytes.fromhex("67eaab") * 960
        for state in ("blocked", "clear"):
            with self.assertRaises(ValueError):
                check_shoulder_frame(rgb, state)
        rgb[205*480*3:] = bytes((272-205)*480*3)
        check_shoulder_frame(rgb, "clear")
        with self.assertRaises(ValueError):
            check_shoulder_frame(rgb[:-1], "clear")

    def test_guest_bounds_are_opt_in_and_block_only_occupied_corners(self):
        from check_adhoc import check_bounds, check_shoulder
        joined = "FC ROOM JOINED\n"
        bounds = "FC ROOM BOUNDS\n"
        wall = "FC ROOM EDITS 1 BODIES 0\n"
        built = wall + "FC ROOM EDITS 2 BODIES 0\n"
        check_bounds(joined, False)
        check_bounds(joined + bounds, True)
        rejoin = "FC ROOM LOST\nFC ROOM RESUMED\n"
        renewed = "FC ROOM RENEWED\n"
        check_bounds(joined + bounds + rejoin + renewed, True, True)
        check_bounds(joined + rejoin, False, True)
        with self.assertRaises(RuntimeError):
            check_bounds(joined + bounds + rejoin, True, True)
        with self.assertRaises(RuntimeError):
            check_bounds(joined + rejoin + renewed, False, True)
        for bad in (joined, bounds + joined, joined + bounds * 2):
            with self.assertRaises(RuntimeError):
                check_bounds(bad, True)
        with self.assertRaises(RuntimeError):
            check_bounds(joined + bounds, False)
        check_shoulder(wall, False)
        check_shoulder(built, True)
        for bad, clear in ((wall, True), (built, False), (built + "FC ROOM LOST", True)):
            with self.assertRaises(RuntimeError):
                check_shoulder(bad, clear)

    def test_guest_mining_hides_preview_and_clears_on_full_stock(self):
        from check_adhoc import check_miner_frame, mining_sequence
        frame = bytearray(480 * 272 * 3)
        mint = bytes.fromhex("67eaab")
        yellow = bytes.fromhex("ffdc80")
        start = 3 * (480 * 153 + 215)
        frame[start:start+60] = yellow * 20
        self.assertEqual(check_miner_frame(frame, "dig"), ("dig", 20))
        dig = bytes(frame)
        x = 3 * (480 * 67 + 100)
        frame[x:x+600] = mint * 200
        with self.assertRaises(ValueError):
            check_miner_frame(frame, "dig")
        frame[start:start+60] = bytes(60)
        self.assertEqual(check_miner_frame(frame, "place"), ("place", 0))
        place = bytes(frame)
        frame[x:x+600] = bytes(600)
        for y in range(205, 224):
            x = 3 * (480 * y + 326)
            frame[x:x+12] = yellow * 4
        self.assertEqual(check_miner_frame(frame, "full"), ("full", 0))
        full = bytes(frame)
        self.assertEqual(mining_sequence(place + dig + full + place * 69, "guest", False),
                         ["place", "dig", "full", "place"])
        with self.assertRaises(ValueError):
            mining_sequence(place + full + dig + place * 69, "guest", False)
        frame[start:start+3] = yellow
        for bad in [frame, frame[1:]]:
            with self.assertRaises(ValueError):
                check_miner_frame(bad, "full")

    def test_last_transfer_requires_full_pack_and_disabled_arrow(self):
        from check_demo import check_rack_frame
        frame = bytearray(480 * 272 * 3)
        mint = bytes.fromhex("67eaaf")
        def draw(x, y, strip):
            pos = 3 * (480*y+x)
            frame[pos:pos+len(strip)] = strip
        draw(44, 116, mint * 172)
        draw(264, 116, bytes.fromhex("ffdc80") * 169 + bytes.fromhex("162130") * 3)
        draw(33, 180, mint)
        check_rack_frame(frame, 999, 980)
        with self.assertRaises(ValueError):
            check_rack_frame(frame, 980, 999)
        draw(237, 93, mint)
        with self.assertRaises(ValueError):
            check_rack_frame(frame, 999, 980)

        draw(237, 93, bytes(3))
        draw(44, 116, mint * 166 + bytes.fromhex("162130") * 6)
        check_rack_frame(frame, 961, 980, stale=True)
        with self.assertRaises(ValueError):
            check_rack_frame(frame, 961, 980, stale=True, warning=True)
        draw(33, 180, bytes.fromhex("f47975"))
        check_rack_frame(frame, 961, 980, stale=True, warning=True)
        with self.assertRaises(ValueError):
            check_rack_frame(frame, 961, 980, stale=True)

    def test_one_shared_source_can_yield_one_of_two_items(self):
        from check_adhoc import check_team_shore
        fill = "FC TEAM 24 1 1 0 12 0\nFC TEAM 101 2 1 0 12 0\n"
        mine = fill + "FC TEAM 363 2 2 0 12 0\n"
        check_team_shore(fill, "fill")
        check_team_shore(mine, "mine")
        for log, mode, qty in [(fill, "fill", 1), (mine, "mine", 2)]:
            left = log + f"FC TEAM 625 1 {qty} 0 12 0\n"
            check_team_shore(left, mode, leave=True)
            check_team_shore(log.split("\n", 1)[1], mode, leave=True, host=False)
            for stage in [log, left.replace("625", "99"), left.replace("625 1", "625 2"),
                          left.replace(f"625 1 {qty}", "625 1 3")]:
                with self.assertRaises(RuntimeError):
                    check_team_shore(stage, mode, leave=True)
        for bad, mode in [(fill, "mine"), (mine, "fill"), (mine + "FC ROOM LOST\n", "mine"),
                          (mine.replace("363 2", "363 1"), "mine"),
                          (mine + "FC TEAM 381 2 3 0 12 0\n", "mine"), ("", "fill")]:
            with self.assertRaises(RuntimeError):
                check_team_shore(bad, mode)

    def test_tower_requires_one_visible_crossing_only_with_a_distant_guest(self):
        from check_adhoc import check_tower_frames
        size = 480*272*3
        movie = bytearray(90*size)
        with self.assertRaisesRegex(ValueError, "water"):
            check_tower_frames(movie, "near")
        for n in range(90):
            for x, y, rgb in ((173, 126, "1d4360"), (170, 145, "383f51")):
                i = n*size+(480*y+x)*3
                movie[i:i+3] = bytes.fromhex(rgb)

        def trail(xs, first=40):
            for n, x in enumerate(xs, first):
                start = n*size+(480*111+x)*3
                movie[start:start+30] = bytes.fromhex("574a70")*10

        self.assertEqual(check_tower_frames(movie, "near"), [])
        with self.assertRaises(ValueError):
            check_tower_frames(movie, "far")
        with self.assertRaises(ValueError):
            check_tower_frames(movie[:size], "near")
        trail([250, 278, 278, 322])
        self.assertEqual(check_tower_frames(movie, "far"),
                         [(40, 254), (41, 282), (42, 282), (43, 326)])
        with self.assertRaises(ValueError):
            check_tower_frames(movie, "near")
        trail([310], first=39)
        with self.assertRaises(ValueError):
            check_tower_frames(movie, "far")

    def test_room_status_needs_the_complete_backing_and_text(self):
        from check_adhoc import check_room_status
        for row in (17, 51, 99, 107):
            frame = bytearray(b"\x18\x23\x32"*(480*272))
            with self.assertRaises(ValueError):
                check_room_status(frame, row, True)
            for i in range(319):
                pixel = (480*(row+i//200)+232+i%200)*3
                frame[pixel:pixel+3] = b"\xff"*3
            check_room_status(frame, row, True)
            check_room_status(frame, row, False)
            with self.assertRaises(ValueError):
                check_room_status(frame, row, True, players=2)
            frame[pixel+3:pixel+6] = b"\xff"*3
            check_room_status(frame, row, True, players=2)
            with self.assertRaises(ValueError):
                check_room_status(frame, row, True, players=4)
            frame[(480*(row-5)+224)*3] = 255
            with self.assertRaises(ValueError):
                check_room_status(frame, row, False)

    def test_landing_camera_requires_a_visible_scene_and_free_center(self):
        from check_adhoc import check_landing_view
        frame = bytearray(480*272*3)
        start = (480*130+200)*3
        with self.assertRaises(ValueError):
            check_landing_view(frame)
        frame[start:start+240] = bytes(range(210)) + b"\xff"*30
        check_landing_view(frame)
        for rgb in ("3ca686", "389a7c", "2c7961"):
            frame[start:start+3] = bytes.fromhex(rgb)
            with self.assertRaises(ValueError):
                check_landing_view(frame)

    def test_prepare_and_replay_select_the_same_team_fixture(self):
        from types import SimpleNamespace
        from check_adhoc import team_fixture_args
        flags = dict(team_landing="--landing", team_rack="--team-rack", team_mining="--mining",
                     team_rescue="--rescue", team_wagon="--wagon", team_shore="--shore",
                     team_tower="--team-tower")
        options = SimpleNamespace(**dict.fromkeys(flags, False))
        self.assertEqual(team_fixture_args(options), [])
        for mode, flag in flags.items():
            values = {"team_shore": ["mine", "fill"], "team_tower": ["near", "far"]}.get(mode, [True])
            for value in values:
                setattr(options, mode, value)
                expected = [flag] if value is True else [flag, value]
                self.assertEqual(team_fixture_args(options), expected)
            setattr(options, mode, False)

    def test_three_visitors_cannot_share_the_hosts_floor(self):
        from check_adhoc import check_landings
        left = "FC ROOM LANDING -1 0 0\n"
        right = "FC ROOM LANDING 1 0 0\n"
        rear = "FC ROOM LANDING 0 0 1\n"
        self.assertEqual(check_landings([rear, right, left]), [(0, 0, 1), (1, 0, 0), (-1, 0, 0)])
        for bad in ("", left, right, rear + rear, "FC ROOM LANDING 0 0 0\n",
                    "FC ROOM LANDING 0 0 -1\n", "FC ROOM LANDING 0 1 1\n"):
            with self.assertRaises(RuntimeError):
                check_landings([left, right, bad])

    def test_tower_expiration_is_checked_per_tick_even_when_the_frame_spans_the_draw(self):
        from check_adhoc import check_tower_leave
        pre = ("FC TEAM 192203 1 0 0 12 0\nFC TEAM 192281 2 0 0 12 0\n"
               "FC ROOM LIVE 192281 19 0 0\nFC ROOM LIVE 192360 23 0 0\n"
               "FC ROOM LIVE 192420 23 0 0\nFC ROOM LIVE 192480 23 0 0\n"
               "FC ROOM LIVE 192540 23 0 0\n")
        final = "FC TEAM 192601 1 0 0 11 0\n"
        for tick in (192599, 192600, 192601):
            event = f"FC ROOM EXPIRED {tick} 1\n"
            log = pre + event + final
            self.assertEqual(check_tower_leave(log, host=True), tick)
            for bad in (pre + final, log + event, log + "FC ROOM LOST\n",
                        log.replace("23 0 0", "23 1 0"), log.replace("19 0 0", "19 0 1"),
                        log.replace("EXPIRED", "EXPIRED 1"), log.replace("11 0", "12 0"),
                        log.replace("11 0", "11 1"), log.replace("192540", "192480"),
                        log.replace("1 0 0 11", "2 0 0 11")):
                with self.assertRaises(RuntimeError):
                    check_tower_leave(bad, host=True)
        early = ("FC ROOM EXPIRED 192580 1\nFC TEAM 192580 1 0 0 12 0\n" + final)
        late = ("FC TEAM 192600 2 0 0 11 0\nFC ROOM LIVE 192600 23 0 0\n"
                "FC ROOM EXPIRED 192621 1\nFC TEAM 192622 1 0 0 11 0\n")
        self.assertEqual(check_tower_leave(pre + early, host=True), 192580)
        self.assertEqual(check_tower_leave(pre + late, host=True), 192621)
        guest = "FC TEAM 192300 2 0 0 12 0\nFC ROOM LIVE 192300 23 0 0\n"
        self.assertIsNone(check_tower_leave(guest, host=False))
        for bad in (guest + late, guest + "FC ROOM EXPIRED 192600 1\n", guest.replace("192300", "192600")):
            with self.assertRaises(RuntimeError):
                check_tower_leave(bad, host=False)

    def test_two_players_must_observe_the_natural_draw_and_collection(self):
        from check_adhoc import check_team_tower
        host = "FC TEAM 192201 1 0 0 12 0\n"
        joined = "FC TEAM 192392 2 0 0 12 0\nFC TEAM 192601 2 0 0 11 0\n"

        def records(values):
            return "".join(f"FC ROOM LIVE {192540+i*60} 23 {b} {p}\n"
                           for i, (b, p) in enumerate(values))

        quiet = records([(0, 0)]*4)
        active = records([(0, 0), (1, 0), (1, 0), (0, 1)])
        for prefix in (host, ""):
            for name, expected, other in (("near", quiet, active), ("far", active, quiet)):
                header = prefix + joined
                log = header + expected
                self.assertEqual(check_team_tower(log, name, bool(prefix)), (192540, 192720))
                for invalid in (header + other, header, log + "FC ROOM LOST\n",
                                log.replace("192392", "192600"), log.replace("23 ", "0 "),
                                log.replace("11 0", "12 0"), log.replace("192601", "192599"),
                                log.replace("192540", "192410"), log.rsplit("FC ROOM LIVE", 1)[0]):
                    with self.assertRaises(RuntimeError):
                        check_team_tower(invalid, name, bool(prefix))
        for bad in (active.replace(" 1 0", " 0 0"), active.replace(" 0 1", " 0 2")):
            with self.assertRaises(RuntimeError):
                check_team_tower(joined + bad, "far", False)

    def test_guest_aims_at_the_wagon_without_mining_the_rail_after_departure(self):
        from check_adhoc import check_wagon_frames

        def sample(title):
            frame = bytearray(480*272*3)
            for i, ch in enumerate(title):
                if ch != " ":
                    pixel = (17*480+185+i*8)*3
                    frame[pixel:pixel+3] = b"\xff"*3
            return bytes(frame)

        rail = sample("TRACK    NO CART")
        wagon = sample("WATER PAIL X64  HOST ONLY")
        frames = [rail]*14 + [wagon]*8 + [rail]*38
        self.assertEqual(check_wagon_frames(b"".join(frames)), list(range(14, 22)))
        with self.assertRaises(ValueError):
            check_wagon_frames(b"".join(frames[10:] + frames[:10]))
        with self.assertRaises(ValueError):
            check_wagon_frames(rail*60)
        with self.assertRaises(ValueError):
            check_wagon_frames(b"".join(frames[:-1] + [sample("TRACK    UP USE")]))
        bar = (153*480+215)*3
        frames[31] = rail[:bar] + bytes.fromhex("ffdc80")*16 + rail[bar+48:]
        with self.assertRaisesRegex(ValueError, "track mining during wagon"):
            check_wagon_frames(b"".join(frames))
        late = [rail]*29 + [wagon]*8 + [rail]*23
        late[25] = frames[31]
        with self.assertRaisesRegex(ValueError, r"missed wagon.*cargo samples \[29,.*mining samples \[25\]"):
            check_wagon_frames(b"".join(late))

    def test_flow_must_be_local_to_solo_play(self):
        from check_adhoc import check_shore_water
        basic = bytes((66, 152, 191))*(480*272)
        clear = bytes((111, 162, 181))*(480*272)
        check_shore_water(basic, basic, False)
        check_shore_water(clear, basic, True)
        for a, b in ((basic, basic), (clear, clear), (clear, b""), (bytes([255])*len(clear), basic)):
            with self.assertRaises(ValueError):
                check_shore_water(a, b, True)

    def test_team_shore_icons_and_guest_progress_must_agree_on_who_won(self):
        from check_adhoc import check_shore_frames
        base = bytearray(480*272*3)
        def sample(pixel, color, n=1):
            frame = base.copy()
            frame[3*pixel:3*(pixel+n)] = bytes.fromhex(color)*n
            return frame
        empty = sample(247*480+32, "223245")
        full = sample(247*480+32, "46b6f5")
        mine = sample(17*480+126, "ffffff")
        for mode, peak, icon, number in [("fill", 25, full, base), ("mine", 45, empty, mine)]:
            bar = sample(153*480+215, "ffdc80", peak)
            for host, raw in [(True, empty*16 + icon*24), (False, base*10 + bar*5 + number*25)]:
                check_shore_frames(raw, host, mode)
                with self.assertRaises(ValueError):
                    check_shore_frames(raw, host, "fill" if mode == "mine" else "mine")
        with self.assertRaises(ValueError):
            check_shore_frames(base, False, "fill")

    def test_guest_mines_while_the_host_confirms_a_fresh_stack(self):
        from check_adhoc import check_team_rack
        log = ("FC TEAM 17542 2 949 0 12 0\nFC TEAM 17826 2 950 0 12 0\n"
               "FC TEAM 17936 2 961 0 12 0\nFC TEAM 18000 2 961 0 11 0\n")
        self.assertEqual(check_team_rack(log), [17826, 17936])
        guest = log.split("FC TEAM 17936")[0]
        left = log + "FC TEAM 18067 1 961 0 11 0\n"
        self.assertEqual(check_team_rack(guest, leave=True, host=False), [17826])
        self.assertEqual(check_team_rack(left, leave=True), [17826, 17936])
        for bad, host in [(guest, True), (log, True), (log, False)]:
            with self.assertRaises(RuntimeError):
                check_team_rack(bad, leave=True, host=host)
        for bad in (log.replace("950", "949"), log.replace("961", "972"), log.replace("17826", "17936"),
                    log.replace("950 0", "950 1"), log.replace(" 2 ", " 1 "), log + "FC ROOM LOST\n", ""):
            with self.assertRaises(RuntimeError):
                check_team_rack(bad)

    def test_two_miners_must_trade_the_last_space_in_order(self):
        from check_adhoc import check_team_mining
        log = ("FC TEAM 101 1 998 0 12 0\nFC TEAM 211 2 998 0 12 0\n"
               "FC TEAM 299 2 999 0 12 0\nFC TEAM 375 2 998 0 12 0\n"
               "FC TEAM 421 2 999 0 12 0\nFC TEAM 551 1 999 0 12 0\n")
        self.assertEqual(check_team_mining(log), [211, 299, 375, 421])
        for bad in (log.replace("299 2", "299 1"), log.replace("375", "299"),
                    log.replace("375 2 998", "375 2 999"), log.replace("551 1 999", "551 1 998"),
                    log.replace("999 0", "999 1"), log + "FC ROOM LOST\n", ""):
            with self.assertRaises(RuntimeError):
                check_team_mining(bad)

    def test_team_recovery_distinguishes_guest_and_host_life(self):
        from check_adhoc import check_rescue
        host = "FC TEAM 110 2 18 0 6 0\nFC TEAM 390 2 0 18 10 1\n"
        guest = "FC TEAM 111 2 18 0 12 0\nFC TEAM 392 2 0 18 12 0\n"
        check_rescue(host, 2, True)
        check_rescue(guest, 2, False)
        for bad in (guest, host.replace("390", "380"), host.replace("18 10", "17 10"),
                    host.replace("10 1", "10 2"), host + "FC ROOM LOST\n"):
            with self.assertRaises(RuntimeError):
                check_rescue(bad, 2, True)

    def test_team_requires_one_meal_and_host_owned_stock(self):
        from check_adhoc import check_team
        log = ("FC TEAM 101 4 2 0 12 0\nFC TEAM 145 4 1 0 12 0\n"
               "FC TEAM 192 4 0 0 18 0\n")
        self.assertEqual(check_team(log, 4, False), 1)
        self.assertEqual(check_team(log.replace("18", "12"), 4, True), 0)
        with self.assertRaises(RuntimeError):
            check_team(log, 4, True)
        for bad in (log.replace("145", "101"), log.replace("4 1", "4 2"),
                    log.replace("18 0", "18 1"), log.replace("0 18", "1 18"),
                    log + "FC ROOM LOST\n", log + "FC TEAM 224 3 1 0 18 0\n"):
            with self.assertRaises(RuntimeError):
                check_team(bad, 4, False)

    def test_stock_attempts_require_each_guest_on_a_confirmed_target(self):
        from check_adhoc import check_stock_presses
        log = "FC STOCK 100 6\nFC STOCK 101 8\nFC PRESS 120 14\n"
        self.assertEqual(check_stock_presses(log, 3)[2], [("STOCK", 101), ("PRESS", 120)])
        for bad in (log.replace("100 6", "100 4"), log.replace("120 14", "120 15"),
                    log.replace("101 8", "101 16"), log.replace("120 14", "101 14"),
                    log + "FC STROKE 120 2\n", log + "FC PRESS 121 2\n"):
            with self.assertRaises(RuntimeError):
                check_stock_presses(bad, 3)

    def test_pipe_requires_held_l_on_both_sides_of_the_last_transfer(self):
        from check_adhoc import check_pipe_holds
        log = "FC STOCK 100 6\nFC PRESS 120 6\nFC PIPE 120 6 0\n"
        log += "".join(f"FC PIPE {tick} 0 6\n" for tick in range(124, 148))
        self.assertEqual(check_pipe_holds(log, 2), [(120, 120, 124, 147)] * 2)
        for bad in (log.replace("120 6 0", "120 4 2"), log.replace("130 0 6", "130 0 4"),
                    log.replace("130 0 6", "130 2 6"), log.replace("130 0 6", "130 0 8"),
                    log.replace("130 0 6", "130 0 7"), log.replace("130 0 6", "129 0 6"),
                    log + "FC STROKE 150 4\n", log + "FC PRESS 155 2\n"):
            with self.assertRaises(RuntimeError):
                check_pipe_holds(bad, 2)

    def test_four_builder_strokes_must_include_each_seat_and_all_three_stages(self):
        from check_adhoc import joint_strokes
        wall = "".join(f"FC ROOM EDITS {n} BODIES 0\n" for n in [45, 46, 49, 45, 48, 49])
        log = wall + "FC STROKE 10 1\nFC STROKE 11 14\nFC STROKE 24 15\nFC STROKE 60 3\nFC STROKE 63 12\n"
        self.assertEqual(joint_strokes(log, True),
                         [[10, 24, 60], [11, 24, 60], [11, 24, 63], [11, 24, 63]])
        self.assertEqual(joint_strokes(wall, False), [])
        for bad in (log.replace("11 14", "11 6"), log.replace("11 14", "11 16"),
                    log.replace("11 14", "10 14"), log.replace("63 12", "70 12"),
                    log.replace("49 BODIES", "47 BODIES"), log.replace("46 BODIES", "50 BODIES")):
            with self.assertRaises(RuntimeError):
                joint_strokes(bad, True)

    def test_one_action_per_face_requires_all_four_inputs(self):
        from check_adhoc import joint_strokes
        wall = "".join(f"FC ROOM EDITS {n} BODIES 0\n" for n in (54, 55, 54, 55))
        log = wall + "".join(f"FC PRESS {t} 1\nFC STROKE {t} 1\nFC PRESS {t+2} 14\n"
                             for t in (17, 50, 84))
        self.assertEqual(joint_strokes(log, True, True),
                         [[17, 50, 84], [19, 52, 86], [19, 52, 86], [19, 52, 86]])
        self.assertEqual(joint_strokes(wall, False, True), [])
        for bad in (log.replace("19 14", "19 6"), log.replace("STROKE 50 1", "STROKE 50 3"),
                    log.replace("55 BODIES", "56 BODIES"), log.replace("19 14", "25 14"),
                    log.replace("STROKE 84", "STROKE 86")):
            with self.assertRaises(RuntimeError):
                joint_strokes(bad, True, True)

    def test_turning_across_a_face_waits_for_confirmation(self):
        from check_adhoc import joint_strokes
        wall = "".join(f"FC ROOM EDITS {n} BODIES 0\n" for n in (45, 49, 45, 49))
        log = (wall + "FC TURN 10 1\nFC PRESS 10 1\nFC TURN 12 14\nFC PRESS 12 14\n"
               "FC TURN 50 15\nFC PRESS 50 15\nFC STROKE 50 15\n"
               "FC PRESS 80 15\nFC STROKE 80 15\nFC PRESS 120 15\nFC STROKE 120 15\n")
        self.assertEqual(joint_strokes(log, True, turn=True),
                         [[10, 50, 80, 120]] + [[12, 50, 80, 120]] * 3)
        self.assertEqual(joint_strokes(wall, False, turn=True), [])
        for invalid in ("FC STROKE 10 1\n" + log, log.replace("TURN 12 14", "TURN 12 6"),
                        log.replace("PRESS 50", "PRESS 51"), log.replace("STROKE 120", "STROKE 121"),
                        log + "FC TURN 120 15\n", log.replace("TURN 50", "TURN 49")):
            with self.assertRaises(RuntimeError):
                joint_strokes(invalid, True, turn=True)

    def test_moving_builders_must_repeat_while_moving_and_turning(self):
        from check_adhoc import stride_holds
        wall = "".join(f"FC ROOM EDITS {n} BODIES 0\n" for n in (45, 49, 53, 49, 45, 49, 53))
        log = wall
        for t in (20, 65, 120):
            log += f"FC TURN {t} 15\nFC PRESS {t} 15\n"
            log += "".join(f"FC STRIDE {k} 15\n" for k in range(t, t + 17))
            log += f"FC STROKE {t} 15\nFC STROKE {t+11} 15\n"
        self.assertEqual(stride_holds(wall, False), [])
        self.assertEqual(stride_holds(log, True), [[20, 17, 65, 17, 120, 17]] * 4)
        for bad in (log.replace("STRIDE 31 15", "STRIDE 31 7"), log.replace("53 BODIES", "52 BODIES"),
                    log.replace("TURN 20 15", "TURN 20 14"), log.replace("STROKE 76", "STROKE 77"),
                    log.replace("PRESS 65 15", "PRESS 65 13"), log + "FC STROKE 180 4\n",
                    log.replace("STRIDE 135", "STRIDE 134")):
            with self.assertRaises(RuntimeError):
                stride_holds(bad, True)

    def test_ride_requires_cross_chunk_travel_for_each_guest(self):
        from check_adhoc import validate_worlds
        from contextlib import redirect_stdout
        from io import StringIO
        states = {t: bytes([t]) for t in range(6)}
        worlds = "".join(f"WORLD {t} {b.hex()}\n" for t, b in states.items())
        seats = "".join(f"SEAT {t} {x}\n" for t, x in enumerate([14, 15, 19, 21, 24, 30]))
        with patch("check_adhoc.subprocess.check_output", return_value=worlds + seats), redirect_stdout(StringIO()):
            validate_worlds([states, states], "ride")
            with self.assertRaisesRegex(RuntimeError, "boundary"):
                validate_worlds([states, {t: states[t] for t in range(2, 6)}], "ride")
        with patch("check_adhoc.subprocess.check_output", return_value=worlds):
            with self.assertRaisesRegex(RuntimeError, "missing reference"):
                validate_worlds([states], "ride")

    def test_continuous_window_requires_a_shared_minute_and_no_stalls(self):
        from check_adhoc import continuous_window
        def sample(begin):
            return [[begin+60*i, 133, 3, 12+i//3] for i in range(65)]
        host, guest = sample(3000), sample(3120)
        self.assertEqual(continuous_window([host, guest], 60), (3120, 6840))
        for other in [[], sample(3300), guest[:24]+guest[26:],
                      [r[:-1]+[12] for r in guest], guest[:12]+guest[11:]]:
            with self.assertRaises(RuntimeError):
                continuous_window([host, other], 60)

    def test_room_traffic_proves_the_selected_transfer_was_used(self):
        from check_adhoc import wire_counts
        for mode, replies, packed in [("classic", 100, 0), ("packed", 100, 75), ("paced", 40, 23)]:
            good = f"FC WIRE {mode} 100 {replies} {packed} 20000\n"
            self.assertEqual(wire_counts(good, mode), (100, replies, packed, 20000))
            for bad in ["", good * 2, good.replace(mode, "unknown"), good.replace("20000", "1000"),
                        good.replace("20000", "200000"), f"FC WIRE {mode} 100 100 100 20000"]:
                with self.assertRaises(RuntimeError):
                    wire_counts(bad, mode)
        with self.assertRaises(RuntimeError):
            wire_counts("FC WIRE packed 100 100 0 20000", "packed")
        with self.assertRaises(RuntimeError):
            wire_counts("FC WIRE paced 100 100 60 20000", "paced")

    def test_reopened_island_returns_to_classic_until_discovered(self):
        from check_adhoc import host_traffic
        first = "FC ROOM HOST\nFC WIRE auto 20 20 13 7000\n"
        second = "FC ROOM HOST\nFC WIRE auto 8 8 0 3000\n"
        self.assertEqual(host_traffic(first+second, "auto", rejoin=True),
                         [(20, 20, 13, 7000), (8, 8, 0, 3000)])
        for bad in [first, second+first, first+first, second+second, second+first+second]:
            with self.assertRaises(RuntimeError):
                host_traffic(bad, "auto", rejoin=True)

    def test_automatic_transfer_requires_agreement_on_both_sides(self):
        from check_adhoc import verified_deltas, wire_counts
        for expected in [True, False]:
            n = 12 if expected else 0
            traffic = f"FC WIRE auto 20 20 {n} 7000"
            guest = f"FC DELTAS {n}"
            self.assertEqual(wire_counts(traffic, "auto", deltas=expected)[2], n)
            self.assertEqual(verified_deltas(guest, capable=expected), n)
            with self.assertRaises(RuntimeError):
                wire_counts(traffic, "auto", deltas=not expected)
            for bad in ["", guest, "FC DELTAS -1", "FC DELTAS 1 0", guest+"\n"+guest]:
                with self.assertRaises(RuntimeError):
                    verified_deltas(bad, capable=not expected)

    def test_cancel_requires_a_join_before_the_first_frame(self):
        from check_adhoc import check_cancellation
        good = "FC ROOM JOINED\nFC FINAL 124 0\nFC ROOM END 7 EDITS 0\n"
        check_cancellation(good)
        ordinary = good.replace("FC FINAL 124 0", "FC RETAIN 169")
        check_cancellation(ordinary, reused=True, traced=False)
        for bad in [ordinary+"FC PRESENT 1 2 3\n", good, ordinary.replace("169", "0")]:
            with self.assertRaises(RuntimeError):
                check_cancellation(bad, reused=True, traced=False)
        check_cancellation(good + "FC RETAIN 169\n", reused=True)
        with self.assertRaises(RuntimeError):
            check_cancellation(good + "FC RETAIN 168\n", reused=True)
        with self.assertRaises(RuntimeError):
            check_cancellation(good + "FC ROWS READY\n")
        for bad in ["", good + good, good + "FC READY 20 124 6\n", good + "FC PRESENT 10 20 30\n",
                    good.replace("END 7", "END 0"),
                    good.replace("EDITS 0", "EDITS 1"), good.replace("FC FINAL", "NO TRACE")]:
            with self.assertRaises(RuntimeError):
                check_cancellation(bad)

    def test_preview_pixels_distinguish_side_aim_from_cart_placement(self):
        from check_demo import check_placement_pixels
        frame = bytearray(480*272*3)
        self.assertEqual(check_placement_pixels(frame, "tool"), 0)
        with self.assertRaises(ValueError):
            check_placement_pixels(frame, "cart-above")
        for y, stage in [(44, "cart-above"), (135, "block-side")]:
            at = (y*480+170)*3
            frame[at:at+330] = b"\x67\xea\xab"*110
            self.assertGreater(check_placement_pixels(frame, stage), 100)
            for bad in {"block-side", "cart-above", "no-stock"} - {stage}:
                with self.assertRaises(ValueError):
                    check_placement_pixels(frame, bad)

    def test_restore_checks_the_generator_and_the_complete_near_square(self):
        from check_restore import metrics
        full = "FC RESTORE full 0 169 0 2031639 2085415\nFC EXIT\n"
        kept = "FC RESTORE reuse 160 9 0 370973 417081\nFC EXIT\n"
        self.assertEqual(metrics(full, "full", "kit"), (0, 169, 2031639, 2085415))
        self.assertEqual(metrics(kept, "reuse", "kit"), (160, 9, 370973, 417081))
        self.assertEqual(metrics(full.replace("full", "reuse"), "reuse", "joint")[0], 0)
        for bad in ["", kept + kept, full, kept.replace("9 0", "9 1"),
                    kept.replace("160 9", "160 8"), kept.replace("160 9", "161 8"),
                    kept.replace("370973", "417081"), kept.replace("FC EXIT", "")]:
            with self.assertRaises(ValueError):
                metrics(bad, "reuse", "kit")
        with self.assertRaises(ValueError):
            metrics(kept, "reuse", "joint")

    def test_filter_status_checks_the_whole_stripe(self):
        from check_demo import check_sorter_pixels
        for jammed, color in [(True, "f47975"), (False, "65eba2")]:
            frame = bytearray(480 * 272 * 3)
            for y in range(12, 72):
                start = (480*y + 292) * 3
                frame[start:start+12] = bytes.fromhex(color)*4
            check_sorter_pixels(frame, jammed)
            with self.assertRaises(ValueError):
                check_sorter_pixels(frame, not jammed)
            frame[start] ^= 1
            with self.assertRaises(ValueError):
                check_sorter_pixels(frame, jammed)

    def test_kiln_gauge_requires_the_right_state_and_progress(self):
        from check_demo import check_kiln_pixels
        frame = bytearray(480 * 272 * 3)
        red = bytes.fromhex("f47975")
        for y in range(56, 60):
            p = (480 * y + 292) * 3
            frame[p:p+12] = red * 4
            frame[p+30:p+510] = red * 152 + bytes.fromhex("314256") * 8
        check_kiln_pixels(frame, "full", 19)
        for case, step in [("full", 18), ("run", 19), ("empty", 0)]:
            with self.assertRaises(ValueError):
                check_kiln_pixels(frame, case, step)
        frame[p+32] ^= 1
        with self.assertRaises(ValueError):
            check_kiln_pixels(frame, "full", 19)

    def test_detail_warning_requires_the_entire_stripe(self):
        from check_demo import check_detail_warning
        frame = bytearray(480 * 272 * 3)
        check_detail_warning(frame, False)
        for y in range(86, 104):
            start = (y * 480 + 12) * 3
            frame[start:start+12] = b"\xf4\x79\x75" * 4
        check_detail_warning(frame, True)
        with self.assertRaises(ValueError):
            check_detail_warning(frame, False)
        frame[start] = 0
        for bad in [frame, frame[:-1]]:
            for expected in [True, False]:
                with self.assertRaises(ValueError):
                    check_detail_warning(bad, expected)

    def test_long_ride_stays_in_flight_and_off_the_track(self):
        from check_adhoc import follow_cart
        log = ("FC FOLLOW 204 26 11 86 6 1\nFC ROLL 204 26 26624 26624\n"
               "FC FOLLOW 463 48 42 86 6 1\nFC ROLL 463 48 48128 48128\n"
               "FC ROLL 690 67 68096 68096\n")
        self.assertEqual(follow_cart(log)[1][2:], (42, 86, 6, 1))
        for bad in ["48 81 4 0", "42 86 4 1", "42 81 6 1", "42 86 6 0", "10 86 6 1"]:
            with self.assertRaises(RuntimeError):
                follow_cart(log.replace("42 86 6 1", bad))
        with self.assertRaises(RuntimeError):
            follow_cart(log.replace("690 67", "690 63"))

    def test_ride_room_trace_checks_each_host_exit(self):
        from check_adhoc import ride_host_sessions

        def session(tick):
            data = tick.to_bytes(4, "little") + bytes(9) + (39).to_bytes(4, "little")
            return (f"FC ROOM HOST\nFC ROOM ARRIVAL\nFC ROOM LIVE {tick} 36 3 0\n"
                    f"FC DATA {tick} 0 17 {data.hex()}\nFC FINAL {tick} 39\nFC ROOM END 1 EDITS 39\n")

        parts = session(30) + session(42)
        self.assertEqual([list(v) for v in ride_host_sessions(parts)], [[30], [42]])
        for bad in [session(42), parts+session(54), session(30)+session(30),
                    parts.replace("FC FINAL 42 39", "FC FINAL 42 38"),
                    parts.replace("FC FINAL 30 39", ""), parts.replace("FC ROOM ARRIVAL", "")]:
            with self.assertRaises(RuntimeError):
                ride_host_sessions(bad)

    def test_guest_cart_rejoin_cannot_interpolate_a_missing_ride(self):
        from check_adhoc import ride_return
        log = ("FC ROOM JOINED\nFC ROLL 6 1 1024 1024\nFC ROLL 18 2 1536 1536\n"
               "FC ROLL 30 3 2304 2304\nFC ROOM LOST\nFC ROLL 30 3 3072 3072\n"
               "FC ROLL 30 3 3072 3072\nFC ROOM RESUMED\nFC ROLL 44 4 4096 4096\n"
               "FC ROLL 54 5 4608 4608\nFC ROLL 66 6 5200 5200\nFC ROOM END 10 EDITS 39\n")
        self.assertEqual(ride_return(log), (30, 2, 44))
        for bad in [log.replace("3072 3072", "3000 3000"), log.replace("44 4", "30 4"),
                    log.replace("4096 4096", "3400 3400"), log.replace("FC ROOM RESUMED", ""),
                    log.replace("FC ROLL 54 5", "FC ROLL 54 4"), log+log]:
            with self.assertRaises(RuntimeError):
                ride_return(bad)

    def test_guest_cart_path_must_follow_one_confirmed_cell(self):
        from check_adhoc import check_cart_path
        seats = {4: -1, 6: 0, 9: 0, 18: 1}
        frames = [(4, -1, -1024, -1024), (6, 0, -1024, -1024), (6, 0, -768, -768),
                  (9, 0, -512, -512), (18, 1, 1024, 1024)]
        self.assertEqual(check_cart_path(frames, seats, "smooth"), (5, 2, 1, 2, 1))
        step = [(t, c, c*1024, c*1024) for t, c, _, _ in frames]
        self.assertEqual(check_cart_path(step, seats, "step"), (5, 0, 0, 2, 2))
        for wrong in [(9, 0, -800, -800), (9, 0, -10, -9), (9, 0, 1, 1),
                      (9, 1, 1024, 1024), (18, 1, 512, 512), (4, -1, -1024, -1024)]:
            with self.assertRaises(RuntimeError):
                check_cart_path(frames[:3]+[wrong], seats, "smooth")
        for path, mode in [(frames, "step"), (step, "smooth")]:
            with self.assertRaises(RuntimeError):
                check_cart_path(path, seats, mode)

    def test_dense_camera_comparison_requires_one_valid_angle_pair(self):
        from check_restore import camera_bits
        import struct
        row = "FC CAMERA 1065353216 3204448256"
        self.assertEqual(camera_bits(row), struct.pack("<ff", 1., -0.5))
        for bad in ("", row+"\n"+row, "FC CAMERA 0", "FC CAMERA 0 1073741824",
                    "FC CAMERA 2143289344 0"):
            with self.assertRaises(ValueError):
                camera_bits(bad)

    def test_dense_display_checks_list_space_and_nonempty_world(self):
        from check_restore import display_metrics
        log = "FC DISPLAY 140 4050000 84552 942 30018"
        self.assertEqual(display_metrics(log), (140, 4050000, 84552, 942, 30018))
        for bad in ("", log+"\n"+log, log.replace("84552", "102404"), log.replace("140", "0"),
                    log.replace("4050000", "2900000"), log.replace("30018", "0")):
            with self.assertRaises(ValueError):
                display_metrics(bad)

    def test_shared_layers_check_real_geometry_and_distinct_capacity(self):
        from check_restore import pressure_metrics
        saved = ("FC RESTORE shared 0 169 0 4405111 4537865\n"
                 "FC RESERVE 0 739328\nFC DETAIL 5448288 0 169 295251 0\n"
                 "FC LAYERS 94 43008\nFC EXIT\n")
        reference = [169, 0, 5448288, 0, 169, 295251, 94, 43008]
        self.assertEqual(list(pressure_metrics(saved, "shared", reference)[:6]), reference[:6])
        for wrong in ("", "FC LAYERS 94 0", "FC LAYERS 0 43008", "FC LAYERS 93 43008"):
            with self.assertRaises(ValueError):
                pressure_metrics(saved.replace("FC LAYERS 94 43008", wrong), "shared", reference)
        with self.assertRaises(ValueError):
            pressure_metrics(saved.replace("295251", "276422"), "shared", reference)
        with self.assertRaises(ValueError):
            pressure_metrics(saved.replace("94 43008", "170 43008"), "shared", reference[:6]+[170, 43008])

    def test_turn_heading_uses_binary32_wraparound(self):
        from check_restore import heading
        import struct
        start = bytes(48)+struct.pack("<II", 1075235812, 3188677673)
        self.assertEqual(heading(start, 0), start[48:])
        self.assertEqual(heading(start, 181), struct.pack("<II", 1078489830, 3188677673))

    def test_material_runs_charge_private_vertices_and_isolate_reference_budget(self):
        from check_restore import pressure_metrics
        log = ("FC RESTORE spans 0 169 0 4453597 4571231\n"
               "FC RESERVE 0 739328\nFC DETAIL 8287936 0 169 295251 0\n"
               "FC LAYERS 94 43008\nFC PARTS 93 2839648\nFC EXIT\n")
        data = [169, 0, 8287936, 0, 169, 295251, 94, 43008, 93, 2839648]
        self.assertEqual(pressure_metrics(log, "spans", data)[2], data[2])
        for mode in ("early", "early-align", "early-words", "early-five"):
            early = log.replace("spans", mode)
            self.assertEqual(pressure_metrics(early, mode, data), pressure_metrics(log, "spans", data))
            with self.assertRaises(ValueError):
                pressure_metrics(log, mode, data)
            with self.assertRaises(ValueError):
                pressure_metrics(early.replace("FC PARTS 93", "FC PARTS 92"), mode, data)
        for wrong in ("", "FC PARTS 94 2839648", "FC PARTS 93 0", "FC PARTS 93 2839648\nFC PARTS 93 2839648"):
            with self.assertRaises(ValueError):
                pressure_metrics(log.replace("FC PARTS 93 2839648", wrong), "spans", data)
        for count, size in [(95, 2839648), (0, 2839648), (1, 8287936)]:
            with self.assertRaises(ValueError):
                pressure_metrics(log.replace("93 2839648", f"{count} {size}"), "spans", data[:8]+[count, size])
        large = log.replace("8287936", "9448032")
        data[2] = 9448032
        with self.assertRaises(ValueError):
            pressure_metrics(large, "spans", data)
        large = large.replace("spans", "reference").replace("94 43008", "0 0").replace("FC PARTS 93 2839648\n", "")
        for mode in ("reference", "frustum"):
            self.assertEqual(pressure_metrics(large.replace("reference", mode), mode, data[:6]+[0, 0])[2], 9448032)

    def test_repeated_islands_detect_total_and_contiguous_memory_loss(self):
        from check_restore import check_cycle_memory
        start = [(200, 190), (160, 153), (155, 150)]
        next_visit = [(200, 180), (160, 152), (155, 149)]
        final = [(200, 179), (160, 152), (155, 149)]
        check_cycle_memory(start + next_visit*3, 4)
        samples = start + next_visit + final*4
        check_cycle_memory(samples, 6)
        for index, changed in ((3, (199, 180)), (6, (200, 175)), (16, (160, 151)),
                               (17, (155, 148)), (2, (155, 149))):
            broken = samples.copy()
            broken[index] = changed
            with self.assertRaises(ValueError):
                check_cycle_memory(broken, 6)
        with self.assertRaises(ValueError):
            check_cycle_memory(samples[:-1], 6)
        with self.assertRaises(ValueError):
            check_cycle_memory(samples[:12], 4)

    def test_dense_cycle_checks_each_slot_and_memory_after_swap(self):
        from check_restore import cycle_metrics
        ref = [[169, 0, 8409696, 0, 169, 262803]]
        slot = ("FC RESTORE reserve 0 169 0 4000000 4100000\n"
                "FC RESERVE 1 233928\nFC DETAIL 8409696 0 169 262803 0\n"
                "FC SPACE 0 2048 1024\n")
        log = slot * 2 + "FC EXIT\n"
        self.assertEqual(cycle_metrics(log, ref, 2), [(2048, 1024)]*2)
        for bad in (log.replace("FC EXIT", ""), log.replace("SPACE 0", "SPACE 1", 1),
                    log.replace("1024", "0"), log.replace("2048", "512"),
                    log.replace("233928", "739328", 1), slot+log):
            with self.assertRaises(ValueError):
                cycle_metrics(bad, ref, 2)

    def test_dense_rotation_requires_stable_coverage_and_a_drained_queue(self):
        from check_restore import turn_metrics
        ref = [158, 11, 8845504, 0, 169, 276422]
        before = "FC QUEUE 158 96 4 11 18250 53120 87"
        after = "FC QUEUE 158 11 0 11 0 0 0"
        self.assertEqual(turn_metrics(before, ref, False), (85, 4, 18250, 53120, 87))
        self.assertEqual(turn_metrics(after, ref, True), (0, 0, 0, 0, 0))
        with self.assertRaises(ValueError):
            turn_metrics(after, ref, False)
        for bad in ("", before, after+"\n"+after, after.replace("158", "157"),
                    after.replace("11", "12"), after.replace("0 11", "1 11"),
                    after.replace("0 0 0", "0 1 0")):
            with self.assertRaises(ValueError):
                turn_metrics(bad, ref, True)

    def test_detail_reserve_requires_releasing_far_vertices(self):
        from check_restore import pressure_metrics
        counts = [169, 0, 8409696, 0, 169, 262803]
        saved = ("FC RESTORE reserve 0 169 0 4000000 4100000\n"
                 "FC RESERVE 1 233928\nFC DETAIL 8409696 0 169 262803 0\nFC EXIT\n")
        self.assertEqual(list(pressure_metrics(saved, "reserve", counts)[:6]), counts)
        for bad in ["FC RESERVE 1 739328", "FC RESERVE 0 233928", "FC RESERVE 0 739328", ""]:
            with self.assertRaises(ValueError):
                pressure_metrics(saved.replace("FC RESERVE 1 233928", bad), "reserve", counts)
        over = (8 << 20) + (448 << 10) + 1
        with self.assertRaises(ValueError):
            pressure_metrics(saved.replace("8409696", str(over)), "reserve", counts[:2]+[over]+counts[3:])

    def test_mesh_pressure_checks_pc_counts_footprints_and_capacity(self):
        from check_restore import pressure_metrics
        fixture = ("FC RESTORE planned 0 168 1 4000000 4100000\n"
                   "FC DETAIL 8349504 0 169 260922 1\nFC EXIT\n")
        reference = [168, 1, 8349504, 0, 169, 260922]
        self.assertEqual(list(pressure_metrics(fixture, "planned", reference)[:6]), reference)
        for bad in (fixture.replace("260922", "260923"), fixture.replace("8349504", "8388609"),
                    fixture.replace("168 1", "168 0"), fixture.replace("260922 1", "260922 0"),
                    fixture.replace("FC EXIT", ""), fixture + fixture):
            with self.assertRaises(ValueError):
                pressure_metrics(bad, "planned", reference)
        with self.assertRaises(ValueError):
            pressure_metrics(fixture, "full", reference)

    def test_far_reuse_requires_a_complete_matching_island(self):
        from check_restore import metrics
        warm = "FC RESTORE far 160 9 0 31000 67000\nFC HORIZON 361\nFC EXIT\n"
        cold = "FC RESTORE far 0 169 0 1730000 1781000\nFC HORIZON 0\nFC EXIT\n"
        self.assertEqual(metrics(warm, "far", "kit")[0], 160)
        self.assertEqual(metrics(cold, "far", "joint")[0], 0)
        for bad in (warm.replace("361", "360"), warm.replace("361", "0"),
                    warm.replace("FC HORIZON 361", ""), warm + "FC HORIZON 361\n"):
            with self.assertRaises(ValueError):
                metrics(bad, "far", "kit")
        with self.assertRaises(ValueError):
            metrics(cold.replace("HORIZON 0", "HORIZON 361"), "far", "joint")

    def test_island_reuse_must_exercise_both_paths(self):
        from check_adhoc import retained_chunks
        good = "FC RETAIN 140\n"
        self.assertEqual(retained_chunks(good), 140)
        for bad in ["", good * 2, "FC RETAIN 0", "FC RETAIN 169", "FC RETAIN 72 8"]:
            with self.assertRaises(RuntimeError):
                retained_chunks(bad)

    def test_guest_presentation_timings_use_a_single_clock(self):
        from check_adhoc import initial_presentation
        good = "FC PRESENT 120 1788 1908\n"
        self.assertEqual(initial_presentation(good), (120, 1788, 1908))
        for bad in ["", good * 2, good.replace("1908", "1909"), "FC PRESENT 0 150 150",
                    "FC PRESENT 1 2", "FC PRESENT 1 2 3 4"]:
            with self.assertRaises(RuntimeError):
                initial_presentation(bad)

    def test_initial_load_requires_new_world_updates(self):
        from check_adhoc import check_initial_load
        good = "FC READY 3050 3150 5\nFC ROOM LIVE 3150 133 3 12\n"
        self.assertEqual(check_initial_load(good), (100, 5))
        self.assertEqual(check_initial_load(good.replace("3150", "3188"), enforce_limit=False), (138, 5))
        for bad in ["", good + good, good.replace("3150", "3050"), good.replace(" 5", " 0"),
                    good.replace("3150", "3199"), good.splitlines()[0], good.replace("LIVE 3150", "LIVE 3151")]:
            with self.assertRaises(RuntimeError):
                check_initial_load(bad)

    def test_facility_observations_must_match_at_their_own_tick(self):
        from check_adhoc import validate_flows
        from contextlib import redirect_stdout
        from io import StringIO
        host = [[3001, 133, 4, 12], [3061, 133, 3, 13], [3121, 133, 5, 13]]
        guest = [[3005, 133, 4, 12], [3061, 133, 3, 13], [3131, 133, 5, 13]]
        rows = [host[0], guest[0], host[1], host[2], guest[2]]
        output = "".join("LIVE " + " ".join(map(str, r)) + "\n" for r in rows)
        with patch("check_adhoc.subprocess.check_output", return_value=output), redirect_stdout(StringIO()):
            validate_flows([host, guest])
            for bad in ([3061, 133, 4, 13], [3061, 132, 3, 13], [3061, 133, 3, 12], guest[0]):
                with self.assertRaises(RuntimeError):
                    validate_flows([host, [guest[0], bad, guest[2]]])

    def test_render_diagnostics(self):
        detail = "PV abc DETAIL 100 408 20 25 8 1408 5 6 2 8 4\n"
        draw = "PV abc GE triangle baseline 3 1 1 1 256 0 30 0 300 0 4 500 800 1000\n"
        raw = LOG.replace("PV abc US", draw + detail + "PV abc US")
        r = parse(raw,"abc","build","head",1,"triangle")
        self.assertEqual(r["sum_calls_per_frame"], 5)
        self.assertEqual(r["missed_vblanks"], 4)
        for invalid in ["-1", "7", "1 1"]:
            with self.assertRaises(ValueError):
                parse(raw.replace("6 2 8",f"6 {invalid} 8"),"abc","build","head",1,"triangle")

    def test_vblank_intervals_are_not_presented_as_gpu_time(self):
        from metrics import cadence
        data = dict(frames=60, elapsed_us=1_001_001, vblanks=60,
                    missed_vblanks=0, vblank_us=101_001)
        r = cadence(data)
        self.assertEqual(r["outside_vblank_wait_ms"], 15)
        self.assertAlmostEqual(r["mean_over_budget_ms"], -1.68335, places=4)
        self.assertTrue(r["one_vblank_per_swap"])
        # Same aggregate Hz, one repeated frame and one unsynchronized swap.
        r = cadence(data | {"missed_vblanks": 1})
        self.assertFalse(r["one_vblank_per_swap"])
        self.assertEqual(r["swaps_without_vblank"], 1)
        self.assertFalse(cadence(data | {"vblanks": 120, "missed_vblanks": 60})["one_vblank_per_swap"])
        for bad in ({"vblanks": 61}, {"missed_vblanks": 61}, {"vblank_us": 2_000_000}):
            with self.assertRaises(ValueError):
                cadence(data | bad)

    def test_malformed_metadata(self):
        keys = [b"TITLE", b"CATEGORY", b"BOOTABLE"]
        for extra in (b" EFAWARE", b"TITLE", b""):
            with self.assertRaises(ValueError):
                runner.check_sfo(sfo(keys + [extra]))
        with self.assertRaises(ValueError):
            runner.check_sfo(sfo(keys + [b"APP_VER"])[:-4] + bytes(4))


    def test_tower_requires_both_shafts_storage_and_reference_at_the_actual_tick(self):
        from metrics import check_tower_reference
        raw = ("PV abc START build head\n"
               "PV abc GE walk baseline 4 2 1 1 24 0 32 12 100 4 50 100 20 10\n"
               "PV abc STREAM 7 169 0 0 100 0 0 1\n"
               "PV abc LOD 512 6 100 1 0 361\n"
               "PV abc PLAYER 3191 25 84 29 0 0\n"
               "PV abc TOWER 239 3191 7 7 14 4 185 133 4 0 0 10358 1234 6 6 3 5 1 9489\n"
               "PV abc US" + " 33367" * 120 + "\n"
               "PV abc END 120 4004040 2000 1500 222 111 90 1 0 -1\n")

        def measure(log):
            return parse(log, "abc", "build", "head", 4, "walk", view="tower")

        ref = "\n".join(f"TOWER {dt} {2952+dt} " + ("6 6" if dt == 0 else "7 7")
                        + " 14 4 185 133 4 0 0 10358 1234" for dt in range(301))
        row = measure(raw)
        check_tower_reference(row, ref)
        def recall(n):
            log = raw.replace("169 0 0", "208 0 0").replace("PV abc US", f"PV abc RECALL {n}\nPV abc US")
            return parse(log, "abc", "build", "head", 4, "walk", view="tower", renderer="sky-cycle")

        def channel(values):
            log = raw.replace("169 0 0", "208 0 0").replace(
                "PV abc US", f"PV abc RECALL 19\nPV abc SHALLOWS {values}\nPV abc US")
            return parse(log, "abc", "build", "head", 4, "walk",
                         view="tower-water", renderer="sky-shallows")

        self.assertEqual(channel("4 36 18 8192 0")["water_vertices"], 18)
        for bad in ("8 36 18 8192 0", "4 36 0 8192 0", "4 0 18 8192 0",
                    "4 36 18 8192 1", "4 36 17 8192 0", "4 36 18 64 0",
                    "4 36 18 262145 0", "4 36 18 8192"):
            with self.assertRaises(ValueError):
                channel(bad)

        def cutters(values, published=59, reuse=None, renderer=None):
            log = raw.replace("169 0 0", f"{169+published} 0 0").replace("PV abc US", f"PV abc CUTTERS {values}\nPV abc US")
            if reuse is not None:
                log = log.replace("PV abc US", f"PV abc RECALL {reuse}\nPV abc US")
            renderer = renderer or ("sky-fair" if reuse is None else "sky-bank")
            return parse(log, "abc", "build", "head", 4, "walk", view="tower-lines", renderer=renderer)

        counts = "13 6 12 14 6 12 13 7 13"
        self.assertEqual(cutters(counts)["cutter_2_switches"], 13)
        self.assertEqual(cutters(counts, reuse=18)["mesh_recalled"], 18)
        multiple = "27 27 53 28 28 55 29 29 57"
        for mode in ("sky-batch", "sky-rims", "sky-initial"):
            self.assertEqual(cutters(multiple, 168, 165, mode)["mesh_recalled"], 165)
            with self.assertRaises(ValueError):
                cutters(multiple, 168, 169, mode)
        with self.assertRaises(ValueError):
            cutters(multiple, 168, 165, "sky-bank")
        for invalid in (0, -1, 60):
            with self.assertRaises(ValueError):
                cutters(counts, reuse=invalid)
        self.assertEqual(cutters("20 0 0 20 19 38 0 0 0")["cutter_2_stone"], 0)
        for bad in ("0", counts + " 1", counts.replace("7 13", "7 15"), counts.replace("6 12", "6 0"),
                    "20 0 1 20 19 38 0 0 0", "20 0 0 20 19 38 -1 1 0"):
            with self.assertRaises(ValueError):
                cutters(bad)
        with self.assertRaises(ValueError):
            cutters(counts, 60)

        def approach(log):
            return parse(log, "abc", "build", "head", 4, "walk", view="tower-pass")

        with self.assertRaises(ValueError):
            approach(raw)
        self.assertEqual(approach(raw.replace("25 84 29", "17 60 17"))["player_y"], 60)
        self.assertEqual(recall(37)["mesh_recalled"], 37)
        for n in (-1, 0, 40):
            with self.assertRaises(ValueError):
                recall(n)
        from record import tower_movie
        movie = raw.replace("239 3191", "240 3192")
        self.assertEqual(tower_movie(movie, "abc", ref)["ticks"], 3192)
        for log in [raw, movie + movie, movie.replace("3 5 1", "2 5 1"),
                    movie.replace("PV abc", "PV old"), movie.replace("1234", "9999")]:
            with self.assertRaises(ValueError):
                tower_movie(log, "abc", ref)
        for old, new in [("239 3191", "239 3192"), ("7 7 14", "6 7 14"), ("7 7 14", "7 6 14"),
                         ("3 5 1", "1 5 1"), ("3 5 1", "3 5 0"), ("4 0 0 10358", "4 0 1 10358")]:
            with self.assertRaises(ValueError):
                measure(raw.replace(old, new))
        for bad in [ref.replace("1234", "9999"), ref.replace("2952 6 6", "2952 6 5"),
                    ref.split("\n", 1)[1], ref.replace("TOWER 239 ", "TOWER 238 ")]:
            with self.assertRaises(ValueError):
                check_tower_reference(row, bad)

    def test_tower_batch_counts_distinct_chunks_but_never_one_twice_in_a_frame(self):
        from metrics import cutter_metrics
        counts = [10, 10, 19] * 3
        self.assertEqual(cutter_metrics(counts, 20, 60, batch=True)["cutter_2_stone"], 10)
        with self.assertRaises(ValueError):
            cutter_metrics(counts, 20, 60)
        with self.assertRaises(ValueError):
            cutter_metrics([11, 10, 19, 9, 10, 18, 10, 10, 19], 20, 60, batch=True)

    def test_tower_lines_check_visible_rock_and_ignore_alpha_and_padding(self):
        from record import cutter_images
        counts = {f"cutter_{i}_switches": i for i in range(3)}
        a = bytearray(512 * 272 * 4)
        b = a.copy()
        b[4*(512*140+100)+3] = 255
        b[4*(512*140+500)] = 255
        b[4*(512*140+230)+1] = 8
        b[4*(512*140+370)+2] = 16
        c = b.copy()
        c[4*(512*140+370)+2] = 0
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "frames.rgba"
            path.write_bytes(a+b+c)
            self.assertEqual(cutter_images(path, counts, 3), [0, 1, 2])
            for n in (2, 4):
                with self.assertRaises(ValueError):
                    cutter_images(path, counts, n)
            for value in (16, 17):
                c[4*(512*140+370)+2] = value
                path.write_bytes(a+b+c)
                with self.assertRaises(ValueError):
                    cutter_images(path, counts, 3)

    def test_unload_lag_uses_world_time_and_includes_the_last_frame(self):
        from record import unload_lag, unload_rock, unload_frames
        full = bytearray(512 * 272 * 4)
        empty = full.copy()
        for frame, green, shadow, rock in [(full, 74, 56, 12), (empty, 105, 85, 0)]:
            for y in range(86, 89):
                for x in range(183, 193):
                    i = 4*(512*y+x)
                    frame[i:i+4] = bytes((98, green, 110, x))
            for y in range(199, 204):
                for x in range(167, 175):
                    frame[4*(512*y+x)+1] = shadow
            self.assertEqual(unload_rock(frame), rock)
        for frame in (full[:-4], bytes(len(full)), full[:512*100*4]+empty[512*100*4:]):
            with self.assertRaises(ValueError):
                unload_rock(frame)
        expected = [12, 0, 0, 0, 12]
        self.assertEqual(unload_lag(expected, expected)["stale_frames"], 0)
        self.assertEqual(unload_lag(expected, [12, 12, 12, 0, 0]),
                         dict(rock_changes=2, stale_frames=3, longest_stale_frames=2, final_image_matches=False))
        with self.assertRaises(ValueError):
            unload_lag(expected, [0]*5)
        with self.assertRaises(ValueError):
            unload_frames(Path("unused"), "BASALT 4 12")

    def test_full_bin_requires_a_conserved_stack_and_two_jammed_lines(self):
        from metrics import unload_metrics
        counts = [999, 999, 1, 14, 0, 999, 1]
        self.assertEqual(unload_metrics(counts, 3013)["middle_bin"], 14)
        self.assertEqual(unload_metrics(counts, 3014)["bag_basalt"], 999)
        for i in range(len(counts)):
            changed = counts.copy()
            changed[i] = -1
            with self.assertRaises(ValueError):
                unload_metrics(changed, 3013)
        for n in (3000, 3012, 3015):
            with self.assertRaises(ValueError):
                unload_metrics(counts, n)

    def test_deck_view_requires_both_stages_and_one_natural_drop(self):
        from metrics import tower_metrics
        data = [239, 779, 1, 0, 1, 0, 0, 80, 0, 0, 0, 8312, 1234, 0, 0, 3, 1, 1, 10101]
        self.assertEqual(tower_metrics(data, view="tower-deck")["plume"], 1)
        with self.assertRaises(ValueError):
            tower_metrics(data)
        for index, wrong in [(1, 780), (2, 0), (3, 1), (4, 2), (8, 1), (9, 1), (10, 1),
                             (13, 1), (14, 1), (15, 1), (15, 2), (16, 0), (17, 0), (18, 0)]:
            bad = data.copy()
            bad[index] = wrong
            with self.assertRaises(ValueError):
                tower_metrics(bad, view="tower-deck")

    def test_channel_requires_current_tick_pose_and_ram_restore(self):
        from metrics import check_trial_reference
        log = ("PV abc START build head\n"
               "PV abc GE walk baseline 4 2 1 1 24 24000 32 12 100 4 50 100 20 10\n"
               "PV abc STREAM 7 182 0 0 100 0 0 1\n"
               "PV abc LOD 512 6 100 1 0 361\n"
               "PV abc PLAYER 328 19 81 8 0 0\n"
               "PV abc CURRENT 238 1078204385 1234 993 20 100 0 0 1 400\n"
               "PV abc US" + " 33366" * 120 + "\n"
               "PV abc END 120 4003920 2000 1500 222 111 55 1 0 -1\n")
        def measure(raw):
            return parse(raw, "abc", "build", "head", 4, "walk", view="current")
        row = measure(log)
        isolated = log.replace("PV abc US", "PV abc ISOLATED horizon\n"
                               "PV abc DETAIL 650 2600 150 120 120 0 0 0 0 240 120\nPV abc US")
        for mode in ("both", "detail"):
            with self.assertRaises(ValueError):
                parse(isolated, "abc", "build", "head", 4, "walk", view="current", terrain_pass=mode)
        with self.assertRaises(ValueError):
            parse(log, "abc", "build", "head", 4, "walk", view="current", terrain_pass="detail")
        self.assertEqual(parse(isolated, "abc", "build", "head", 4, "walk", view="current",
                               terrain_pass="horizon")["isolated_pass"], "horizon")
        ref = "CURRENT 0 90 14 81 8 1097334784 1234 800\n" + "".join(
            f"CURRENT {i} {i+90} 19 81 8 1078204385 1234 993\n" for i in range(1, 241))
        check_trial_reference(row, ref)
        bend = log.replace("19 81 8", "17 81 16")
        turns = ref.replace("14 81 8", "14 83 14").replace("19 81 8", "17 81 16")
        actual = parse(bend, "abc", "build", "head", 4, "walk", view="bend")
        check_trial_reference(actual, turns)
        with self.assertRaises(ValueError):
            check_trial_reference(actual, ref)
        with self.assertRaises(ValueError):
            parse(log, "abc", "build", "head", 4, "walk", view="bend")
        compared = parse(bend, "abc", "build", "head", 4, "walk", view="bend", renderer="window")
        check_trial_reference(compared, turns)
        with self.assertRaises(ValueError):
            parse(bend, "abc", "build", "head", 4, "walk", view="bend", renderer="sky-cycle")
        from record import current_movie
        movie = log.replace("328 19", "330 19").replace("CURRENT 238", "CURRENT 240")
        self.assertEqual(current_movie(movie, "abc", ref)["drift_ticks"], 240)
        for invalid in (log, movie.replace("993", "990"), movie.replace("330 19", "330 18"), movie+movie):
            with self.assertRaises(ValueError):
                current_movie(invalid, "abc", ref)
        for bad in (ref[50:], ref.replace("14 81", "15 81"), ref.replace("993", "996"),
                    ref.replace("4385", "4384"), ref.replace("238 328", "239 328")):
            with self.assertRaises(ValueError):
                check_trial_reference(row, bad)
        for old, new in [("238", "237"), ("19 81", "18 81"), ("1 400", "0 400"),
                         ("20 100", "19 100"), ("0 0 1 400", "0 1 1 400"), ("CURRENT", "TOWER")]:
            with self.assertRaises(ValueError):
                measure(log.replace(old, new))

    def test_farm_harvest_requires_replant_and_delivery(self):
        from metrics import farm_metrics
        tower = dict(upper_start=6, lower_start=6, grain=5, tower_ticks=238, tower_end=3280)
        for stages in (26, 27):
            self.assertEqual(farm_metrics((stages, 7, 1, 5), tower)["grain_delivered"], 5)
        for bad in ((27, 6, 1, 5), (27, 7, 0, 5), (27, 7, 1, 4), (11, 7, 1, 5), (27, 7, 1)):
            with self.assertRaises(ValueError):
                farm_metrics(bad, tower)
        for key in tower:
            with self.assertRaises(ValueError):
                farm_metrics((27, 7, 1, 5), {**tower, key: tower[key]+1})

    def test_tower_cannot_repeat_or_change_load_on_psp(self):
        for view in ("tower", "tower-pass", "tower-lines", "tower-unload", "tower-water", "tower-deck", "tower-farm", "current", "bend"):
            self.check_tower_args(view)
        self.check_tower_args("tower-deck", window=True)
        self.check_tower_args("tower-farm", cycle=True)
        self.check_tower_args("tower-lines", rims=True)

    def test_tower_rims_require_the_verified_geometry_and_writeback(self):
        sample = dict(frames=234, ticks=3191, generated=286, mesh_recalled=111,
                      center_misses=0, rejected=0, sum_pending=6, sum_fallback=0,
                      tower_crc32=2303835185, faces=20798, vertices=83192,
                      draw_calls=554, display_list_bytes=38608, sum_faces=4865906,
                      sum_vertices=19463624, sum_calls=129636, writeback_bytes=1868832)
        runner.check_rim_batch(sample)
        for key in sample:
            with self.assertRaises(ValueError):
                runner.check_rim_batch({**sample, key: sample[key]+1})
            with self.assertRaises(ValueError):
                runner.check_rim_batch({k: v for k, v in sample.items() if k != key})

    def test_farm_reuse_matches_full_ppsspp_reference(self):
        sample = dict(frames=236, ticks=3281, generated=209, mesh_recalled=35,
                      center_misses=0, rejected=0, sum_pending=1, sum_fallback=0,
                      farm_stages=27, grain_delivered=5, tower_crc32=1171080038,
                      faces=17862, vertices=71448, draw_calls=457, display_list_bytes=39304,
                      sum_faces=4215792, sum_vertices=16863168, sum_calls=107972)
        runner.check_farm_cycle(sample)
        for key in sample:
            with self.assertRaises(ValueError):
                runner.check_farm_cycle({**sample, key: sample[key]+1})
            with self.assertRaises(ValueError):
                runner.check_farm_cycle({k: v for k, v in sample.items() if k != key})

    def test_night_deck_geometry_must_match_before_launch(self):
        sample = dict(frames=240, ticks=779, generated=169, rejected=0, center_misses=0,
                      peak_fallback=0, sum_pending=0, sum_fallback=0, tower_crc32=2798469470,
                      faces=11258, vertices=45032, draw_calls=254, display_list_bytes=18796,
                      sum_faces=2701920, sum_vertices=10808400, sum_calls=60960)
        runner.check_deck_window(sample)
        for key in sample:
            with self.assertRaises(ValueError):
                runner.check_deck_window({**sample, key: sample[key] + 1})
            with self.assertRaises(ValueError):
                runner.check_deck_window({k: v for k, v in sample.items() if k != key})

    def check_tower_args(self, view, window=False, cycle=False, rims=False):
        from contextlib import redirect_stderr
        from io import StringIO
        argv = ["run_benchmark.py", "--target", "psp", "--scenario", "walk", "--view", view,
                "--duration", "4", "--partition-mib", "55"]
        if view == "tower-lines":
            argv += ["--renderer", "sky-rims" if rims else "sky-fair"]
        if view == "tower-water":
            argv += ["--renderer", "sky-shallows"]
        if window:
            argv += ["--renderer", "window"]
        if cycle:
            argv += ["--renderer", "sky-cycle"]
        changes = [["--repeat", "2"], ["--capture"], ["--seed", "8"], ["--duration", "10"],
                   ["--partition-mib", "24"], ["--terrain", "quality"], ["--scenario", "build"],
                   ["--terrain-pass", "detail"], ["--terrain-pass", "horizon"], ["--budget-ms", "4"]]
        changes += [["--timeline"], ["--timeline", "--budget-ms", "4"]]
        if view == "tower-farm":
            from metrics import FARM_RENDERERS
            changes += [["--renderer", r] for r in FARM_RENDERERS if r not in ("stable", "sky-cycle")]
        if view == "bend":
            for renderer in ("masks", "slices", "adaptive", "adaptive-15"):
                changes += [["--renderer", renderer], ["--renderer", renderer, "--timeline"]]
        if view != "tower-deck":
            changes.append(["--renderer", "window"])
        if rims:
            changes += [["--view", "tower"], ["--view", "full"], ["--view", "tower-unload"]]
        if window:
            changes += [["--view", "current"], ["--view", "full"], ["--view", "tower"]]
        for flags in changes:
            with patch.object(sys, "argv", argv + flags), patch.object(runner, "run_one") as run:
                with self.assertRaises(SystemExit) as err, redirect_stderr(StringIO()):
                    runner.main()
                self.assertEqual(err.exception.code, 2)
                run.assert_not_called()

    def test_archive_requires_seeded_edits_and_verified_save(self):
        raw = ("PV abc START build head\n"
               "PV abc GE build baseline 4 2 1 1 24 24000 32 12 100 4 50 100 20 10\n"
               "PV abc STREAM 7 169 0 0 100 0 0 1\n"
               "PV abc LOD 512 6 100 1 0 361\n"
               "PV abc PLAYER 60 1 12 1 0 0\n"
               "PV abc EDIT 4 65026 4 300\n"
               "PV abc ARCHIVE 65024\n"
               "PV abc RAM 650332 1000 1 1 0\n"
               "PV abc US" + " 16683" * 60 + "\n"
               "PV abc END 60 1000980 2000 1500 222 111 55 1 0 -1\n")

        def measure(log, view="archive"):
            return parse(log, "abc", "build", "head", 1, "build", view=view, renderer="ranges")

        self.assertEqual(measure(raw)["initial_changes"], 65024)
        workshop = raw.replace("ARCHIVE 65024", "WORKSHOP 640").replace("65026", "642").replace("650332", "6492")
        row = parse(workshop, "abc", "build", "head", 1, "build", view="workshop", renderer="lamps")
        self.assertEqual((row["initial_changes"], row["changes"]), (640, 642))
        relamp = workshop.replace("WORKSHOP", "RELAMP").replace("642", "640").replace("6492", "6472")
        self.assertEqual(measure(relamp, "relamp")["edits"], 4)
        for invalid in (relamp.replace("EDIT 4", "EDIT 2"),
                        relamp.replace("4 640", "4 641").replace("6472", "6482")):
            with self.assertRaises(ValueError):
                measure(invalid, "relamp")
        for invalid in (raw, workshop.replace("640", "639"), workshop.replace("642", "650"), workshop.replace("6492", "6500")):
            with self.assertRaises(ValueError):
                parse(invalid, "abc", "build", "head", 1, "build", view="workshop", renderer="lamps")

        for old, new in [("PV abc ARCHIVE 65024\n", ""), ("65024", "65023"),
                         ("EDIT 4", "EDIT 1"), ("650332", "650312"), ("1000 1", "1000 0")]:
            with self.subTest(old=old), self.assertRaises(ValueError):
                measure(raw.replace(old, new))
        with self.assertRaises(ValueError):
            measure(raw, "full")

    def test_guard_cost_is_not_lost_or_double_counted(self):
        raw = ("PV abc START build head\n"
               "PV abc GE walk baseline 4 2 1 1 24 24000 32 12 100 4 50 100 20 10\n"
               "PV abc STREAM 7 169 0 0 100 0 0 1\n"
               "PV abc LOD 512 6 100 1 0 361\n"
               "PV abc GUARD 10 4 3\n"
               "PV abc PLAYER 60 1 12 1 0 0\n"
               "PV abc PARTS 2 4 6 8 70\n"
               "PV abc US" + " 16683" * 60 + "\n"
               "PV abc END 60 1000980 2000 1500 222 111 55 1 0 -1\n")

        def guard(log):
            return parse(log, "abc", "build", "head", 1, "walk", renderer="guard")

        row = guard(raw)
        self.assertEqual((row["lod_us"], row["total_lod_us"]), (8, 18))
        self.assertEqual((row["guard_prepared"], row["guard_used"]), (4, 3))
        for a, b in [("10 4 3", "10 4 5"), ("10 4 3", "10 61 3"),
                     ("10 4 3", "11 4 3"), ("10 4 3", "-1 4 3"),
                     ("PV abc GUARD 10 4 3\n", ""), ("PV abc PARTS 2 4 6 8 70\n", "")]:
            with self.subTest(change=a, value=b), self.assertRaises(ValueError):
                guard(raw.replace(a, b))

    def test_translation_updates_remain_logical_matrix_changes(self):
        raw = ("PV abc START build head\n"
               "PV abc GE walk baseline 4 2 1 1 24 24000 32 12 100 4 50 100 20 10\n"
               "PV abc STREAM 7 169 0 0 100 0 0 1\n"
               "PV abc LOD 512 6 100 1 0 361\n"
               "PV abc PLAYER 60 1 12 1 0 0\n"
               "PV abc OFFSETS 300\n"
               "PV abc DETAIL 100 408 20 500 8 1408 5 6 2 60 0\n"
               "PV abc US" + " 16683" * 60 + "\n"
               "PV abc END 60 1000980 2000 1500 222 111 55 1 0 -1\n")
        def read(log):
            return parse(log, "abc", "build", "head", 1, "walk", renderer="offsets")
        row=read(raw)
        self.assertEqual((row["matrix_sets"],row["partial_matrix_sets"],row["saved_matrix_bytes"]),
                         (500,300,10800))
        for bad in ["OFFSETS -1", "OFFSETS 501", "OFFSETS 4 5", "MISSING 0"]:
            with self.assertRaises(ValueError):
                read(raw.replace("OFFSETS 300",bad))

    def test_vertex_type_reuse_checks_pass_count_and_independent_clip_draw(self):
        raw = ("PV abc START build head\n"
               "PV abc GE walk baseline 4 2 1 1 24 24000 32 12 100 4 50 100 20 10\n"
               "PV abc STREAM 7 169 0 0 100 0 0 1\n"
               "PV abc LOD 512 6 100 1 0 361\n"
               "PV abc PLAYER 60 1 12 1 0 0\n"
               "PV abc FORMATS 120 300\n"
               "PV abc DETAIL 1000 4008 425 500 8 1408 5 6 2 60 0\n"
               "PV abc US" + " 16683" * 60 + "\n"
               "PV abc END 60 1000980 2000 1500 222 111 55 1 0 -1\n")

        def read(log, view="full"):
            return parse(log, "abc", "build", "head", 1, "walk", view=view, renderer="formats")

        row = read(raw)
        self.assertEqual((row["terrain_format_sets"], row["reused_formats"], row["saved_format_bytes"]),
                         (120, 300, 1200))
        for bad in ("FORMATS 121 300", "FORMATS 120 -1", "FORMATS 0 420", "FORMATS 120 306",
                    "FORMATS 120 244", "FORMATS 120", "MISSING 0 0"):
            with self.assertRaises(ValueError):
                read(raw.replace("FORMATS 120 300", bad))
        with self.assertRaises(ValueError):
            read(raw, "nearonly")
        with self.assertRaises(ValueError):
            read(raw.replace("120 300", "60 360"), "faronly")

    def test_streaming_replay_has_exact_fence_and_tick_counts(self):
        raw = ("PV abc START build head\n"
               "PV abc GE walk baseline 4 2 1 1 24 42000 32 12 100 4 50 100 20 10\n"
               "PV abc STREAM 7 169 0 0 100 0 0 1\n"
               "PV abc LOD 512 6 100 1 0 361\n"
               "PV abc PLAYER 60 1 12 1 0 0\n"
               "PV abc REPLAY ahead 4000 59\n"
               "PV abc US" + " 16683" * 60 + "\n"
               "PV abc END 60 1000980 2000 1500 222 111 55 1 0 -1\n")

        def replay(log):
            return parse(log, "abc", "build", "head", 1, "walk", renderer="ahead")

        self.assertEqual(replay(raw)["ahead_frames"], 59)
        for a, b in [("4000 59", "4000 60"), ("4000 59", "0 59"),
                     ("PLAYER 60", "PLAYER 61"), ("42000", "131073"),
                     ("REPLAY ahead", "REPLAY staged")]:
            with self.subTest(change=b), self.assertRaises(ValueError):
                replay(raw.replace(a, b))

    def test_frame_trace_requires_supported_emulator_route(self):
        from contextlib import redirect_stderr
        from io import StringIO
        for target, scenario, mode, renderer in [
            ("psp", "glide", "turn", "stable"),
            ("ppsspp", "walk", "baseline", "stable"),
            ("ppsspp", "glide", "high", "ahead"),
            ("ppsspp", "glide", "high", "postwait"),
            ("ppsspp", "glide", "high", "adaptive-15"),
        ]:
            argv = ["run_benchmark.py", "--target", target, "--scenario", scenario,
                    "--mode", mode, "--renderer", renderer, "--timeline"]
            with patch.object(sys, "argv", argv), patch.object(runner, "run_one") as run:
                with self.assertRaises(SystemExit) as err, redirect_stderr(StringIO()):
                    runner.main()
                self.assertEqual(err.exception.code, 2)
                run.assert_not_called()

    def test_bend_budget_requires_the_ppsspp_trace(self):
        from contextlib import redirect_stderr
        from io import StringIO
        for view, flags in [("bend", []), ("current", ["--timeline"]), ("tower-deck", ["--timeline"])]:
            argv = ["run_benchmark.py", "--target", "ppsspp", "--scenario", "walk", "--view", view,
                    "--duration", "4", "--budget-ms", "4", *flags]
            with patch.object(sys, "argv", argv), patch.object(runner, "run_one") as run:
                with self.assertRaises(SystemExit) as err, redirect_stderr(StringIO()):
                    runner.main()
                self.assertEqual(err.exception.code, 2)
                run.assert_not_called()

    def test_seam_renderers_cover_each_experimental_cargo_feature(self):
        import tomllib
        app = tomllib.loads((runner.ROOT / "app/Cargo.toml").read_text())
        modes = {key for key in app["features"] if key.startswith("splice") or key in ("fringe", "footprint")}
        self.assertCountEqual(modes, runner.SEAM_MODES)
        self.assertIn("splice-lattice", runner.SEAM_TRACES)
        self.assertIn("splice-shade", runner.SEAM_TRACES)
        self.assertIn("splice-queue", runner.SEAM_TRACES)
        self.assertIn("splice-prepare", runner.SEAM_TRACES)
        self.assertIn("splice-columns", runner.SEAM_TRACES)
        self.assertIn("splice-lead", runner.SEAM_TRACES)
        self.assertIn("splice-strips", runner.SEAM_TRACES)
        self.assertIn("splice-lead-strips", runner.SEAM_TRACES)
        for mode in ("splice-cross", "splice-fused", "splice-crest", "splice-arrival",
                     "splice-next", "splice-arrival-crest", "splice-next-crest", "splice-perimeter", "splice-neighbors", "splice-corners", "splice-slopes", "splice-slide", "splice-prefix", "splice-early", "splice-xz", "splice-quads"):
            self.assertIn(mode, runner.SEAM_TRACES)

    def test_replays_are_rejected_before_device_access(self):
        from contextlib import redirect_stderr
        from io import StringIO
        for mode in ("paced", "staged", "ahead", "ranges", "crop", "window", *runner.SEAM_MODES, "aged", "aged-ring", "carry", "postwait", "postwait30"):
            argv = ["run_benchmark.py", "--target", "psp", "--scenario", "glide",
                    "--mode", "high", "--renderer", mode]
            with patch.object(sys, "argv", argv), patch.object(runner, "run_one") as run:
                with self.assertRaises(SystemExit) as err, redirect_stderr(StringIO()):
                    runner.main()
                self.assertEqual(err.exception.code, 2)
                run.assert_not_called()

    def test_tower_renderers_do_not_select_an_unrelated_trial(self):
        from contextlib import redirect_stderr
        from io import StringIO
        for renderer in runner.TOWER_TRIALS:
            argv = ["run_benchmark.py", "--target", "psp", "--scenario", "walk", "--renderer", renderer]
            with patch.object(sys, "argv", argv), patch.object(runner, "run_one") as run:
                with self.assertRaises(SystemExit) as err, redirect_stderr(StringIO()):
                    runner.main()
                self.assertEqual(err.exception.code, 2)
                run.assert_not_called()

    def test_archive_requires_an_emulated_build(self):
        from contextlib import redirect_stderr
        from io import StringIO
        for target, scene in [("psp", "build"), ("ppsspp", "walk")]:
            argv = ["run_benchmark.py", "--target", target, "--scenario", scene, "--view", "archive"]
            with patch.object(sys, "argv", argv), patch.object(runner, "run_one") as run:
                with self.assertRaises(SystemExit) as err, redirect_stderr(StringIO()):
                    runner.main()
                self.assertEqual(err.exception.code, 2)
                run.assert_not_called()

    def test_workshop_and_lamp_cache_are_confined_to_ppsspp_builds(self):
        from contextlib import redirect_stderr
        from io import StringIO
        for target, scene, view, renderer in [("psp", "build", "workshop", "stable"),
                ("psp", "build", "workshop", "retain"), ("psp", "build", "workshop", "stride"),
                ("psp", "build", "workshop", "late"), ("psp", "build", "workshop", "relight"),
                ("psp", "build", "relamp", "relight"), ("ppsspp", "walk", "relamp", "stable"),
                ("psp", "build", "workshop", "strata"), ("psp", "build", "workshop", "lamps"), ("ppsspp", "walk", "workshop", "lamps"),
                ("ppsspp", "build", "full", "lamps"), ("ppsspp", "build", "workshop", "words")]:
            argv = ["run_benchmark.py", "--target", target, "--scenario", scene,
                    "--view", view, "--renderer", renderer]
            with patch.object(sys, "argv", argv), patch.object(runner, "run_one") as run:
                with self.assertRaises(SystemExit) as err, redirect_stderr(StringIO()):
                    runner.main()
                self.assertEqual(err.exception.code, 2)
                run.assert_not_called()

    def test_statistics(self):
        row = parse(LOG, "abc", "build", "head", 1)
        self.assertEqual(row["fps"], 4)
        self.assertEqual(row["low_1pct_fps"], 2.5)
        self.assertEqual(row["median_ms"], 250)
        self.assertEqual(row["p95_ms"], 400)
        self.assertIsNone(row["temperature_c"])

    def test_reject_stale_truncated_or_inconsistent_logs(self):
        for log in (LOG.replace("abc", "previous"), LOG.replace("build", "stale"),
                    LOG.replace("head", "other"), LOG.replace("200000 ", ""),
                    LOG.replace("1000000", "1000001"), LOG[:-6], LOG + LOG):
            with self.subTest(log=log), self.assertRaises(ValueError):
                parse(log, "abc", "build", "head", 1)

    def test_power_interlocks(self):
        power = dict(externalPower=True, batteryPercent=40, batteryCelsius=None)
        check_power(power, [])
        for change in ({"externalPower": False}, {"batteryPercent": 9}, {"batteryCelsius": 46}):
            with self.assertRaises(RuntimeError):
                check_power(power | change, [])
        with self.assertRaises(RuntimeError):
            check_power(power, [42, 41])

    def test_reject_mismatched_pbp(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            prx = b"\x7fELF\x01\x01" + bytes(10) + b"\xa0\xff\x08\0" + bytes(64)
            meta = sfo([b"TITLE", b"CATEGORY", b"BOOTABLE"])
            pos = 40 + len(meta)
            pbp = b"\0PBP" + bytes(4) + struct.pack("<8I", 40, *([pos]*6), pos + len(prx)) + meta + prx
            (folder / "pvhello.prx").write_bytes(prx)
            (folder / "EBOOT.PBP").write_bytes(pbp)
            self.assertEqual(runner.verify(folder), prx)
            with self.assertRaisesRegex(ValueError, "local path"):
                (folder / "EBOOT.PBP").write_bytes(pbp + bytes(runner.ROOT) + b"/sensitive")
                runner.verify(folder)
            (folder / "EBOOT.PBP").write_bytes(pbp[:-1] + b"x")
            with self.assertRaises(ValueError):
                runner.verify(folder)

    def test_health_observation_does_not_list_modules_or_retry(self):
        from status import observe
        from unittest.mock import Mock
        link = Mock()
        link.call.return_value = {}
        self.assertEqual([name for name, _ in observe(link)], ["device_info", "memory_info", "get_exceptions"])
        self.assertEqual([c.args[0] for c in link.call.call_args_list],
                         ["psp_device_info", "psp_memory_info", "psp_get_exceptions"])
        link.reset_mock()
        link.call.side_effect = TimeoutError
        with self.assertRaises(TimeoutError):
            list(observe(link))
        link.call.assert_called_once_with("psp_device_info")

    def test_shutdown_observes_memory_before_module_table(self):
        # An END can arrive while the PRX still has a resident allocation.
        for malformed in (False, True):
            with self.subTest(malformed=malformed), tempfile.TemporaryDirectory() as tmp, \
                    patch.object(runner, "LOCAL", Path(tmp)), \
                    patch.object(runner, "mode", return_value=["psplink"]), \
                    patch.object(runner, "sleep"), patch.object(runner, "Link") as client:
                calls = []
                readings = iter(((90, 80), (70, 60), (90, 74), (90, 80)))

                def call(name, **kwargs):
                    calls.append(name)
                    if name == "psp_memory_info":
                        free, largest = next(readings)
                        return dict(sizeBytes=100, totalFreeBytes=free, maxFreeBlockBytes=largest)
                    if name == "psp_list_modules" and "psp_launch" in calls:
                        self.assertEqual(calls.count("psp_memory_info"), 4)
                        if malformed:
                            raise RuntimeError("module protocol error")
                    return dict(version="v4", firmware="test", modelId=4, batteryPercent=50,
                                batteryMillivolts=3800, externalPower=True, charging=False, batteryCelsius=None,
                                modules=[], partial=False, exceptions=[], nextCursor="old",
                                uid=7, matched=True, droppedBytes=0,
                                text="PV abc START\nPV abc END 1 2000000\n")

                client.return_value.__enter__.return_value.call.side_effect = call
                row = dict(run_id="abc", capture=False, duration_s=2)
                if malformed:
                    with self.assertRaisesRegex(RuntimeError, "module protocol error"):
                        runner.device(row, Path(tmp), b"test", [])
                else:
                    runner.device(row, Path(tmp), b"test", [])
                    self.assertEqual(row["battery_after"], 50)
                    self.assertEqual(calls.count("psp_get_exceptions"), 2)
                self.assertEqual(calls.count("psp_list_modules"), 2)
                self.assertEqual(calls.count("psp_launch"), 1)
                self.assertNotIn("psp_reset", calls)

    def test_launch_timeout_is_never_retried(self):
        with tempfile.TemporaryDirectory() as tmp, patch.object(runner, "LOCAL", Path(tmp)), \
                patch.object(runner, "mode", return_value=["psplink"]), \
                patch.object(runner, "Link") as client:
            calls = []

            def call(name, **kwargs):
                calls.append(name)
                if name == "psp_launch":
                    raise TimeoutError
                return dict(version="v4.0.1", firmware="6.6.1", modelId=4, batteryPercent=50,
                            batteryMillivolts=3800, externalPower=True, modules=[], partial=False,
                            exceptions=[], sizeBytes=3, totalFreeBytes=2, maxFreeBlockBytes=1,
                            nextCursor="old")

            client.return_value.__enter__.return_value.call.side_effect = call
            with self.assertRaises(TimeoutError):
                runner.device({"run_id": "abc"}, Path(tmp), b"test", [])
            self.assertEqual(calls.count("psp_launch"), 1)
            self.assertNotIn("psp_reset", calls)


class PlayLinkTest(unittest.TestCase):
    def test_exit_or_failure_never_relaunches(self):
        from play_link import play
        from unittest.mock import Mock
        for stage in ["timeout", "power", "exit"]:
            with self.subTest(stage=stage):
                link = Mock()
                calls = []

                def call(name, **args):
                    calls.append(name)
                    if name == "psp_launch":
                        self.assertEqual(args["id"], "demo")
                        if stage == "timeout":
                            raise TimeoutError
                    return dict(externalPower=True, batteryPercent=50, uid=1, nextCursor=0,
                                text="FC LINK READY\nFC " + ("POWER STOP" if stage=="power" else "EXIT") + "\n",
                                droppedBytes=0, sizeBytes=24<<20, totalFreeBytes=19<<20, maxFreeBlockBytes=17<<20,
                                modules=[], exceptions=[], partial=False)
                link.call.side_effect = call
                row = {}
                if stage == "exit":
                    play(link, None, row)
                    self.assertEqual(row["phase"], "complete")
                else:
                    with self.assertRaises((TimeoutError, RuntimeError)):
                        play(link, None, row)
                self.assertEqual(calls.count("psp_launch"), 1)
                self.assertNotIn("psp_reset", calls)


class PreflightTest(unittest.TestCase):
    def test_memory_interlocks(self):
        from metrics import memory_snapshot
        info = dict(sizeBytes=55 << 20, totalFreeBytes=53 << 20, maxFreeBlockBytes=51 << 20)
        self.assertEqual(memory_snapshot(info, 55 << 20)[2], 51 << 20)
        for changed in (dict(maxFreeBlockBytes=0), dict(maxFreeBlockBytes=54 << 20),
                        dict(totalFreeBytes=56 << 20), dict(sizeBytes=None)):
            with self.assertRaises(RuntimeError):
                memory_snapshot(info | changed)
        with self.assertRaises(RuntimeError):
            memory_snapshot(info, 24 << 20)

    def test_unreliable_power(self):
        power = dict(externalPower=True, batteryPercent=12, batteryCelsius=None)
        for change in (dict(batteryPercent=101), dict(batteryPresent=False),
                       dict(batteryCelsius=-1), dict(batteryCelsius=45), dict(externalPower=None)):
            with self.assertRaises(RuntimeError):
                check_power(power | change, [])

    def test_preflight_only_reads(self):
        from preflight import observe
        from unittest.mock import Mock
        link = Mock()
        link.call.side_effect = lambda name: {
            "psp_list_modules": dict(partial=False, modules=[]),
            "psp_get_exceptions": dict(exceptions=[]),
            "psp_device_info": dict(cpuMHz=222, busMHz=111, externalPower=True, charging=True,
                                    batteryPercent=12, batteryMillivolts=3600, batteryCelsius=None),
            "psp_memory_info": dict(sizeBytes=24 << 20, totalFreeBytes=128, maxFreeBlockBytes=64),
        }[name]
        self.assertIsNone(observe(link, [], None)["batteryCelsius"])
        with self.assertRaises(RuntimeError):
            observe(link, [], 51 << 20)


class GeometryTest(unittest.TestCase):
    def test_ge_record(self):
        ge = "PV abc GE flat baseline 2880 960 480 1 140 0 46080 0 1392640 0 3000 40 60 100\n"
        text = LOG.replace("PV abc US", ge + "PV abc US")
        row = parse(text, "abc", "build", "head", 1, "flat")
        self.assertEqual(row["ge_wait_us_per_frame"], 15)
        for invalid in (LOG, text.replace("flat", "ridge"), text.replace("baseline", "i16"),
                        text.replace("1392640", "2097153"), text.replace("3000 40", "3000 -1"),
                        text.replace(ge, ge+ge), text.replace("40 60 100", "40 60 1000000")):
            with self.assertRaises(ValueError):
                parse(invalid, "abc", "build", "head", 1, "flat")


class StreamTest(unittest.TestCase):
    def test_seed_and_backlog(self):
        header = ("PV abc GE stream sliced 24 12 6 1 140 0 192 192 1392640 512 3000 40 60 100\n"
                  "PV abc STREAM 73 169 0 0 2500000 1 2 3500\n")
        text = LOG.replace("PV abc US", header+"PV abc US")
        row = parse(text, "abc", "build", "head", 1, "stream", "sliced", 73)
        self.assertEqual(row["center_misses"], 1)
        for corrupt in (text.replace("73", "99"), text.replace("1 2 3500", "1 5 3500"), LOG):
            with self.assertRaises(ValueError):
                parse(corrupt, "abc", "build", "head", 1, "stream", "sliced", 73)


class EditSaveTest(unittest.TestCase):
    def test_recovery_after_build(self):
        header = ("PV abc GE build baseline 24 12 6 1 140 0 192 192 1392640 512 3000 40 60 100\n"
                  "PV abc STREAM 7 169 0 0 2500000 0 2 3500\n"
                  "PV abc LOD 512 6 810956 169 0 361\n"
                  "PV abc PLAYER 59 8 35 8 0 0\n"
                  "PV abc EDIT 3 1 3 41000\n"
                  "PV abc RAM 82 3200 1\n")
        text = LOG.replace("PV abc US", header + "PV abc US")
        row = parse(text, "abc", "build", "head", 1, "build")
        self.assertTrue(row["ram_restored"])
        self.assertEqual(row["ram_save_bytes"], 82)
        self.assertEqual(row["ram_check_us"], 3200)
        current = text.replace("82 3200 1", "208 3200 1 2 126")
        self.assertEqual(parse(current, "abc", "build", "head", 1, "build")["ram_save_version"], 2)
        for bad in ("208 3200 1 2 125", "208 3200 1 1 126", "208 3200 1 3 126",
                    "82 3200 1 2 0", "208 3200 0 2 126", "524371 3200 1 2 524289"):
            with self.assertRaises(ValueError):
                parse(text.replace("82 3200 1", bad), "abc", "build", "head", 1, "build")
        for bad in ("82 3200 0", "72 3200 1", "82 0 1", "82 3200"):
            with self.assertRaises(ValueError):
                parse(text.replace("82 3200 1", bad), "abc", "build", "head", 1, "build")
        with self.assertRaises(ValueError):
            parse(text.replace("PV abc RAM 82 3200 1\n", ""), "abc", "build", "head", 1, "build")

class RegressionTest(unittest.TestCase):
    def test_cached_animal_submission_requires_all_actors_and_bounded_lists(self):
        from record import herd_metrics
        good = "FC HERD 2 48 48 700 1204 27000 48\nFC HERD 4 48 48 100 1204 27000 0\n"
        stats = herd_metrics(good, 48, 2, "herd")
        self.assertEqual((stats["mean_submit_us"], stats["updates"]), (400, 48))
        for bad in (good.splitlines()[0], good.replace("4 48 48", "4 48 47"),
                    good.replace("27000 48", "27000 0"), good.replace("27000", "131072"),
                    good.replace("4 48", "6 48")):
            with self.assertRaises(ValueError):
                herd_metrics(bad, 48, 2, "herd")
        old = "FC HERD 2 48 22 1900 79000 105000 0\n"
        self.assertEqual(herd_metrics(old, 48, 1, "stable")["min_submitted"], 22)

    def test_movie_requires_the_requested_terrain_to_be_resident(self):
        from record import terrain_metrics
        for profile, radius, slots, far, patches in [("performance", 4, 81, 512, 361),
                ("balanced", 6, 169, 512, 361), ("quality", 8, 289, 512, 361),
                ("extreme", 6, 169, 1024, 1225)]:
            line = f"FC MOVIE {radius} {slots} {far} {patches} 13 1\n"
            data = terrain_metrics(line, profile)
            self.assertEqual((data["peak_fallback"], data["final_fallback"]), (13, 1))
            other = "extreme" if profile == "balanced" else "balanced"
            with self.assertRaises(ValueError):
                terrain_metrics(line, other)
            for bad in ("", line*2, line.replace(f" {slots} ", " 0 "),
                        line.replace(f" {patches} ", " 99 "), line.replace("13 1", "0 1"),
                        line.replace("13 1", "290 0"), line.replace("13 1", "1 -1")):
                with self.assertRaises(ValueError):
                    terrain_metrics(bad, profile)

    def test_depot_requires_the_whole_freight_delivery_and_every_frame(self):
        from record import depot_metrics
        raw = "".join(f"FC DEPOT {t} 32 {32 if t < 6 else 0} {32 if t >= 144 else 0} 90 3 700 4\n"
                      for t in range(2, 181, 2))
        row = depot_metrics(raw, 90, "equipment")
        self.assertEqual((row["delivered"], row["peak_list_bytes"], row["mean_submit_us"]), (32, 700, 4))
        for bad in (raw.replace("144 32 0 32", "144 32 0 0"), raw.replace("6 32 0 0", "6 0 0 0"),
                    raw.replace("700", "131072"), raw.replace("FC DEPOT 16 ", "DROP 16 ")):
            with self.assertRaises(ValueError):
                depot_metrics(bad, 90, "equipment")

    def test_freight_arrival_and_intermediate_cart_positions(self):
        from record import cart_metrics
        def sample(t, smooth):
            cell = min(14, 2 + (t + 6) // 12)
            x = 2 + min(11, max(0, (t - 6) / 12)) + max(0, (t - 138) / 6)
            return f"FC CART {t} {cell} {round((x if smooth else cell) * 1024)} 17\n"

        raw = "".join(sample(t, True) for t in range(2, 145, 2))
        step = "".join(sample(t, False) for t in range(2, 145, 2))
        self.assertEqual(cart_metrics(raw, 72, "carts")["max_step_1024"], 342)
        self.assertEqual(cart_metrics(step, 72, "equipment")["max_step_1024"], 1024)
        for bad in (step, raw.replace("FC CART 16 ", "DROP 16 "),
                    raw.replace("6 3 2048", "6 3 3072"), raw.replace("12 3 2560", "12 3 2559"),
                    raw.replace("144 14 14336", "144 14 14000"), raw.replace(" 17\n", " 0\n")):
            with self.assertRaises(ValueError):
                cart_metrics(bad, 72, "carts")

    def test_item_yard_counts_complete_groups_and_mixed_updates(self):
        from record import herd_metrics
        rows = "FC YARD 2 192 192 2252 820 27768 192\nFC YARD 4 192 192 150 820 27768 0\n"
        ok = herd_metrics(rows, 192, 2, "parcels", True)
        self.assertEqual((ok["max_actor_bytes"], ok["updates"]), (820, 192))
        self.assertEqual(herd_metrics(rows, 192, 2, "singles", True)["frames"], 2)
        for bad in (rows.replace("YARD", "HERD"), rows.replace("27768 192", "27768 0"),
                    rows.replace("192 192 150", "192 191 150")):
            with self.assertRaises(ValueError):
                herd_metrics(bad, 192, 2, "parcels", True)
        self.assertEqual(herd_metrics("FC YARD 2 192 172 1400 75604 102552 48\n", 192, 1,
                                      "stable", True)["min_submitted"], 172)

    def test_build_checks_compare_work_even_when_the_frame_counts_differ(self):
        from compare import building_issues
        png = b"\x89PNG\r\n\x1a\n"
        row = dict(target="ppsspp", scenario="build", capture=True, view="workshop",
                   terrain="balanced", budget_ms=14, rust_opt=None, clip="standard",
                   ticks=119, player_x=8, player_y=81, player_z=10, edits=2, changes=638,
                   initial_changes=640, ram_save_version=2, ram_save_bytes=6467, ram_extension_bytes=15,
                   ram_restored=True, rejected=0, center_misses=0, edit_batches=1, sum_faces=100,
                   sum_calls=10, frames=98)
        new = row | dict(frames=117, edit_batches=2, sum_faces=120, sum_calls=12)
        self.assertEqual(building_issues(row, new, png, png), [])
        for key in ("ticks", "edits", "changes", "ram_save_bytes", "initial_changes", "player_z"):
            self.assertTrue(building_issues(row, new | {key: row[key]+1}, png, png))
        for key in ("ram_restored", "edit_batches", "sum_faces", "sum_calls"):
            self.assertTrue(building_issues(row, new | {key: 0}, png, png))
        self.assertIn("final PNG", building_issues(row, new, png, png+b"x"))
        for bad in ({"target": "psp"}, {"view": "archive"}, {"capture": False}):
            with self.assertRaises(ValueError):
                building_issues(row, new | bad, png, png)

    def test_fixed_view_lighting_records_earlier_and_missing_changes(self):
        from frame_diff import SIZE, match_transitions
        with tempfile.TemporaryDirectory() as tmp:
            a, b = Path(tmp) / "left", Path(tmp) / "right"
            a.mkdir()
            b.mkdir()
            dark = bytes(SIZE)
            lit = bytearray(SIZE)
            lit[(271 * 512 + 479) * 4 + 2] = 1
            (a / "frames.rgba").write_bytes(dark * 2 + lit + dark)
            (b / "frames.rgba").write_bytes(dark + lit * 2 + dark)
            self.assertEqual(match_transitions(a, b), [0, -1, 0])
            for bad in (lit + dark * 3, dark * 4, dark * 2 + lit * 2, dark * 2 + lit + dark[:-1]):
                (b / "frames.rgba").write_bytes(bad)
                with self.assertRaises(ValueError):
                    match_transitions(a, b)

    def test_motion_checks_successive_visible_rgb_without_the_edge_hud(self):
        from frame_diff import SIZE, static_steps
        with tempfile.TemporaryDirectory() as tmp:
            movie = Path(tmp) / "frames.rgba"
            frame = bytearray(SIZE)
            pixel = (56 * 512 + 96) * 4
            with movie.open("wb") as out:
                out.write(frame)
                frame[pixel + 3] = frame[4] = frame[pixel - 4] = 1
                out.write(frame)
                frame[pixel] = 2
                out.write(frame)
                out.write(frame)
                frame[(219 * 512 + 383) * 4 + 2] = 9
                out.write(frame)
            self.assertEqual(static_steps(Path(tmp)), (4, [1, 3]))
            movie.write_bytes(bytes(SIZE + 1))
            with self.assertRaises(ValueError):
                static_steps(Path(tmp))

    def test_movie_profile_check_reads_the_game_record_and_rejects_mixed_routes(self):
        import json
        from frame_diff import SIZE, check_terrain
        from record import terrain_metrics
        with tempfile.TemporaryDirectory() as tmp:
            a, b = (Path(tmp) / name for name in ("left", "right"))
            log = "FC MOVIE 6 169 512 361 13 1\n"
            data = dict(terrain_metrics(log, "balanced"), route="high", seed=7, clip="standard",
                        frames=1, capture_hz=30)
            for path, renderer in [(a, "splice"), (b, "splice-mask")]:
                path.mkdir()
                (path / "frames.rgba").write_bytes(bytes(SIZE))
                (path / "run.log").write_text(log)
                (path / "terrain.json").write_text(json.dumps(data | dict(renderer=renderer)))
            check_terrain(a, b)
            for change in [dict(seed=9), dict(route="coast"), dict(clip="ge"), dict(frames=2),
                           dict(capture_hz=60), dict(terrain="extreme"), dict(peak_fallback=0)]:
                (b / "terrain.json").write_text(json.dumps(data | change))
                with self.assertRaises(ValueError):
                    check_terrain(a, b)
            (b / "run.log").write_text("FC MOVIE 6 169 1024 1225 13 1\n")
            (b / "terrain.json").write_text(json.dumps(data | dict(terrain="extreme", far_m=1024, patches=1225)))
            with self.assertRaises(ValueError):
                check_terrain(a, b)

    def test_movie_checks_intermediate_pixels_but_not_alpha_or_padding(self):
        from frame_diff import SIZE, compare
        with tempfile.TemporaryDirectory() as tmp:
            a, b = (Path(tmp) / name for name in ("left", "right"))
            for path in (a, b):
                path.mkdir()
                (path / "frames.rgba").write_bytes(bytes(3*SIZE))
            changed = bytearray(3*SIZE)
            changed[3] = 255
            changed[480*4] = 255
            changed[SIZE+4*(271*512+479)+2] = 120
            (b / "frames.rgba").write_bytes(changed)
            diff = compare(a, b)
            self.assertEqual([row[0] for row in diff], [0, 1, 0])
            self.assertEqual(diff[1][2], 120)
            (b / "frames.rgba").write_bytes(changed[:-1])
            with self.assertRaises(ValueError):
                compare(a, b)

    def test_culling_requires_matching_capture_and_trajectory(self):
        from compare import culling_issues
        row = dict(target="ppsspp", terrain="balanced", capture=True, rust_opt=None,
                   budget_ms=14, frames=120, ticks=119, player_x=4, player_y=24, player_z=-9,
                   sum_pending=0, sum_fallback=0, generated=169, switches=169, center_misses=0,
                   rejected=0, sum_faces=200, sum_vertices=800)
        png = b"\x89PNG\r\n\x1a\nabc"
        reduced = row | dict(sum_faces=196, sum_vertices=784)
        self.assertEqual(culling_issues(row, reduced, png, png), [])
        full = row | dict(sum_calls=30, matrix_sets=13, texture_sets=2, writeback_bytes=100,
                          peak_fallback=6, peak_pending=6, tiles=361)
        self.assertEqual(culling_issues(full, full, png, png, same_draws=True), [])
        for key in ("sum_faces", "sum_vertices", "sum_calls", "matrix_sets", "texture_sets",
                    "writeback_bytes", "peak_fallback", "peak_pending", "tiles"):
            self.assertIn(key, culling_issues(full, full | {key: full[key]-1}, png, png, same_draws=True))
        empty = full | dict(sum_faces=0, sum_vertices=0, sum_calls=0)
        self.assertIn("empty draw", culling_issues(empty, empty, png, png, same_draws=True))
        for key in ("ticks", "player_x", "sum_fallback", "sum_faces", "sum_vertices"):
            self.assertIn(key, culling_issues(row, row | {key: row[key]+1}, png, png))
        self.assertIn("final PNG", culling_issues(row, reduced, png, png+b"d"))
        for change in (dict(capture=False), dict(budget_ms=2), dict(target="psp"), dict(clip="ge")):
            with self.assertRaises(ValueError):
                culling_issues(row, row | change, png, png)

    def test_splice_allows_reduced_writeback_only_with_the_same_geometry(self):
        from compare import splice_issues
        row = dict(target="ppsspp", terrain="balanced", capture=True, rust_opt=None, budget_ms=14,
                   frames=180, ticks=179, player_x=8, player_y=200, player_z=-81, tiles=399,
                   sum_pending=55, peak_pending=7, sum_fallback=55, peak_fallback=7,
                   generated=235, switches=313, center_misses=0, rejected=0, sum_faces=200,
                   sum_vertices=800, sum_calls=13, matrix_sets=11, texture_sets=2,
                   vertex_bytes=5600, index_bytes=128, lod_bytes=810000, writeback_bytes=4096)
        png = b"\x89PNG\r\n\x1a\nabc"
        after = row | dict(lod_bytes=812048, writeback_bytes=128)
        self.assertEqual(splice_issues(row, after, png, png), [])
        for bad in (dict(writeback_bytes=0), dict(writeback_bytes=4097), dict(lod_bytes=812049),
                    dict(sum_faces=195), dict(index_bytes=127), dict(sum_calls=12), dict(tiles=397)):
            self.assertTrue(splice_issues(row, after | bad, png, png))
        self.assertIn("final PNG", splice_issues(row, after, png, png+b"d"))

    def test_shared_grid_saves_memory_without_omitting_faces(self):
        from compare import grid_issues
        first = dict(target="ppsspp", terrain="balanced", capture=True, rust_opt=None,
                     budget_ms=14, frames=120, ticks=119, player_x=4, player_y=24, player_z=-9,
                     sum_pending=0, sum_fallback=0, generated=169, switches=169, center_misses=0,
                     rejected=0, sum_faces=200, sum_vertices=800, sum_calls=30, matrix_sets=13,
                     texture_sets=2, writeback_bytes=100, peak_fallback=6, peak_pending=6, tiles=361,
                     lod_bytes=760000, vertex_bytes=2000000)
        png = b"\x89PNG\r\n\x1a\nabc"
        second = first | dict(sum_vertices=600, vertex_bytes=1800000, lod_bytes=500000)
        self.assertEqual(grid_issues(first, second, png, png), [])
        for key in ("sum_vertices", "vertex_bytes", "lod_bytes"):
            self.assertIn(key, grid_issues(first, second | {key:first[key]}, png, png))
        for bad in [dict(sum_faces=199), dict(sum_calls=25), dict(matrix_sets=12), dict(tiles=360),
                    dict(rejected=1), dict(writeback_bytes=101), dict(peak_pending=7), dict(ticks=120)]:
            self.assertTrue(grid_issues(first, second | bad, png, png))
        self.assertIn("final PNG", grid_issues(first, second, png, png+b"d"))

    def test_conditions_and_thresholds(self):
        from compare import regressions
        a = dict(target="psp", fps=30, low_1pct_fps=20, slow_fraction=.05, seed=7,
                 free_before=16, free_after=16, largest_before=8, largest_after=8)
        self.assertEqual(regressions(a, a), [])
        for k in ("seed", "capture", "cpu_mhz", "duration_s", "target", "partition_bytes"):
            with self.assertRaises(ValueError):
                regressions(a, a | {k: 11})
        for k, v in (("fps", 27), ("slow_fraction", .1), ("center_misses", 1),
                     ("largest_after", 7), ("mesh_peak_bytes", 9 << 20)):
            self.assertTrue(regressions(a, a | {k: v}))
