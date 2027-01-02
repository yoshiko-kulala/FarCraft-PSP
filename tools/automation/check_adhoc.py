"""Two to four ordinary PBP processes inside a private Linux loopback namespace."""
import hashlib
import os
import argparse
from pathlib import Path
import secrets
import shutil
import subprocess
from tempfile import TemporaryDirectory

from run_benchmark import LOCAL, ROOT


def wire_counts(log, mode, *, deltas=None):
    rows = [line.split() for line in log.splitlines() if line.startswith("FC WIRE ")]
    if len(rows) != 1 or len(rows[0]) != 7 or rows[0][2] != mode:
        raise RuntimeError("missing or wrong transfer build")
    requests, replies, packed, size = map(int, rows[0][3:])
    if not (0 < replies <= requests and 0 <= packed < replies
            and 18 * requests + 19 * replies <= size <= 18 * requests + 938 * replies):
        raise RuntimeError("inconsistent room traffic")
    if deltas is None:
        deltas = mode != "classic"
    if deltas != (packed > 0) or (mode == "paced") != (replies < requests):
        raise RuntimeError("transfer mode was not exercised")
    return requests, replies, packed, size


def host_traffic(log, mode, *, legacy_guest=False, rejoin=False):
    if not rejoin:
        return [wire_counts(log, mode, deltas=mode != "classic" and not legacy_guest)]
    parts = log.split("FC ROOM HOST\n")
    if len(parts) != 3 or "FC WIRE " in parts[0]:
        raise RuntimeError("expected two separate traffic reports")
    # Auto guests have no fresh capability announcement at reconnect.
    return [wire_counts(part, mode, deltas=mode != "classic" and not legacy_guest
                        and (index == 0 or mode != "auto"))
            for index, part in enumerate(parts[1:])]


def verified_deltas(log, *, capable):
    rows = [line.split()[2:] for line in log.splitlines() if line.startswith("FC DELTAS ")]
    if len(rows) != 1 or len(rows[0]) != 1:
        raise RuntimeError("missing guest delta report")
    count = int(rows[0][0])
    if count < 0 or (count > 0) != capable:
        raise RuntimeError("wrong snapshot format for guest")
    return count


def check_cancellation(log, *, reused=False, traced=True):
    entries = [line for line in log.splitlines() if line.startswith("FC ROOM END ")]
    if (len(entries) != 1 or log.count("FC ROOM JOINED") != 1
            or any(event in log for event in ("FC ROOM LOST", "FC READY ", "FC PRESENT ", "FC ROWS READY"))):
        raise RuntimeError("guest did not cancel during initial load")
    if reused and log.splitlines().count("FC RETAIN 169") != 1:
        raise RuntimeError("expected a completely natural island")
    _, _, _, count, _, edits = entries[0].split()
    if int(count) < 1 or int(edits) != 0 or ("FC FINAL " in log) != traced:
        raise RuntimeError("missing first snapshot or unexpected trace mode for cancelled guest")


def retained_chunks(log):
    entries = [row.split()[2:] for row in log.splitlines() if row.startswith("FC RETAIN ")]
    if len(entries) != 1 or len(entries[0]) != 1:
        raise RuntimeError("missing or duplicate retained chunk count")
    count = int(entries[0][0])
    # The foundry contains both natural land and edited chunks.
    if not 0 < count < 169:
        raise RuntimeError("expected both reused and rebuilt chunks")
    return count


def initial_presentation(log):
    """Guest-local durations from selecting the room to the first buffer swap."""
    entries = [row.split()[2:] for row in log.splitlines() if row.startswith("FC PRESENT ")]
    if len(entries) != 1 or len(entries[0]) != 3:
        raise RuntimeError("missing initial presentation timing")
    wait, load, total = map(int, entries[0])
    if min(wait, load) <= 0 or wait + load != total:
        raise RuntimeError("inconsistent presentation timing")
    return wait, load, total


def check_initial_load(log, *, enforce_limit=True):
    rows = [list(map(int, line.split()[2:])) for line in log.splitlines() if line.startswith("FC READY ")]
    if len(rows) != 1:
        raise RuntimeError("expected a single completed island load")
    first, last, updates = rows[0]
    if not (0 < first < last and updates > 0):
        raise RuntimeError("world stalled during initial load")
    samples = [int(line.split()[3]) for line in log.splitlines() if line.startswith("FC ROOM LIVE ")]
    if not samples or samples[0] != last or (enforce_limit and last - first > 120):
        raise RuntimeError("late or missing first equipment sample")
    return last - first, updates


def continuous_window(flows, seconds):
    """All peers must observe the same continuous span of host simulation."""
    if not flows or any(not flow for flow in flows):
        raise RuntimeError("missing equipment samples")
    start = max(flow[0][0] for flow in flows)
    end = min(flow[-1][0] for flow in flows)
    if end - start < seconds * 60:
        raise RuntimeError(f"only {end-start} ticks in common")
    for flow in flows:
        if any(not 0 < b[0] - a[0] <= 120 for a, b in zip(flow, flow[1:])):
            raise RuntimeError("equipment sample gap exceeds two seconds")
        totals = [row[-1] for row in flow if start <= row[0] <= end]
        if len(totals) < 2 or totals[-1] <= totals[0]:
            raise RuntimeError("no shared production during the observation window")
    return start, end


def validate_flows(flows):
    """Compare each peer at its own snapshot tick with the PC simulation."""
    for flow in flows:
        if (len(flow) < 3 or not all(n > 20 and bodies > 0 for tick, n, bodies, q in flow)
                or flow[-1][-1] <= flow[0][-1]
                or any(a[0] >= b[0] for a, b in zip(flow, flow[1:]))):
            raise RuntimeError("missing facility or creature updates")
    if not set.intersection(*({s[-1] for s in flow} for flow in flows)):
        raise RuntimeError("no shared production values")
    ticks = sorted({row[0] for flow in flows for row in flow})
    output = subprocess.check_output(
        [ROOT / "engine/target/release/examples/foundry", "--trace", *map(str, ticks)], text=True)
    reference = [list(map(int, line.split()[1:])) for line in output.splitlines() if line.startswith("LIVE ")]
    if [row[0] for row in reference] != ticks:
        raise RuntimeError("incomplete PC replay")
    expected = {row[0]: row for row in reference}
    for peer, flow in enumerate(flows):
        for row in flow:
            if row != expected[row[0]]:
                raise RuntimeError(f"peer {peer} {row} differs from PC {expected[row[0]]}")
    print(f"Verified {sum(map(len, flows))} snapshots at {len(ticks)} distinct ticks", flush=True)


def read_worlds(log, flow):
    worlds, totals, final = {}, {}, None
    for line in log.splitlines():
        if line.startswith("FC FINAL "):
            if final is not None:
                raise RuntimeError("duplicate exit snapshot")
            tick, count = map(int, line.split()[2:])
            final = tick, count
        if not line.startswith("FC DATA "):
            continue
        _, _, t, pos, length, chunk = line.split()
        tick, offset, total = int(t), int(pos), int(length)
        data = worlds.setdefault(tick, bytearray())
        if (not 17 <= total <= 2**21 or totals.setdefault(tick, total) != total
                or offset != len(data) or offset >= total or final is not None):
            raise RuntimeError("invalid world trace offset or size")
        raw = bytes.fromhex(chunk)
        if len(raw) != min(160, total - offset):
            raise RuntimeError("incomplete world trace chunk")
        data.extend(raw)
    if not final or not flow or final[0] < flow[-1][0] or set(worlds) != {final[0], *(row[0] for row in flow)}:
        raise RuntimeError("missing snapshot at sample or exit")
    for tick, data in worlds.items():
        if len(data) != totals[tick] or int.from_bytes(data[:4], "little") != tick:
            raise RuntimeError("world trace truncated or wrong tick")
    if int.from_bytes(worlds[final[0]][13:17], "little") != final[1]:
        raise RuntimeError("wrong final cell count")
    return worlds


def validate_worlds(peers, example="foundry", plan=(), same=False, turn=False, stride=False, long=False, drain=False):
    ticks = sorted(set().union(*peers))
    steps = [",".join(map(str, row)) for row in plan]
    variant = ["--stride"] if stride else ["--same"] if same else ["--turn"] if turn else []
    if long:
        variant = ["--long"]
    if drain:
        variant = ["--drain"]
    output = subprocess.check_output(
        [ROOT / "engine/target/release/examples" / example, *variant,
         "--world-trace", *steps, *map(str, ticks)], text=True)
    expected, seats = {}, {}
    for line in output.splitlines():
        if line.startswith("SEAT "):
            _, tick, x = line.split()
            seats[int(tick)] = int(x)
        if line.startswith("WORLD "):
            _, tick, raw = line.split()
            expected[int(tick)] = bytes.fromhex(raw)
    if sorted(expected) != ticks or (example == "ride" and sorted(seats) != ticks):
        raise RuntimeError("missing reference world")
    for peer, snapshots in enumerate(peers):
        if example == "stock" and len(snapshots) < 4:
            raise RuntimeError("missing observations of stocked containers")
        if example == "ride":
            xs = [seats[t] for t in sorted(snapshots)]
            if len(xs) < 4 or len(set(xs)) < 4 or min(xs) // 16 == max(xs) // 16:
                raise RuntimeError("no ride across the chunk boundary")
            print(f"Seat {peer} observed host cart at x={xs}", flush=True)
        for tick, snapshot in snapshots.items():
            reference = expected[tick]
            if snapshot != reference:
                at = next((i for i, (a, b) in enumerate(zip(snapshot, reference)) if a != b),
                          min(len(snapshot), len(reference)))
                raise RuntimeError(f"peer {peer} differs from PC at tick {tick}, byte {at}")
    print(f"Verified {sum(map(len, peers))} shared worlds at {len(ticks)} ticks including exits",
          flush=True)


def ride_return(log):
    # While the host is gone, the guest keeps showing the last accepted
    # state. A new room must not inherit the old animation's progress.
    labels = ("FC ROOM JOINED", "FC ROOM LOST", "FC ROOM RESUMED", "FC ROOM END ")
    if any(log.count(event) != 1 for event in labels):
        raise RuntimeError("expected one loss and one resume")
    start, lost, back, end = [log.index(event) for event in labels]
    if not start < lost < back < end:
        raise RuntimeError("out-of-order ride recovery")
    def frames(part):
        rows = [tuple(map(int, row.split()[2:])) for row in part.splitlines() if row.startswith("FC ROLL ")]
        if len(rows) < 2 or any(len(row) != 4 for row in rows):
            raise RuntimeError("missing cart during rejoin")
        return rows
    before, held, after = frames(log[start:lost]), frames(log[lost:back]), frames(log[back:end])
    tick, cell = before[-1][:2]
    if any(row != (tick, cell, cell*1024, cell*1024) for row in held):
        raise RuntimeError("detached cart moved or extrapolated while offline")
    t, c, rider, car = after[0]
    if t <= tick or rider != car or car != c*1024:
        raise RuntimeError("stale animation on first resumed frame")
    for run in [before, after]:
        if len({row[1] for row in run}) < 3:
            raise RuntimeError("cart did not move on both sides of the outage")
    return tick, len(held), t


def ride_host_sessions(log):
    parts = log.split("FC ROOM HOST\n")
    if (len(parts) != 3 or "FC DATA " in parts[0]
            or any(part.count("FC ROOM ARRIVAL") != 1 or part.count("FC ROOM END ") != 1
                   for part in parts[1:])):
        raise RuntimeError("expected two complete host sessions with one passenger")
    sessions = []
    for part in parts[1:]:
        flow = [list(map(int, line.split()[3:])) for line in part.splitlines() if line.startswith("FC ROOM LIVE ")]
        sessions.append(read_worlds(part, flow))
    if max(sessions[0]) >= min(sessions[1]):
        raise RuntimeError("host did not continue from the paused world")
    return sessions


def follow_cart(log):
    positions = [tuple(map(int, row.split()[2:])) for row in log.splitlines() if row.startswith("FC FOLLOW ")]
    if len(positions) != 2 or any(len(row) != 6 for row in positions):
        raise RuntimeError("expected one catch-up on the long track")
    first, second = positions
    t, cell, x, y, z, flying = second
    # The guest starts in chunk 0, moving east on a raised track at z=4.
    # At x=48 the host enters chunk 3, so chunk 0 is no longer active.
    if (not first[0] < t or first[2] // 16 != 0 or first[5] != 1 or cell // 16 != 3
            or x != 42 or z not in (2, 6) or y <= 81 or flying != 1):
        raise RuntimeError("guest landed on the wrong side of the active boundary")
    rolls = {int(row.split()[2]): int(row.split()[3]) for row in log.splitlines()
             if row.startswith("FC ROLL ")}
    if any(rolls.get(tick) != host for tick, host, *_ in positions) or max(rolls.values()) < 64:
        raise RuntimeError("incomplete view after catch-up")
    return positions


def cart_motion(log, mode, long=False):
    frames = [tuple(map(int, row.split()[2:])) for row in log.splitlines() if row.startswith("FC ROLL ")]
    if len(frames) < 2 or any(len(frame) != 4 for frame in frames):
        raise RuntimeError("incomplete guest cart positions")
    times = sorted({frame[0] for frame in frames})
    if times[0] < 0 or times[-1] > 5400:
        raise RuntimeError("ride outside fixture")
    variant = ["--long"] if long else []
    trace = subprocess.check_output(
        [ROOT / "engine/target/release/examples/ride", *variant, "--world-trace", *map(str, times)], text=True)
    seats = {int(t): int(x) for t, x in (line.split()[1:] for line in trace.splitlines()
                                       if line.startswith("SEAT "))}
    return check_cart_path(frames, seats, mode)


def check_cart_path(frames, seats, mode):
    last, start = None, None
    moving, between, steps, drawn = 0, 0, [], []
    for tick, cell, actor, cart in frames:
        if seats.get(tick) != cell or actor != cart:
            raise RuntimeError("rider separated from seat or incorrect host cell")
        distance = abs(cart - 1024 * cell)
        if last is None:
            start = cell
        else:
            previous, old, _, pos = last
            if tick < previous:
                raise RuntimeError("guest ran backwards in time")
            if tick - previous > 6 or abs(old - cell) > 1:
                start = cell
            elif old != cell:
                start = old
            elif distance > abs(pos - 1024 * cell):
                raise RuntimeError("cart reversed on one confirmed step")
            steps.append(abs(cell - old) * 1024)
            drawn.append(abs(cart - pos))
            between += int(tick == previous and pos != cart)
        if not min(start, cell) * 1024 <= cart <= max(start, cell) * 1024:
            raise RuntimeError("cart passed an unconfirmed cell")
        moving += int(0 < distance < 1024)
        if mode == "step" and distance:
            raise RuntimeError("step mode interpolated a cart")
        last = (tick, cell, actor, cart)
    if not any(steps) or (mode == "smooth" and not moving):
        raise RuntimeError("guest did not observe cart motion")
    return len(frames), moving, between, sum(d >= 1024 for d in steps), sum(d >= 1024 for d in drawn)


def check_stock_presses(log, guests):
    """Each guest must try UP on a stocked container and then try L."""
    seen = [[] for _ in range(guests)]
    for line in log.splitlines():
        if line.startswith("FC STROKE "):
            raise RuntimeError("a guest removed a stocked container")
        if line.startswith(("FC STOCK ", "FC PRESS ")):
            _, action, tick, bits = line.split()
            mask = int(bits)
            if mask <= 0 or mask & 1 or mask >= (2 << guests):
                raise RuntimeError("wrong seat for container input")
            for i, events in enumerate(seen):
                if mask & (2 << i):
                    events.append((action, int(tick)))
    for events in seen:
        if [event[0] for event in events] != ["STOCK", "PRESS"] or events[1][1] <= events[0][1]:
            raise RuntimeError(f"missing guest withdrawal or removal attempt {seen}")
    return seen


def check_pipe_holds(log, guests):
    """Confirm a single L press spans a full-to-empty transition for every seat."""
    attempts = check_stock_presses(log, guests)
    spans = [([], []) for _ in attempts]
    previous = 0
    for line in log.splitlines():
        if not line.startswith("FC PIPE "):
            continue
        tick, full, empty = map(int, line.split()[2:])
        if (tick <= previous or not 0 < (full | empty) < 2 << guests or full & empty
                or (full | empty) & 1):
            raise RuntimeError("invalid pipe sample")
        previous = tick
        for i, (loaded, drained) in enumerate(spans):
            if full & (2 << i):
                loaded.append(tick)
            if empty & (2 << i):
                drained.append(tick)
    results = []
    for events, (loaded, drained) in zip(attempts, spans):
        if (not loaded or not drained or loaded[0] != events[-1][1] or loaded[-1] >= drained[0]
                or len(drained) < 24 or drained[-1] - drained[0] + 1 != len(drained)):
            raise RuntimeError(f"incomplete removal hold across transfer: {events} {loaded} {drained}")
        results.append((loaded[0], loaded[-1], drained[0], drained[-1]))
    return results


def seat_events(log, tag):
    events = [[] for _ in range(4)]
    previous = 0
    for line in log.splitlines():
        if line.startswith(f"FC {tag} "):
            tick, mask = map(int, line.split()[2:])
            if tick <= previous or not 0 < mask < 16:
                raise RuntimeError(f"invalid {tag} event")
            previous = tick
            for seat in range(4):
                if mask & (1 << seat):
                    events[seat].append(tick)
    return events


def joint_strokes(log, host, same=False, turn=False):
    # Accepted actions at host ticks distinguish concurrent input from a
    # single player producing the same number of edits over time.
    counts = [int(line.split()[3]) for line in log.splitlines() if line.startswith("FC ROOM EDITS ")]
    # One video frame can span multiple simulation ticks.
    low, high = (54, 55) if same else (45, 49)
    peaks = [n for n in counts if n in (low, high)]
    if peaks != [low, high, low, high] or not all(low <= c <= high for c in counts):
        raise RuntimeError(f"missing wall stage {counts}")
    if not host:
        return []
    strokes = seat_events(log, "STROKE")
    ticks = seat_events(log, "PRESS") if same or turn else strokes
    required = 4 if turn else 3
    if any(len(row) != required for row in ticks):
        raise RuntimeError(f"missing participant edits {ticks}")
    if turn:
        if seat_events(log, "TURN") != [row[:2] for row in ticks]:
            raise RuntimeError("both placement presses must be made while turning")
        if strokes != [row[1:] for row in ticks]:
            raise RuntimeError("only the first press across the face boundary must be rejected")
    spans = [max(group) - min(group) for group in zip(*ticks)]
    if max(spans) > 6:
        raise RuntimeError(f"joint actions too far apart {ticks}")
    if same and (strokes != [ticks[0], [], [], []] or ticks[0] != list(map(min, zip(*ticks)))):
        raise RuntimeError(f"wrong contested actions {strokes} for {ticks}")
    return ticks


def stride_holds(log, host):
    """Measure simultaneous motion and turning. Use only runs of real poses
    and the timing of button presses as PC replay inputs, never edit times."""
    counts = [int(line.split()[3]) for line in log.splitlines() if line.startswith("FC ROOM EDITS ")]
    if [n for n in counts if n in (45, 53)] != [45, 53, 45, 53] or not all(45 <= n <= 53 for n in counts):
        raise RuntimeError(f"missing two-layer wall stage {counts}")
    if not host:
        return []
    starts = seat_events(log, "PRESS")
    if any(len(row) != 3 for row in starts) or seat_events(log, "TURN") != starts:
        raise RuntimeError("expected three turning holds per builder")
    if any(max(group) - min(group) > 6 for group in zip(*starts)):
        raise RuntimeError("builders did not start together")
    plan = []
    for presses, steps, edits in zip(starts, seat_events(log, "STRIDE"), seat_events(log, "STROKE")):
        holds = []
        for t in steps:
            if holds and t == sum(holds[-1]):
                holds[-1][1] += 1
            else:
                holds.append([t, 1])
        if [t for t, n in holds] != presses or any(not 12 <= n <= 22 for t, n in holds):
            raise RuntimeError(f"incomplete movement or turn {holds} during presses {presses}")
        if edits != [t + dt for t in presses for dt in (0, 11)]:
            raise RuntimeError(f"expected exactly one repeat per hold {holds}, got {edits}")
        plan.append([value for pair in holds for value in pair])
    return plan


def team_fixture_args(options):
    """Use the same mutually exclusive layout to prepare and replay the save."""
    if options.team_landing:
        return ["--landing"]
    if options.team_tower:
        return ["--team-tower", options.team_tower]
    if options.team_wagon:
        return ["--wagon"]
    if options.team_shore:
        return ["--shore", options.team_shore]
    if options.team_rack:
        return ["--team-rack"]
    if options.team_rescue:
        return ["--rescue"]
    if options.team_mining:
        return ["--mining"]
    return []


def check_landing_view(frame):
    """Look around the reticle before opening the build menu on the small deck."""
    if len(frame) != 480*272*3:
        raise ValueError("incomplete landing frame")
    center = [bytes(frame[i:i+3]) for y in range(90, 170)
              for i in range((480*y+200)*3, (480*y+280)*3, 3)]
    if center.count(b"\xff\xff\xff") < 10 or len(set(center)) < 32:
        raise ValueError("missing landscape or reticle on arrival")
    if any(bytes.fromhex(rgb) in center for rgb in ("3ca686", "389a7c", "2c7961")):
        raise ValueError("another player obstructs the center on arrival")


def check_room_status(frame, row, guest, players=4):
    """The room text must have an opaque backing even in front of clouds."""
    if len(frame) != 480*272*3:
        raise ValueError("incomplete room frame")
    bg = b"\x18\x23\x32"
    white = b"\xff\xff\xff"
    letters = 0
    for y in range(row-5, row+13):
        for x in range(224, 468):
            i = 3*(480*y+x)
            color = frame[i:i+3]
            if color == white and 232 <= x < 464 and row <= y < row+8:
                letters += 1
            elif color != bg:
                raise ValueError(f"uncovered room label at {x},{y}")
    # The four digits of the host's room number vary between sessions.
    # In the guest label only the player count varies between these fixtures.
    expected = {2: 320, 4: 319}.get(players)
    if (guest and letters != expected) or (not guest and not 200 <= letters <= 400):
        raise ValueError(f"missing room status text ({letters} white pixels)")


def room_rgb(path):
    return subprocess.check_output(["ffmpeg", "-v", "error", "-threads", "1",
                                    "-i", path, "-vf", "crop=480:272:0:0",
                                    "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], timeout=30)


def verify_landing_views(dest, roles):
    for role in roles:
        for second in (16, 23):
            frame = room_rgb(dest / f"{role}-{second}.png")
            if second == 16:
                check_landing_view(frame)
            check_room_status(frame, 51 if second == 23 and role != "host" else 17, role != "host")


def check_landings(guests):
    """Match first accepted positions independent of network arrival order."""
    landings = []
    for log in guests:
        events = [tuple(map(int, line.split()[3:])) for line in log.splitlines()
                  if line.startswith("FC ROOM LANDING ")]
        if len(events) != 1:
            raise RuntimeError("expected a single first landing per guest")
        landings.append(events[0])
    if sorted(landings) != [(-1, 0, 0), (0, 0, 1), (1, 0, 0)]:
        raise RuntimeError(f"unexpected guest landings relative to the host: {landings}")
    return landings


def check_team(log, players, host):
    rows = [tuple(map(int, line.split()[2:])) for line in log.splitlines()
            if line.startswith("FC TEAM ")]
    if not rows or any(len(row) != 6 for row in rows) or "FC ROOM LOST" in log:
        raise RuntimeError("incomplete survival session")
    if any(row[3] or row[5] or not 1 <= row[1] <= players for row in rows):
        raise RuntimeError("unexpected recovery site, death or participant count")
    full = [row for row in rows if row[1] == players]
    if [row[2] for row in full] != [2, 1, 0] or any(row[4] != 12 for row in full[:2]):
        raise RuntimeError(f"shared pack did not pass through grain, ration, empty: {rows}")
    if any(b[0] <= a[0] for a, b in zip(full, full[1:])) or rows[-1][2] != 0:
        raise RuntimeError("stock reappeared or actions were out of order")
    food = full[-1][4]
    if food not in (12, 18) or (host and food != 12):
        raise RuntimeError("unexpected food gain")
    return int(food == 18)


def check_miner_frame(frame, stage=None):
    """Inspect the bar, placement preview and warning stripe in the ordinary HUD."""
    if len(frame) != 480 * 272 * 3:
        raise ValueError("incomplete mining frame")
    yellow = bytes.fromhex("ffdc80")
    mint = bytes.fromhex("67eaab")
    x = (153 * 480 + 215) * 3
    bar = frame[x:x+150].count(yellow)
    stripe = sum(frame.startswith(yellow * 4, (480*y + 326)*3) for y in range(205, 224))
    ghost = sum(frame[3*480*y:3*480*(y+1)].count(mint) for y in range(50, 190))
    actual = "dig" if bar else "full" if stripe else "place" if ghost else "idle"
    if stage is None:
        stage = actual
    if (not (0 < bar < 50 if stage == "dig" else bar == 0)
            or stripe != (19 if stage == "full" else 0)
            or not (ghost > 100 if stage == "place" else ghost == 0)):
        raise ValueError(f"{stage}: progress {bar}, stripe {stripe}, placement {ghost}")
    return actual, bar


def mining_sequence(raw, role, classic):
    size = 480 * 272 * 3
    if len(raw) != size * 72:
        raise ValueError("expected 72 mining samples")
    phases = []
    last = 0
    for offset in range(0, len(raw), size):
        stage, bar = check_miner_frame(raw[offset:offset+size])
        if stage == "dig" and bar < last:
            raise ValueError("mining progress ran backwards")
        if stage != "idle" and (not phases or phases[-1] != stage):
            phases.append(stage)
        last = bar
    expected = ["place"]
    if role == "host" or not classic:
        expected += ["dig", "full"] * (2 if role == "host" else 1) + ["place"]
    if phases != expected:
        raise ValueError(f"{role} mining HUD sequence {phases} != {expected}")
    return phases


def verify_miners(dest, classic):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("FFmpeg is required to check the mining HUD")
    for role in ("host", "guest"):
        stages = [(17.85, "place"), (18.67, "dig"), (19.5, "full")]
        if role == "host":
            stages += [(20.55, "dig"), (21.5, "full")]
        elif classic:
            stages = [(at, "place") for at, _ in stages]
        for at, stage in stages:
            png = dest / f"{role}-{at}.png"
            frame = subprocess.check_output([ffmpeg, "-v", "error", "-i", png,
                                             "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                             "-f", "rawvideo", "-"])
            _, bar = check_miner_frame(frame, stage)
            print(role, at, stage, bar, "pixels")
        raw = subprocess.check_output([ffmpeg, "-v", "error", "-threads", "1",
                                       "-i", dest / f"{role}-dig-%02d.png",
                                       "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                       "-f", "rawvideo", "-"])
        print(role, "72 mining samples", mining_sequence(raw, role, classic))


def verify_team_rack(dest):
    from check_demo import check_rack_frame
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("FFmpeg is required to check the shared chest")
    for role, at, row in (("host", 16.85, 51), ("host", 23.5, 51),
                          ("guest", 16.85, 17), ("guest", 17.8, 51)):
        check_room_status(room_rgb(dest / f"{role}-{at}.png"), row, role == "guest", players=2)
    counts = set()
    for at, bag, chest, stale, warn in [
            (17.8, 949, 999, False, False),
            (19.6, 950, 999, True, True),
            (20.46, 950, 999, False, False),
            (20.85, 961, 989, True, False),
            (21.7, 961, 992, True, False),
            (22.08, 961, 994, False, False),
            (22.6, 961, 997, True, True)]:
        frame = subprocess.check_output([ffmpeg, "-v", "error", "-i", dest / f"host-{at}.png",
                                         "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                         "-f", "rawvideo", "-"])
        check_rack_frame(frame, bag, chest, stale=stale, warning=warn)
        if bag == 961 and stale and not warn:
            # The two counts can have the same rounded bar. Compare the
            # three digits as well, without including the /999 suffix.
            counts.add(b"".join(frame[(480*y+343)*3:(480*y+367)*3] for y in range(68, 76)))
    if len(counts) != 2:
        raise ValueError("the refilling chest count stayed frozen")


def check_wagon_frames(raw):
    """Confirm the guest saw cargo at the press, a bare track later and no digging."""
    size = 480 * 272 * 3
    if len(raw) != 60 * size:
        raise ValueError("expected sixty wagon samples")
    occupied = []
    mining = []
    for n in range(60):
        frame = raw[n*size:(n+1)*size]
        x = (480*153+215)*3
        if bytes.fromhex("ffdc80") in frame[x:x+150]:
            mining.append(n)
        title = tuple(any(b"\xff"*3 in frame[(480*y+i)*3:(480*y+i+8)*3] for y in range(17, 25))
                      for i in range(185, 465, 8))
        if title == tuple(c != " " for c in "WATER PAIL X64  HOST ONLY".ljust(35)):
            occupied.append(n)
        elif title != tuple(c != " " for c in "TRACK    NO CART".ljust(35)):
            raise ValueError(f"unexpected guest target in sample {n}")
    # The closest capture to the leading edge at 18.22 s is 18.2167 s.
    if (17 not in occupied or occupied[0] == 0 or occupied[-1] >= 30
            or occupied != list(range(occupied[0], occupied[-1]+1))):
        raise ValueError(f"missed wagon at press (17), cargo samples {occupied}, mining samples {mining}")
    if mining:
        raise ValueError(f"track mining during wagon trial in samples {mining}")
    return occupied


def check_shore_frames(raw, host, first):
    """At 20 Hz the guest should lose the old bar and the host may fill exactly once."""
    size = 480*272*3
    if len(raw) != 40*size:
        raise ValueError("expected forty team shore samples")
    samples = [memoryview(raw)[i:i+size] for i in range(0, len(raw), size)]
    if host:
        icon = (480*247+32)*3
        colors = []
        for frame in samples:
            rgb = frame[icon:icon+3].hex()
            if not colors or rgb != colors[-1]:
                colors.append(rgb)
        if colors != (["223245", "46b6f5"] if first == "fill" else ["223245"]):
            raise ValueError(f"wrong bucket history {colors}")
        return
    x = (480*153+215)*3
    bars = [bytes(f[x:x+150]).count(bytes.fromhex("ffdc80")) for f in samples]
    peak = max(bars)
    if bars[0] or bars[-1] or not (0 < peak < 35 if first == "fill" else 35 <= peak < 50):
        raise ValueError(f"unexpected mining bar {bars}")
    # The guest continues to aim at water behind the withdrawn cell.
    # Only a successful dig changes the WATER count from 0 to 1.
    def quantity(frame):
        return b"".join(frame[(y*480+126)*3:(y*480+136)*3] for y in range(17, 24))
    if (quantity(samples[0]) == quantity(samples[-1])) != (first == "fill"):
        raise ValueError("unexpected guest WATER count")


def check_shore_water(solo, shared, flow):
    # Before either player collects the source, check the shallow sand
    # below the reticle. In BASIC each texel is blue, even in solo play.
    def shallow(frame):
        if len(frame) != 480*272*3:
            raise ValueError("incomplete shoreline")
        red = [frame[(y*480+x)*3] for y in range(178, 208) for x in range(234, 258)]
        if min(red) >= 90 and sum(red) < 160*len(red):
            return True
        if min(red) >= 50 and max(red) <= 80:
            return False
        raise ValueError("unexpected shoreline")

    if shallow(solo) != flow or shallow(shared):
        raise ValueError("water effects did not switch on room entry")


def verify_team_shore(dest, first):
    for role in ("host", "guest"):
        raw = subprocess.check_output(["ffmpeg", "-v", "error", "-threads", "1",
                                       "-i", dest / f"{role}-sea-%02d.png",
                                       "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                       "-f", "rawvideo", "-"], timeout=45)
        check_shore_frames(raw, role == "host", first)


def check_tower_frames(raw, distance):
    """Track Keel's purple crest in the host's fixed view of the night stream."""
    size = 480*272*3
    if len(raw) != 90*size:
        raise ValueError("expected ninety host tower samples")
    crest = bytes.fromhex("574a70")
    trail = []
    for n in range(90):
        # A blank image or a missing stream cannot count as a quiet lane.
        for x, y, rgb in ((173, 126, b"\x1d\x43\x60"), (170, 145, b"\x38\x3f\x51")):
            if not raw.startswith(rgb, n*size + (480*y+x)*3):
                raise ValueError("missing water or bank in tower frame")
        xs = []
        for y in range(103, 133):
            start = n*size + (480*y+210)*3
            row = raw[start:start+160*3]
            if crest in row:
                xs.extend(x for x in range(160) if row.startswith(crest, 3*x))
        if len(xs) >= 10:
            trail.append((n, 210 + sum(xs)//len(xs)))
    if distance == "near":
        if trail:
            raise ValueError(f"creature visible by a nearby visitor: {trail}")
    elif (len(trail) < 4 or trail[0][0] < 30 or trail[-1][0] > 60
          or trail[-1][1] - trail[0][1] < 50
          or any(m != n+1 or y < x for (n, x), (m, y) in zip(trail, trail[1:]))):
        raise ValueError(f"missing or reversed natural tower crossing: {trail}")
    return trail


def verify_tower_frames(dest, distance):
    raw = subprocess.check_output(["ffmpeg", "-v", "error", "-xerror", "-threads", "1",
                                   "-i", dest / "host-tower-%03d.png", "-vf", "crop=480:272:0:0",
                                   "-pix_fmt", "rgb24", "-f", "rawvideo", "-"], timeout=60)
    return check_tower_frames(raw, distance)


def check_tower_leave(log, *, host):
    """The last visitor can time out between two rendered FC TEAM rows."""
    draw = 192600
    rows = [tuple(map(int, line.split()[2:])) for line in log.splitlines()
            if line.startswith("FC TEAM ")]
    samples = [tuple(map(int, line.split()[3:])) for line in log.splitlines()
               if line.startswith("FC ROOM LIVE ")]
    expired = [tuple(map(int, line.split()[3:])) for line in log.splitlines()
               if line.startswith("FC ROOM EXPIRED ")]
    if ("FC ROOM LOST" in log or not samples or not rows
            or any(len(p) != 6 for p in rows)
            or any(len(s) != 4 or s[1] < 3 or s[2:] != (0, 0) for s in samples)
            or any(a[0] >= b[0] for a, b in zip(rows, rows[1:]))
            or any(not 0 < b[0]-a[0] <= 120 for a, b in zip(samples, samples[1:]))):
        raise RuntimeError("incomplete or occupied tower before timeout")
    if not host:
        if (expired or len(rows) != 1 or rows[0][1:] != (2, 0, 0, 12, 0)
                or not rows[0][0] <= samples[0][0] <= samples[-1][0] < draw):
            raise RuntimeError("visitor did not leave before the natural draw")
        return None
    if len(expired) != 1 or len(expired[0]) != 2 or expired[0][1] != 1:
        raise RuntimeError(f"expected one timeout, got {expired}")
    tick = expired[0][0]
    if (not draw - 120 <= tick <= draw + 150 or len(rows) not in (3, 4)
            or rows[0][1:] != (1, 0, 0, 12, 0)
            or rows[1][1:] != (2, 0, 0, 12, 0)
            or not rows[1][0] <= samples[0][0] < tick - 120
            or not tick - 75 <= samples[-1][0] < tick):
        raise RuntimeError("missing host observation across the silent interval")
    # Several updates in one display frame can merge both changes. Check
    # each observed state at its own tick, including the hunger transition.
    for t, *state in rows[1:]:
        if state != [2 if t < tick else 1, 0, 0, 12 if t < draw else 11, 0]:
            raise RuntimeError(f"inconsistent team state at {t}")
    for change in (tick, draw):
        if not any(change <= row[0] < change + 15 for row in rows):
            raise RuntimeError("missing team transition")
    if any(a[1:] == b[1:] for a, b in zip(rows, rows[1:])):
        raise RuntimeError("duplicate team transition")
    return tick


def check_team_tower(log, distance, host):
    """Require both players to be present across the natural draw and landing."""
    draw = 192600
    packs = [tuple(map(int, line.split()[2:])) for line in log.splitlines()
             if line.startswith("FC TEAM ")]
    samples = [tuple(map(int, line.split()[3:])) for line in log.splitlines()
               if line.startswith("FC ROOM LIVE ")]
    # The spawn tick is also a hunger tick (every 1800 ticks). The
    # visitor can first observe it in a slightly later network revision.
    expected = [(2, 0, 0, 12, 0), (2, 0, 0, 11, 0)]
    if host:
        expected.insert(0, (1, 0, 0, 12, 0))
    if ([p[1:] for p in packs] != expected or "FC ROOM LOST" in log
            or not packs[-2][0] < draw <= packs[-1][0] < draw + 60):
        raise RuntimeError(f"unexpected team during natural spawn {packs}")
    if (not samples or samples[0][0] >= draw or samples[-1][0] < draw + 120
            or any(not 0 < b[0]-a[0] <= 120 for a, b in zip(samples, samples[1:]))):
        raise RuntimeError("incomplete natural tower observation")
    far = distance == "far"
    seen = False
    for tick, nodes, bodies, plumes in samples:
        if nodes < 3 or bodies not in (0, 1) or plumes not in (0, 1):
            raise RuntimeError("invalid tower population")
        if not far or tick < draw:
            if bodies or plumes:
                raise RuntimeError(f"unexpected natural spawn at {tick}")
        elif tick >= draw + 120:
            if bodies or plumes != 1:
                raise RuntimeError(f"missing collection at {tick}")
        elif bodies == 1 and plumes == 0:
            seen = True
    if far and not seen:
        raise RuntimeError("missed the creature before collection")
    return samples[0][0], samples[-1][0]


def check_team_shore(log, first, *, leave=False, host=True):
    rows = [tuple(map(int, line.split()[2:])) for line in log.splitlines()
            if line.startswith("FC TEAM ")]
    if not rows or "FC ROOM LOST" in log or any(
            len(row) != 6 or row[1] not in (1, 2) or row[3:] != (0, 12, 0) for row in rows):
        raise RuntimeError(f"unexpected team at the beach: {rows}")
    # Filling exchanges one container. Direct mining keeps the empty
    # bucket and adds one loose water item to the shared inventory.
    expected = [1] if first == "fill" else [1, 2]
    if [r[2] for r in rows if r[1] == 2] != expected or rows[-1][2] != expected[-1]:
        raise RuntimeError(f"unexpected shore inventory: {rows}")
    # The room is still running when the visitor returns to their own island.
    # A host staying in the room must recover the slot with unchanged stock.
    seats = ([1] if host else []) + [2]*len(expected) + ([1] if host and leave else [])
    if [row[1] for row in rows] != seats or any(
            later[0] <= earlier[0] for earlier, later in zip(rows, rows[1:])):
        raise RuntimeError(f"unexpected shore seat history: {rows}")


def check_team_rack(log, *, leave=False, host=True):
    rows = [tuple(map(int, line.split()[2:])) for line in log.splitlines()
            if line.startswith("FC TEAM ")]
    if not rows or "FC ROOM LOST" in log or any(
            len(row) != 6 or row[1] not in (1, 2) or row[3] or row[4] not in (11, 12) or row[5]
            for row in rows):
        raise RuntimeError(f"unexpected party or vitals at rack: {rows}")
    changes = []
    for tick, players, count, *_ in rows:
        if players == 2 and (not changes or changes[-1][1] != count):
            changes.append((tick, count))
    expected = [949, 950] if leave and not host else [949, 950, 961]
    if ([count for _, count in changes] != expected or rows[-1][2] != expected[-1]
            or any(b[0] <= a[0] for a, b in zip(changes, changes[1:]))):
        raise RuntimeError(f"expected one mined and eleven withdrawn: {rows}")
    if leave and host and (rows[-1][1] != 1 or rows[-1][0] <= changes[-1][0]):
        raise RuntimeError("host did not reclaim the guest slot after the transfer")
    return [tick for tick, _ in changes[1:]]


def check_team_mining(log):
    rows = [tuple(map(int, line.split()[2:])) for line in log.splitlines()
            if line.startswith("FC TEAM ")]
    if not rows or "FC ROOM LOST" in log or any(
            len(row) != 6 or row[1] not in (1, 2) or row[3:] != (0, 12, 0) for row in rows):
        raise RuntimeError("unexpected mining party or vitals")
    full = [row for row in rows if row[1] == 2]
    if [row[2] for row in full] != [998, 999, 998, 999] or rows[-1][2] != 999:
        raise RuntimeError(f"expected guest dig, replace, host dig: {rows}")
    if any(b[0] <= a[0] for a, b in zip(full, full[1:])):
        raise RuntimeError("out of order shared mining updates")
    return [row[0] for row in full]


def check_rescue(log, players, host):
    rows = [tuple(map(int, line.split()[2:])) for line in log.splitlines()
            if line.startswith("FC TEAM ")]
    expected = [(18, 0, 6 if host else 12, 0), (0, 18, 10 if host else 12, int(host))]
    if (not rows or any(len(row) != 6 for row in rows) or "FC ROOM LOST" in log
            or [row[2:] for row in rows if row[1] == players] != expected
            or rows[-1][2:] != expected[-1] or not 390 <= rows[-1][0] <= 420):
        raise RuntimeError(f"missing or duplicated team rescue: {rows}")


def check_bounds(log, enabled, rejoin=False):
    events = [line for line in log.splitlines() if line in ("FC ROOM JOINED", "FC ROOM BOUNDS")]
    if events != (["FC ROOM JOINED", "FC ROOM BOUNDS"] if enabled else ["FC ROOM JOINED"]):
        raise RuntimeError(f"unexpected guest collision layout: {events}")
    resumed = [line for line in log.splitlines() if line in ("FC ROOM RESUMED", "FC ROOM RENEWED")]
    expected = ["FC ROOM RESUMED"] + (["FC ROOM RENEWED"] if enabled else []) if rejoin else []
    if resumed != expected:
        raise RuntimeError(f"unexpected rejoin collision layout: {resumed}")


def check_shoulder_frame(frame, expected):
    if len(frame) != 480 * 272 * 3:
        raise ValueError("incomplete guest placement frame")
    mint = bytes.fromhex("67eaab")
    warning = bytes.fromhex("ffdc80") * 4
    wire = sum(frame.startswith(mint, (480 * y + x) * 3)
               for y in range(40, 211) for x in range(145, 322))
    stripe = sum(frame.startswith(warning, (480 * y + 326) * 3) for y in range(205, 224))
    if (stripe != (19 if expected == "blocked" else 0)
            or not (wire >= 300 if expected == "clear" else wire == 0)):
        raise ValueError(f"{expected}: unexpected guest wire {wire}, warning {stripe}")
    return wire


def verify_shoulder_images(dest, clear, classic):
    ffmpeg = shutil.which("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("FFmpeg is required to verify the guest preview")
    for at, state in ((15, "idle"), (19, "clear" if clear or classic else "blocked"),
                      (23, "clear" if classic and not clear else "blocked")):
        image = dest / f"guest-{at}.png"
        frame = subprocess.check_output([ffmpeg, "-v", "error", "-i", image,
                                         "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                         "-f", "rawvideo", "-"])
        print(f"Guest {at}s {state}, {check_shoulder_frame(frame, state)} wire pixels")


def check_shoulder(log, clear):
    edits = [int(line.split()[3]) for line in log.splitlines() if line.startswith("FC ROOM EDITS ")]
    if edits != ([1, 2] if clear else [1]) or "FC ROOM LOST" in log:
        raise RuntimeError(f"unexpected guest placement: {edits}")


def save_folder(preview):
    return "FARCRAFT_PREVIEW" if preview else "FARCRAFT_DEV"


def check_variant(log, root, preview):
    lines = log.splitlines()
    for marker in ("FC PREVIEW QUADS", "FC EDIT AUTO"):
        if lines.count(marker) != int(preview):
            raise RuntimeError("unexpected room renderer")
    if any(line.startswith("FC INTERVALS ") for line in lines):
        raise RuntimeError("unexpected timing build in the room")
    if (root / save_folder(not preview)).exists():
        raise RuntimeError("room used the other build's save folder")


def main():
    parser = argparse.ArgumentParser()
    layouts = parser.add_mutually_exclusive_group()
    layouts.add_argument("--shoulder", choices=("blocked", "clear"),
                         help="guest aims at the corner of a host standing across a chunk boundary")
    parser.add_argument("--require-bounds", action="store_true",
                        help="check every initial guest negotiated the collision layout")
    parser.add_argument("--auto-peer", choices=("host", "guest"),
                        help="run the adaptive PPSSPP preview on one ordinary seat")
    parser.add_argument("--classic-room", choices=("host","guest"),
                        help="use a previous ordinary PBP for one seat and check fallback")
    layouts.add_argument("--team-landing", action="store_true",
                         help="four survivors arrive on five blocks and share a ration")
    layouts.add_argument("--team-tower", choices=("near", "far"),
                         help="observe the same night stream with a guest four or eight cells away")
    layouts.add_argument("--team-shore", choices=("fill", "mine"),
                         help="two players try to collect one sea cell, named action first")
    layouts.add_argument("--team-wagon", action="store_true", help="hold L as a loaded wagon moves off the aimed rail")
    layouts.add_argument("--team-rack", action="store_true", help="mine while the host uses a live chest")
    layouts.add_argument("--team-mining", action="store_true", help="two miners share one empty slot")
    layouts.add_argument("--team-rescue", action="store_true", help="drown and respawn the host by camp")
    layouts.add_argument("--team", action="store_true", help="craft and consume one shared ration")
    layouts.add_argument("--foundry", action="store_true")
    layouts.add_argument("--joint", action="store_true", help="four builders work on the same wall")
    layouts.add_argument("--stride", action="store_true", help="move and turn through two-layer builds")
    layouts.add_argument("--turn", action="store_true", help="four builders turn across a face boundary")
    layouts.add_argument("--same", action="store_true", help="four builders target the same face")
    layouts.add_argument("--stock-drain", action="store_true", help="hold L while a pipe empties into a chest")
    layouts.add_argument("--stock", action="store_true", help="guests try to empty and mine stocked chests")
    layouts.add_argument("--ride", action="store_true", help="join a moving passenger cart and verify all world bytes")
    layouts.add_argument("--rejoin", action="store_true", help="host leaves and opens the same island again")
    layouts.add_argument("--cancel", action="store_true", help="cancel with START while the guest is loading")
    layouts.add_argument("--choose", action="store_true", help="second host joins discovery later")
    parser.add_argument("--loss", type=int, default=0, choices=range(0, 21))
    parser.add_argument("--cart-motion", choices=("step", "smooth"),
                        help="check the guest's display for every frame of --ride")
    parser.add_argument("--cart-long", action="store_true",
                        help="travel far enough to leave a stationary guest behind")
    parser.add_argument("--cart-rejoin", action="store_true",
                        help="close and reopen the host room during a two-player ride")
    parser.add_argument("--shore-water", choices=("basic", "flow"),
                        help="set the host water display before entering a shared shore island")
    parser.add_argument("--tower-leave", type=float, metavar="SECONDS",
                        help="leave --team-tower near before the draw to check when the slot expires")
    parser.add_argument("--shore-leave", action="store_true",
                        help="exit --team-shore after collection and wait for the host to recover the slot")
    parser.add_argument("--rack-leave", action="store_true",
                        help="leave --team-rack after mining, before the host confirms")
    parser.add_argument("--cart-frames", action="store_true",
                        help="also capture the guest view at 10 Hz for six seconds")
    parser.add_argument("--players", type=int, choices=(2, 3, 4), default=2)
    parser.add_argument("--delay-ms", type=int, choices=range(0, 201), default=0)
    parser.add_argument("--transfer", choices=("classic", "packed", "paced", "auto"),
                        help="measure snapshot traffic in a local foundry or ride recording")
    parser.add_argument("--legacy-peer", choices=("host", "guest"),
                        help="use the classic PBP on one endpoint of an auto transfer")
    parser.add_argument("--normal-load", choices=("full", "reuse"),
                        help="compare regular --foundry or --cancel builds without tracing snapshots")
    parser.add_argument("--rows", action="store_true", help="poll the link between rows of distant terrain")
    parser.add_argument("--reuse", action="store_true", help="retain unedited guest terrain on initial join")
    parser.add_argument("--minute", action="store_true",
                        help="observe at least 3600 common ticks in the four-player foundry")
    parser.add_argument("--exact", action="store_true", help="compare all edited cells and simulation bytes")
    options = parser.parse_args()
    options.stock |= options.stock_drain
    if options.shore_leave and not options.team_shore:
        parser.error("--shore-leave requires --team-shore")
    if options.rack_leave and not options.team_rack:
        parser.error("--rack-leave requires --team-rack")
    if options.tower_leave is not None and (options.team_tower != "near" or not 15.8 <= options.tower_leave <= 18.6):
        parser.error("--tower-leave requires --team-tower near and a time from 15.8 to 18.6")
    if options.team_landing and options.players != 4:
        parser.error("--team-landing requires four players")
    if options.team_tower and options.players != 2:
        parser.error("--team-tower requires a host and a guest")
    if (options.team_mining or options.team_rack or options.team_shore or options.team_wagon) and options.players != 2:
        parser.error("--team-mining, --team-rack, --team-wagon and --team-shore require two players")
    team_args = team_fixture_args(options)
    options.team |= bool(team_args)
    if options.team and options.exact:
        parser.error("--team uses the ordinary PBP and a manual save")
    if options.rows and not options.reuse:
        parser.error("--rows requires --reuse")
    if options.reuse and not (options.transfer or (options.cancel and options.rows)):
        parser.error("--reuse requires --transfer or --cancel --rows")
    if options.legacy_peer and (options.transfer != "auto" or options.reuse):
        parser.error("--legacy-peer requires --transfer auto without --reuse")
    if options.transfer:
        if not (options.foundry or options.ride):
            parser.error("--transfer requires --foundry or --ride")
        options.exact = True
    if options.minute and (not options.foundry or options.players != 4):
        parser.error("--minute requires --foundry --players 4")
    if options.cart_long and (not options.ride or not options.cart_motion or options.players != 2 or options.cart_rejoin):
        parser.error("--cart-long requires --ride --cart-motion and two players without --cart-rejoin")
    if options.normal_load and (not (options.foundry or options.cancel) or options.minute or options.exact or options.reuse):
        parser.error("--normal-load requires --foundry or --cancel without tracing")
    if options.cart_rejoin and (not options.ride or not options.cart_motion or options.players != 2):
        parser.error("--cart-rejoin requires --ride --cart-motion and two players")
    extra = 60 if options.minute else 10 if options.cart_rejoin else 0
    options.joint |= options.same or options.turn or options.stride
    fixture = "ride" if options.ride else "foundry" if options.foundry else None
    if options.joint:
        if options.players != 4:
            parser.error("--joint, --turn, --stride and --same require --players 4")
        fixture = "joint"
    if options.stock:
        fixture = "stock"
    if options.shoulder:
        if not (options.require_bounds or options.classic_room):
            parser.error("--shoulder requires --require-bounds or --classic-room")
        if options.players != 2 or options.exact:
            parser.error("--shoulder requires two ordinary players")
        fixture = "shoulder"
    if options.team:
        fixture = "foundry" if options.team_rack else "team"
        if options.team_tower:
            fixture = "natural_trap"
    if options.cart_frames and not options.cart_motion:
        parser.error("--cart-frames requires --cart-motion")
    if options.cart_motion and not options.ride:
        parser.error("--cart-motion requires --ride")
    if options.ride or options.joint or options.stock or options.minute:
        options.exact = True
    if options.exact and not fixture:
        parser.error("--exact requires --foundry, --joint, --stock or --ride")
    folder = "trace-ppsspp" if options.exact or (options.cancel and not options.normal_load) else "demo-ppsspp"
    if (options.require_bounds or options.classic_room) and folder != "demo-ppsspp":
        parser.error("collision layout checks use the ordinary PBP")
    if options.require_bounds and options.classic_room:
        parser.error("a classic PBP cannot negotiate collision bounds")
    if options.transfer in ("packed", "paced", "auto"):
        folder += "-" + options.transfer
    if options.reuse:
        folder += "-reuse"
    if options.rows:
        folder += "-rows"
    if options.stride:
        folder += "-stride"
    if options.shore_water and (not options.team_shore or folder != "demo-ppsspp"
                               or options.legacy_peer or options.auto_peer):
        parser.error("--shore-water requires --team-shore with two normal PBPs")
    pbp = ROOT / "build" / folder / "EBOOT.PBP"
    if not pbp.is_file():
        parser.error(f"build {folder} first")
    legacy_pbp = ROOT / "build/trace-ppsspp/EBOOT.PBP"
    if options.legacy_peer and not legacy_pbp.is_file():
        parser.error("build trace-ppsspp first")
    if options.auto_peer:
        if folder != "demo-ppsspp" or options.classic_room or options.legacy_peer:
            parser.error("--auto-peer uses uninstrumented builds without a legacy peer")
        preview_pbp = ROOT / "build/preview-ppsspp-auto/EBOOT.PBP"
        if not preview_pbp.is_file():
            parser.error("build the adaptive PPSSPP preview first")
    if options.classic_room:
        folder = "demo-ppsspp-fct2" if options.team_mining else "demo-ppsspp-classic"
        legacy_pbp = ROOT / "build" / folder / "EBOOT.PBP"
        if not legacy_pbp.is_file() or legacy_pbp.read_bytes() == pbp.read_bytes():
            parser.error(f"provide a distinct previous PBP in build/{folder}")
    roles = ("host", "guest", "scout", "pilot")[:options.players]
    if (options.choose or options.rejoin or options.cancel) and options.players != 2:
        parser.error("--choose, --rejoin and --cancel have fixed player counts")
    if options.choose:
        roles=("host","guest","harbor")
    # The same 30 emulated seconds can cost several minutes with software
    # rendering and simultaneous host builds. Keep the in-game duration fixed.
    limit = (180 + 6 * extra if fixture or options.rejoin or options.cancel else 90) * len(roles)
    if {line.split(":")[0].strip() for line in Path("/proc/net/dev").read_text().splitlines()[2:]} != {"lo"}:
        raise RuntimeError("use unshare --user --map-root-user --net with a private loopback")
    os.umask(0o077)
    subprocess.run(["ip", "link", "set", "lo", "up"], check=True)
    dest = ROOT / "results/screenshots" / f"adhoc-{secrets.token_hex(4)}"
    dest.mkdir(parents=True)
    print(dest, flush=True)
    with TemporaryDirectory(dir=LOCAL) as tmp:
        if options.auto_peer:
            # Pin both packages for this run, including while other builds finish.
            def checked_copy(source, name):
                data = source.read_bytes()
                print(name, hashlib.sha256(data).hexdigest(), flush=True)
                local = Path(tmp) / name / "EBOOT.PBP"
                local.parent.mkdir()
                local.write_bytes(data)
                return local
            pbp = checked_copy(pbp, "ordinary")
            preview_pbp = checked_copy(preview_pbp, "adaptive")
        sync = Path(tmp) / "timing"
        sync.write_bytes(bytes(4096))
        processes = []
        try:
            for i, role in enumerate(roles, 1):
                mem = Path(tmp) / role
                (mem / "PSP").mkdir(parents=True)
                screens = ",".join(f"{t}:{dest}/{role}-{t}.png" for t in [7, 10, 12, 14, 16, 19])
                keys = "2.8:8:0.1,3.2:32768:0.1,9.8:64:0.15,10.2:16384:0.35,10.8:512:0.15" if i == 1 else (
                    "2.8:8:0.1,3.2:4096:0.1,7.5:16384:0.15,11.4:64:0.15,11.8:16384:0.49,12.5:32:0.15,12.9:512:0.16")
                if i > 2:
                    keys = "2.8:8:0.1,3.2:4096:0.1,7.5:16384:0.15,12:4096:0.22"
                if options.choose:
                    if role == "host":
                        keys = "2.8:8:0.1,3.2:32768:0.1"
                    elif role == "harbor":
                        keys = "4.3:8:0.1,4.8:32768:0.1,12.8:64:0.15,13.2:16384:0.35,13.8:512:0.15"
                    else:
                        keys = ("2.8:8:0.1,3.2:4096:0.1,9.6:64:0.15,10.5:16384:0.15,"
                                "14.4:64:0.15,14.8:16384:0.49,15.5:32:0.15,15.9:512:0.16")
                    keys += ",19.4:8:0.12,23:16:0.1,23.4:16384:0.1"
                else:
                    keys += ",16.4:8:0.12,20:16:0.1,20.4:16384:0.1"
                if fixture:
                    if i==1:
                        path=mem / "PSP" / save_folder(role == options.auto_peer)
                        path.mkdir()
                        args = (["--seated"] if options.ride else ["--stride"] if options.stride
                                else ["--same"] if options.same else ["--turn"] if options.turn else [])
                        if options.shoulder == "clear":
                            args.append("--clear")
                        args.extend(team_args)
                        if options.stock_drain:
                            args.append("--drain")
                        if options.cart_long:
                            args.insert(0, "--long")
                        subprocess.run([ROOT / "engine/target/release/examples" / fixture, *args,
                                        path / "C.FCS"], check=True)
                        keys="2.8:8:0.1,3.1:64:0.1,3.4:64:0.1,3.7:64:0.1,4:64:0.1,4.3:32:0.1,4.6:16384:0.1,4.9:16384:0.1,8.4:8:0.1,8.8:8:0.1,9.2:32768:0.1"
                    else:
                        keys="8.8:8:0.1,9.2:4096:0.1,14:16384:0.15,18:256:0.3"
                    if options.cart_rejoin and role == "host":
                        keys += ",20.5:8:0.1,26.5:32768:0.1"
                    if options.shoulder and role == "guest":
                        keys = "8.8:8:0.1,9.2:4096:0.1,14:16384:0.15,17:64:0.12,20:512:0.12"
                    if options.stock and role != "host":
                        mine = "19.2:256:3.0" if options.stock_drain else "20.5:256:0.11"
                        keys = ("8.8:8:0.1,9.2:4096:0.1,14:16384:0.15,17.3:64:0.12,"
                                f"18.5:16:0.17,{mine}")
                    if options.joint:
                        if role != "host":
                            keys = "8.8:8:0.1,9.2:4096:0.1,14:16384:0.15"
                        if options.stride:
                            keys += (",17.3:64:0.12,18.3:8704:0.29,19.5:33024:0.29,"
                                     "20.5:32:0.12,21.5:8704:0.29")
                        elif options.turn:
                            # CIRCLE + R crosses the boundary on the first press.
                            # The second press turns within the confirmed column.
                            keys += (",17.3:64:0.12,18.3:8704:0.10,19.4:8704:0.07,"
                                     "20.4:256:0.11,21.2:32:0.12,22.0:512:0.11")
                        else:
                            keys += ",17.3:64:0.12,18.3:512:0.11,19.5:256:0.11,20.5:32:0.12,21.5:512:0.11"
                    if not options.team:
                        keys += f",{24+extra}:8:0.1,{28+extra}:16:0.1,{28+extra}.4:16384:0.1"
                    moments = [16, 19, 20, 23] if options.joint else [13, 15, 19, 23]
                    if options.stock_drain:
                        moments = [15, 19, 20, 21, 22, 23]
                    if options.cart_long:
                        moments = [17, 19, 20, 21, 22, 23]
                    if options.cart_rejoin:
                        moments = [19, 22, 25, 27.5, 30, 33]
                    if options.minute:
                        moments = [13, 19, 43, 63, 83]
                    if options.turn:
                        moments = [18, 19, 20, 21, 23]
                    screens = ",".join(f"{t}:{dest}/{role}-{t}.png" for t in moments)
                if options.team:
                    # Enter shared survival through the ordinary menu.
                    if role == "host":
                        if options.team_shore:
                            keys += ",18.25:512:0.12" if options.team_shore == "fill" else ",18.65:512:0.12"
                        elif options.team_rack:
                            keys += (",17:1:0.12,17.45:512:0.12,19.32:16384:0.12,19.8:64:0.12,"
                                     "20.2:512:0.12,20.6:16384:0.31,21.95:64:0.12,23:8192:0.12")
                        elif options.team_mining:
                            keys += ",18.45:256:3.75"
                        keys += (",24:8:0.1,24.5:64:0.1,24.8:64:0.1,25.1:64:0.1,"
                                 "25.5:16384:0.1,26.5:8:0.1,27:8:0.1")
                    else:
                        keys = ("7.5:8:0.1,7.8:64:0.1,8.1:4096:0.1,8.4:16:0.1,9.2:4096:0.1,"
                                "14:16384:0.15")
                        if options.team_shore:
                            keys += ",16.55:64:0.12,16.95:16384:0.45,18:256:0.46"
                        elif options.team_wagon:
                            keys += ",17:64:0.12,18.22:256:1.35"
                        elif options.team_rack:
                            keys += ",17:64:0.12,17.45:128:0.12,18:256:1.2"
                        elif options.team_mining:
                            keys += ",17:64:0.12,17.45:128:0.12,18:256:1.65,20.15:512:0.12"
                        elif not options.team_rescue and not options.team_tower:
                            keys += (",17:64:0.12,17.5:1:0.12,18:256:0.12,18.4:512:0.12,"
                                     "18.8:512:0.12,19.2:512:0.12,19.6:64:0.12,20:8:0.12,"
                                     "21:16384:0.12,22:512:0.12")
                        leave = options.tower_leave or (19.8 if options.rack_leave or options.shore_leave else 24)
                        keys += f",{leave}:8:0.1"
                    keys += ",28:16:0.1,28.4:16384:0.1"
                    moments = [9, 13, 16, 19.9, 20.5, 23, 26]
                    if options.team_shore:
                        moments = [17.75, 18.2, 18.52, 18.95, 20.2, 23, 26]
                    elif options.team_rack:
                        moments = [16.85, 17.8, 19.18, 19.6, 20.46, 20.85, 21.7, 22.08, 22.6, 23.5, 26]
                    elif options.team_mining:
                        moments = [17.85, 18.67, 19.5, 20.55, 21.5, 23, 26]
                    screens = ",".join(f"{t}:{dest}/{role}-{t}.png" for t in moments)
                if options.shore_water and role == "host":
                    if options.shore_water == "flow":
                        # Select FLOW in the camera menu, then load the island as usual.
                        keys = keys.replace("3.4:64:0.1,", "3.4:64:0.1,3.55:1:0.1,", 1)
                    screens += f",3.675:{dest}/initial.png,8.66:{dest}/solo.png,25:{dest}/returned.png"
                if options.team_tower:
                    screens += "".join(f",{16.71+n/15:.3f}:{dest}/{role}-tower-{n:03}.png" for n in range(90))
                if options.team_wagon and role == "guest":
                    screens += "".join(f",{17.65+n/30:.4f}:{dest}/wagon-{n:03}.png" for n in range(60))
                if options.team_shore:
                    screens += "".join(f",{17.61+n/20:.2f}:{dest}/{role}-sea-{n:02}.png" for n in range(40))
                if options.team_rack and role == "host":
                    screens += "".join(f",{16.81+n/15:.3f}:{dest}/bin-{n:03}.png" for n in range(105))
                if options.team_mining:
                    screens += "".join(f",{17.81+n/15:.3f}:{dest}/{role}-dig-{n:02}.png" for n in range(72))
                if options.cart_frames and role == "guest":
                    # Offset from the four existing screenshots, including t=19.
                    screens += "".join(f",{17.05+n/10:.2f}:{dest}/ride-{n:02}.png" for n in range(60))
                if options.cancel:
                    early = options.reuse or options.normal_load == "reuse"
                    cancel_at = 7.68 if early else 8.6
                    keys = ("2.8:8:0.1,3.2:32768:0.1,12.3:8:0.12" if role == "host" else
                            f"2.8:8:0.1,3.2:4096:0.1,7.5:16384:0.15,{cancel_at}:8:0.12")
                    keys += ",14:16:0.1,14.4:16384:0.1"
                    moments = (7, 7.65, 8.4, 9, 12) if early else (7, 8.4, 9, 12)
                    screens = ",".join(f"{t}:{dest}/{role}-{t}.png" for t in moments)
                if options.rejoin:
                    # Host leaves after the first edit and returns after the guest
                    # has exhausted its 3-second silence deadline.
                    if role=="host":
                        keys=("2.8:8:0.1,3.2:32768:0.1,9.8:64:0.15,10.2:16384:0.35,10.8:512:0.15,"
                              "12:8:0.12,16.8:32768:0.12")
                    else:
                        keys=("2.8:8:0.1,3.2:4096:0.1,7.5:16384:0.15,22:64:0.15,22.4:16384:0.49,"
                              "23.1:32:0.15,23.5:512:0.16")
                    keys+=",25.4:8:0.12,29:16:0.1,29.4:16384:0.1"
                    screens=",".join(f"{t}:{dest}/{role}-{t}.png" for t in [11,16,21,25])
                duration = 31 if options.rejoin else (30 + extra) if fixture else 25 if options.choose else 22
                args = [LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
                        f"--instance={i}", f"--sync-file={sync}", f"--sync-count={len(roles)}",
                        "--port-offset=14000", f"--memstick={mem}", f"--press={keys}",
                        f"--screenshot-at={screens}", f"--timeout-emulated={duration}",f"--adhoc-loss={options.loss}", f"--adhoc-delay={options.delay_ms}", f"--timeout-wall={limit}"]
                if i == 1:
                    args.append("--adhoc-server")
                package = legacy_pbp if role in (options.legacy_peer, options.classic_room) else pbp
                args.append(preview_pbp if role == options.auto_peer else package)
                with (dest / f"{role}.log").open("wb") as log:
                    processes.append(subprocess.Popen(args, cwd=mem, env=dict(os.environ, HOME=str(mem)),
                                                   stdout=log, stderr=subprocess.STDOUT))
            codes = [p.wait(timeout=limit+20) for p in processes]
        finally:
            for process in processes:
                if process.poll() is None:
                    process.terminate()
                    process.wait(timeout=10)
        flows, worlds, plan = [], [], []
        rides = []
        meals = 0
        landing_logs = []
        tower_expiry = None
        for role in roles:
            log = (dest / f"{role}.log").read_text(errors="replace")
            if options.auto_peer:
                check_variant(log, Path(tmp) / role / "PSP", role == options.auto_peer)
            if "TIMEOUT" in log.splitlines():
                raise TimeoutError(f"{role} exceeded the PPSSPP wall time limit")
            print(role, [s for s in log.splitlines()
                         if s.startswith("FC ") and not s.startswith(("FC DATA ", "FC ROLL ")) and not (fixture and s.startswith("FC ROOM EDITS "))
                         and not (options.minute and s.startswith("FC ROOM LIVE "))],
                  flush=True)
            if options.rejoin:
                if role == "host":
                    if log.count("FC ROOM ARRIVAL")!=2 or log.count("FC ROOM END")!=2:
                        raise RuntimeError("host did not welcome the returning player")
                else:
                    cursor=0
                    for event in ("JOINED","EDITS 1","LOST","RESUMED","EDITS 2","END"):
                        pos=log.find(f"FC ROOM {event}",cursor)
                        if pos<0:
                            raise RuntimeError(f"missing recovery event {event}")
                        cursor=pos+1
            if options.choose and role == "host":
                if "FC ROOM ARRIVAL" in log or "FC ROOM END 0 EDITS 0" not in log or "FC EXIT" not in log:
                    raise RuntimeError("unselected host received a guest or failed to close")
                continue
            if options.choose and role == "guest" and "FC ROOM PICK 2 OF 2" not in log:
                raise RuntimeError("guest did not select the second host")
            arrivals = 1 if options.choose else len(roles) - 1
            if role in ("host", "harbor") and log.count("FC ROOM ARRIVAL") < arrivals:
                raise RuntimeError("missing players")
            if role not in ("host","harbor") and "FC ROOM JOINED" not in log:
                raise RuntimeError(f"{role} never received a world")
            if options.team_mining and role != "host":
                check_bounds(log, True)
                if log.count("FC ROOM MINING") != int(options.classic_room is None):
                    raise RuntimeError("unexpected mining layout")
            elif (options.require_bounds or options.classic_room) and role not in ("host", "harbor"):
                check_bounds(log, options.classic_room not in ("host", role), options.rejoin)
            if options.transfer and role == "host":
                mode = "classic" if options.legacy_peer == "host" else options.transfer
                one_classic = options.legacy_peer == "guest" and len(roles) == 2
                for requests, replies, packed, size in host_traffic(
                        log, mode, legacy_guest=one_classic, rejoin=options.cart_rejoin):
                    print(f"Host processed {requests} requests, {replies} replies ({packed} packed), {size} bytes")
            if options.transfer == "auto" and role != "host":
                if role == options.legacy_peer:
                    if "FC DELTAS " in log:
                        raise RuntimeError("expected a classic guest build")
                else:
                    deltas = verified_deltas(log, capable=options.legacy_peer != "host")
                    print(f"{role} applied {deltas} packed updates", flush=True)
            if options.normal_load and any(event in log for event in ("FC FINAL ", "FC WIRE ", "FC ROOM LOST")):
                raise RuntimeError("expected a regular uninterrupted room")
            if (options.transfer or options.normal_load) and role != "host" and not options.cancel:
                warm = options.normal_load == "reuse"
                if options.reuse or warm:
                    print(f"{role} kept {retained_chunks(log)} of 169 chunks")
                elif "FC RETAIN " in log:
                    raise RuntimeError("unexpected retained terrain in baseline")
                if log.count("FC ROWS READY") != int(options.rows or warm):
                    raise RuntimeError("unexpected far terrain loading mode")
                wait, load, total = initial_presentation(log)
                print(f"{role} first state {wait} us, load to swap {load} us, total {total} us")
                span, updates = check_initial_load(log, enforce_limit=warm)
                print(f"{role} initial snapshot to first observation: {span} host ticks, "
                      f"{updates} updates, 120-tick criterion: {'pass' if span <= 120 else 'fail'}")
            if options.cart_rejoin and role == "guest":
                last, held, first = ride_return(log)
                print(f"Guest held tick {last} for {held} disconnected frames, resumed at {first}", flush=True)
            if options.cart_motion and role != "host":
                if options.cart_long:
                    print("Guest changed chunks", follow_cart(log), flush=True)
                rides.append((role, log))
            if options.cancel and role == "guest":
                check_cancellation(log, reused=options.reuse or options.normal_load == "reuse",
                                   traced=not options.normal_load)
            co_build = not fixture and not options.cancel
            if "FC EXIT" not in log or "FC ROOM END" not in log or (co_build and "FC ROOM EDITS 2" not in log):
                raise RuntimeError("room or co-build not confirmed")
            if options.shoulder:
                check_shoulder(log, options.shoulder == "clear")
                continue
            if options.team:
                if options.tower_leave is not None:
                    tick = check_tower_leave(log, host=role == "host")
                    if role == "host":
                        tower_expiry = tick
                        print("Host timed out the tower visitor at", tick, flush=True)
                elif options.team_tower:
                    ticks = check_team_tower(log, options.team_tower, role == "host")
                    print(role, "observed the natural spawn window", ticks, flush=True)
                elif options.team_wagon:
                    rows = [tuple(map(int, line.split()[2:])) for line in log.splitlines()
                            if line.startswith("FC TEAM ")]
                    if ([r[1:] for r in rows] != [(p, 0, 0, 12, 0) for p in ([1, 2] if role == "host" else [2])]
                            or "FC ROOM LOST" in log):
                        raise RuntimeError(f"unexpected shared stock during wagon departure: {rows}")
                elif options.team_shore:
                    check_team_shore(log, options.team_shore, leave=options.shore_leave, host=role == "host")
                elif options.team_rack:
                    events = check_team_rack(log, leave=options.rack_leave, host=role == "host")
                    print(role, "shared rack ticks", events)
                elif options.team_mining:
                    print(role, "shared mining ticks", check_team_mining(log))
                elif options.team_rescue:
                    check_rescue(log, len(roles), role == "host")
                else:
                    meals += check_team(log, len(roles), role == "host")
                    if options.team_landing and role != "host":
                        landing_logs.append(log)
                directory = Path(tmp) / role / "PSP" / save_folder(role == options.auto_peer)
                if role == "host":
                    extra = list(map(str, events)) if options.team_rack else []
                    if tower_expiry is not None:
                        extra.extend(["--expiry", str(tower_expiry)])
                    if options.rack_leave or options.shore_leave:
                        extra.append("--lost")
                    subprocess.run([ROOT / "engine/target/release/examples" / fixture, *team_args,
                                    directory / "C.FCS", directory / "D.FCS", *extra], check=True)
                elif list(directory.glob("*.FCS")):
                    raise RuntimeError("guest saved a visiting world")
                continue
            if options.minute:
                if role != "host":
                    check_initial_load(log)
                joins = "FC ROOM ARRIVAL" if role == "host" else "FC ROOM JOINED"
                if log.count(joins) != (3 if role == "host" else 1) or "FC ROOM LOST" in log:
                    raise RuntimeError("the four-player room was interrupted")
            if fixture:
                flows.append([list(map(int,line.split()[3:])) for line in log.splitlines() if line.startswith("FC ROOM LIVE ")])
                # LIVE counts wildlife too. Verify the cars by comparing the
                # complete simulation with the replay at the same tick.
                if options.stock and role == "host":
                    if options.stock_drain:
                        holds = check_pipe_holds(log, len(roles) - 1)
                        print(f"Guest L holds on loaded then empty pipes {holds}", flush=True)
                    else:
                        attempts = check_stock_presses(log, len(roles) - 1)
                        print(f"Stocked chests, guest attempts {attempts}", flush=True)
                if options.joint:
                    rows = (stride_holds(log, role == "host") if options.stride else
                            joint_strokes(log, role == "host", options.same, options.turn))
                    if rows:
                        plan = rows
                        starts = [row[::2] for row in plan] if options.stride else plan
                        if options.stride:
                            print(f"Moving holds by seat {plan}", flush=True)
                        spans = [max(group) - min(group) for group in zip(*starts)]
                        print(f"Host tick spans per stroke {spans}", flush=True)
                    flows[-1] = [list(map(int, line.split()[2:])) for line in log.splitlines()
                                 if line.startswith("FC STAGE ")]
                    if len(flows[-1]) != log.count("FC ROOM EDITS "):
                        raise RuntimeError("missing wall observations")
                elif not flows[-1]:
                    raise RuntimeError("incomplete world updates")
                if options.exact:
                    if options.cart_rejoin and role == "host":
                        worlds.extend(ride_host_sessions(log))
                    else:
                        worlds.append(read_worlds(log, flows[-1]))
                    if options.joint:
                        for tick, n in flows[-1]:
                            if int.from_bytes(worlds[-1][tick][13:17], "little") != n:
                                raise RuntimeError("wrong wall size in trace")
        if options.shoulder:
            verify_shoulder_images(dest, options.shoulder == "clear", options.classic_room is not None)
        if options.team_mining:
            verify_miners(dest, options.classic_room is not None)
            print("Guest replaced basalt, host took the final slot, no guest saves")
        elif options.team_tower:
            expected = "far" if tower_expiry is not None and tower_expiry <= 192600 else options.team_tower
            print("Tower crossing", verify_tower_frames(dest, expected))
            print("Verified tower and host save, no guest saves")
        elif options.team_wagon:
            raw = subprocess.check_output(["ffmpeg", "-v", "error", "-threads", "1",
                                           "-i", dest / "wagon-%03d.png",
                                           "-vf", "crop=480:272:0:0", "-pix_fmt", "rgb24",
                                           "-f", "rawvideo", "-"], timeout=45)
            print("Guest saw wagon at samples", check_wagon_frames(raw))
            size = 480*272*3
            for i in range(0, len(raw), size):
                check_room_status(raw[i:i+size], 99, True, players=2)
            print("Loaded wagon crossed the guest's aim, track intact, no guest saves")
        elif options.team_shore:
            verify_team_shore(dest, options.team_shore)
            if options.shore_water:
                from check_shallows import check_water_menu, water_rgb
                flow = options.shore_water == "flow"
                check_water_menu(water_rgb(dest / "initial.png"), creative=True, flow=flow)
                check_water_menu(water_rgb(dest / "returned.png"), creative=False, flow=flow)
                check_shore_water(water_rgb(dest / "solo.png"), water_rgb(dest / "host-sea-00.png"), flow)
            print("One sea cell collected by", options.team_shore, "no guest saves")
        elif options.team_rack:
            verify_team_rack(dest)
            print("Guest mined once, host withdrew eleven once, no guest saves")
        elif options.team_rescue:
            print("One host rescue, shared recovery of 18 items pending, no guest saves")
        elif options.team:
            if options.team_landing:
                print("Guest offsets", check_landings(landing_logs))
                verify_landing_views(dest, roles)
            if meals != 1:
                raise RuntimeError(f"one ration fed {meals} players")
            print("One ration consumed by one guest, no guest saves")
        if options.foundry:
            validate_flows(flows)
        if options.exact:
            validate_worlds(worlds, fixture, plan, options.same, options.turn, options.stride, options.cart_long, options.stock_drain)
        # A transfer can deliver every world byte correctly but too slowly
        # for animation. Always report the world comparison first.
        for role, log in rides:
            n, part, held, before, after = cart_motion(log, options.cart_motion, options.cart_long)
            print(f"{role} displayed {n} frames, {part} partial, {held} changed on repeated ticks, "
                  f"steps of at least 1 m: {before} confirmed, {after} drawn", flush=True)
        if options.minute:
            start, end = continuous_window(flows, 60)
            print(f"Common simulation from tick {start} through {end}, {end-start} ticks")
        if options.cart_frames:
            frames = [(dest / f"ride-{n:02}.png").read_bytes() for n in range(60)]
            if any(not frame.startswith(b"\x89PNG") for frame in frames) or len(set(frames)) < 2:
                raise RuntimeError("missing or stale ride pictures")
        if any(codes):
            raise RuntimeError(codes)


if __name__ == "__main__":
    main()
