"""Parse the per-run stdout protocol shared by the two PSP probes."""
import math
from statistics import median

# These experiments can predict a first patch or a queued patch.
CROSSING_MODES = ("splice-cross", "splice-fused", "splice-crest", "splice-arrival",
                  "splice-next", "splice-arrival-crest", "splice-next-crest", "splice-perimeter", "splice-neighbors", "splice-corners", "splice-slopes", "splice-slide", "splice-prefix", "splice-early", "splice-xz", "splice-quads")

FIELDS = ("frames", "elapsed_us", "free_bytes", "largest_bytes", "cpu_mhz", "bus_mhz",
          "battery_pct", "external_power", "charging", "temperature_c")


GE_FIELDS = ("vertices", "triangles", "faces", "draw_calls", "display_list_bytes",
             "recorded_list_bytes", "vertex_bytes", "index_bytes", "vram_bytes",
             "texture_bytes", "mesh_us", "cpu_us", "ge_wait_us", "vblank_us")


def cadence(data):
    """Account for measured waits without treating time outside VBlank as a new FPS."""
    frames = data["frames"]
    blanks = data["vblanks"]
    single_or_more = blanks - data["missed_vblanks"]
    active = data["elapsed_us"] - data["vblank_us"]
    if (frames <= 0 or blanks < 0 or not 0 <= single_or_more <= min(frames, blanks)
            or not 0 <= active <= data["elapsed_us"]):
        raise ValueError("inconsistent cadence counters")
    return {
        "outside_vblank_wait_ms": active / frames / 1000,
        "mean_over_budget_ms": (active / frames - 1_000_000 / 59.94) / 1000,
        "swaps_without_vblank": frames - single_or_more,
        "one_vblank_per_swap": frames == blanks == single_or_more,
    }


def postwait_metrics(text, frames):
    """Count publications after the fence, including partial follow-up work."""
    samples = [row.split()[2:] for row in text.splitlines() if row.startswith("FC POSTWAIT ")]
    if len(samples) != 1 or len(samples[0]) != 4:
        raise ValueError("missing or duplicate postwait measurement")
    published, steps, complete, us = map(int, samples[0])
    if (not 0 <= complete <= published <= frames or not complete <= steps <= 7 * published
            or us < 0 or (published == 0) != (us == 0)):
        raise ValueError("invalid postwait measurement")
    return dict(postwait_publications=published, postwait_steps=steps,
                postwait_completed=complete, postwait_us=us)


FRAME_FIELDS = ("index", "vblanks", "before_wait_us", "after_wait_us", "ge_wait_us", "vblank_us",
                "sim_us", "survey_us", "meshing_us", "lod_us", "submit_us",
                "faces", "vertices", "calls", "fallback", "pending")


LOD_FIELDS = ("horizon_us", "moved", "published", "rebuilt", "mask_changes", "deferred")


def frame_timeline(rows, samples, summary, *, preload=None, anticipatory=False):
    """Match ordered PPSSPP frame samples to the independent per-run counters."""
    if not rows or len(rows) != len(samples):
        raise ValueError("missing flight timeline")
    # Older captures lack the extra clock read and the PRELOAD record.
    fields = FRAME_FIELDS if preload is None else FRAME_FIELDS + LOD_FIELDS
    guard = "guard_us" in summary
    if guard:
        if preload is None:
            raise ValueError("missing preload for guard timing")
        fields += ("guard_us",)
    trace = []
    for i, (row, duration) in enumerate(zip(rows, samples, strict=True)):
        entry = dict(zip(fields, map(int, row), strict=True))
        if entry["index"] != i or min(entry.values()) < 0:
            raise ValueError("invalid flight frame")
        if preload is not None:
            if (entry["horizon_us"] > entry["lod_us"] or entry["moved"] > 1
                    or entry["published"] > 1):
                raise ValueError("invalid horizon frame")
            entry["marks_us"] = entry["lod_us"] - entry["horizon_us"]
        phases = sum(entry[k] for k in ("sim_us", "survey_us", "meshing_us", "lod_us", "submit_us"))
        if guard:
            if entry["guard_us"] and anticipatory is not None and bool(entry["deferred"]) == anticipatory:
                raise ValueError("guard work in the wrong queue state")
            phases += entry["guard_us"]
            entry["total_horizon_us"] = entry["horizon_us"] + entry["guard_us"]
        cpu = entry["before_wait_us"] + entry["after_wait_us"]
        work = cpu + entry["ge_wait_us"]
        tail = duration - work - entry["vblank_us"]
        if phases > entry["before_wait_us"] or tail < 0:
            raise ValueError("flight phases exceed frame time")
        entry.update(frame_us=duration, cpu_us=cpu, work_us=work, tail_us=tail,
                     missed_vblanks=max(0, entry["vblanks"]-1))
        trace.append(entry)
    for field in ("cpu_us", "ge_wait_us", "vblank_us", "sim_us", "survey_us", "meshing_us",
                  "lod_us", "submit_us", "vblanks", "missed_vblanks", "faces", "vertices",
                  "calls", "fallback", "pending"):
        name = "sum_" + field if field in ("faces", "vertices", "calls", "fallback", "pending") else field
        if sum(entry[field] for entry in trace) != summary.get(name):
            raise ValueError(f"timeline disagrees with {name}")
    if guard and sum(e["guard_us"] for e in trace) != summary["guard_us"]:
        raise ValueError("timeline disagrees with guard cost")
    if max(e["pending"] for e in trace) != summary.get("peak_pending"):
        raise ValueError("timeline disagrees with peak queue")
    if max(e["fallback"] for e in trace) != summary.get("peak_fallback"):
        raise ValueError("timeline disagrees with peak fallback")
    if sum(e["pending"] > 0 for e in trace) != summary.get("pending_frames"):
        raise ValueError("timeline disagrees with pending frames")
    if preload is not None:
        if len(preload) != 3 or min(preload) < 0:
            raise ValueError("invalid terrain preload")
        for start, field, total in zip(preload, ("published", "rebuilt", "mask_changes"),
                                       ("generated", "tiles", "switches"), strict=True):
            if start + sum(e[field] for e in trace) != summary.get(total):
                raise ValueError(f"timeline disagrees with {total}")
    return trace


TOWER_VIEWS = ("tower", "tower-pass", "tower-lines", "tower-unload", "tower-water", "tower-deck", "tower-farm")
SAVE_TRIALS = (*TOWER_VIEWS, "current", "bend")
FARM_RENDERERS = ("stable", "window", "sky-limit", "sky-copy", "sky-merge", "sky-window", "sky-cycle")
BEND_TRACES = ("stable", "window", "masks", "slices", "adaptive", "adaptive-15")
CURRENT_FIELDS = ("drift_ticks", "ticks", "player_x", "player_y", "player_z", "local_x_bits",
                  "ram_save_bytes", "current_crc32")
TOWER_FIELDS = ("tower_ticks", "tower_end", "upper", "lower", "plume", "grain", "basalt",
                "nodes", "bodies", "blocked", "deferred", "ram_save_bytes", "tower_crc32")


def tower_metrics(values, *, view="tower"):
    fields = TOWER_FIELDS + ("upper_start", "lower_start", "fall_mask", "observed_bodies",
                             "ram_restored", "ram_check_us")
    t = dict(zip(fields, map(int, values), strict=True))
    if (min(t.values()) < 0 or not 192 <= t["tower_ticks"] <= 240
            or t["upper"] + t["lower"] > t["plume"] or t["fall_mask"] != 3
            or t["blocked"] or t["deferred"] or t["observed_bodies"] < t["bodies"]
            or t["ram_restored"] != 1 or not t["ram_check_us"]):
        raise ValueError("incomplete tower run")
    if view == "tower-deck":
        # Reuse the pair of stock counters for the first lane and the
        # other three. The two event bits are transport and descent.
        if (t["tower_end"] != t["tower_ticks"] + 540 or t["upper_start"] or t["lower_start"]
                or t["upper"] != 1 or t["lower"] or t["plume"] != 1 or t["grain"] or t["basalt"]
                or t["bodies"] or t["observed_bodies"] != 1):
            raise ValueError("missing night crossing or unexpected deck stock")
    elif t["upper"] <= t["upper_start"] or t["lower"] <= t["lower_start"]:
        raise ValueError("incomplete two-floor tower run")
    return t


def farm_metrics(values, tower):
    stages, moisture, replanted, delivered = map(int, values)
    # Bit zero lasts one simulation step and can fall between slow frames.
    if (stages not in (0b11010, 0b11011) or (moisture, replanted, delivered) != (7, 1, 5)
            or tower["grain"] != delivered or tower["tower_end"] - tower["tower_ticks"] != 3042
            or (tower["upper_start"], tower["lower_start"]) != (6, 6)):
        raise ValueError("unexpected harvest, replant or chest delivery")
    return dict(farm_stages=stages, farm_moisture=moisture,
                farm_replanted=replanted, grain_delivered=delivered)


def unload_metrics(values, basalt):
    names = ("bag_basalt", "left_bin", "left_intake", "middle_bin", "middle_intake",
             "right_bin", "right_intake")
    counts = dict(zip(names, map(int, values), strict=True))
    if (any(counts[k] != 999 for k in ("bag_basalt", "left_bin", "right_bin"))
            or counts["left_intake"] != 1 or counts["right_intake"] != 1
            or not 1 <= counts["middle_bin"] < 999 or counts["middle_intake"] not in (0, 1)
            or not 3001 <= basalt <= 3020 or basalt - sum(counts.values()) not in (0, 1)):
        raise ValueError("unexpected inventory after taking a full stack")
    return counts


def cutter_metrics(values, frames, total=None, *, batch=False):
    fields = tuple(f"cutter_{i}_{kind}" for i in range(3) for kind in ("air", "stone", "switches"))
    data = dict(zip(fields, map(int, values), strict=True))
    delivered = 0
    for i in range(3):
        air, stone, switches = (data[name] for name in fields[i*3:i*3+3])
        if (min(air, stone, switches) < 0 or air + stone > frames
                or switches > min(2 * min(air, stone), max(0, air + stone - 1))
                or min(air, stone) > 0 and not switches):
            raise ValueError("inconsistent cutter state transitions")
        delivered += air + stone
    if not 0 < delivered <= (3 if batch else 1) * frames or total is not None and total != delivered:
        raise ValueError("unaccounted cutter updates")
    return data


def current_metrics(values, state, view="current"):
    end = (17, 81, 16) if view == "bend" else (19, 81, 8)
    fields = ("drift_ticks", "local_x_bits", "ram_save_bytes", "current_crc32", "hp", "breath",
              "blocked", "deferred", "ram_restored", "ram_check_us")
    swim = dict(zip(fields, map(int, values), strict=True))
    if (not 210 <= swim["drift_ticks"] <= 240 or state["ticks"] != 90 + swim["drift_ticks"]
            or (state["player_x"], state["player_y"], state["player_z"]) != end
            or state["impacts"] or state["paused"]
            or swim["hp"] != 20 or swim["breath"] != 100 or swim["blocked"] or swim["deferred"]
            or swim["ram_restored"] != 1 or swim["ram_check_us"] <= 0):
        raise ValueError("incomplete channel crossing or restore")
    swim["channel"] = view
    return swim


def check_trial_reference(row, text):
    if "drift_ticks" not in row:
        return check_tower_reference(row, text)
    start = [14, 83, 14] if row["channel"] == "bend" else [14, 81, 8]
    samples = [line.split()[1:] for line in text.splitlines() if line.startswith("CURRENT ")]
    if (len(samples) != 241 or any(len(s) != len(CURRENT_FIELDS)
            or int(s[0]) != i or int(s[1]) != 90+i for i, s in enumerate(samples))
            or list(map(int, samples[0][2:6])) != [*start, 1097334784]):
        raise ValueError("incomplete channel or different starting position")
    if [row[k] for k in CURRENT_FIELDS] != list(map(int, samples[row["drift_ticks"]])):
        raise ValueError("channel save or position disagrees with PC")


def check_tower_reference(row, text):
    """Cross-check the final snapshot with a PC replay at the actual game tick."""
    samples = [line.split()[1:] for line in text.splitlines() if line.startswith("TOWER ")]
    if len(samples) != 301 or any(len(s) != len(TOWER_FIELDS) or int(s[0]) != i
                                  for i, s in enumerate(samples)):
        raise ValueError("incomplete tower replay")
    if list(map(int, samples[0][1:4])) != [row["ticks"] - row["tower_ticks"], row["upper_start"], row["lower_start"]]:
        raise ValueError("different starting island")
    if [row[k] for k in TOWER_FIELDS] != list(map(int, samples[row["tower_ticks"]])):
        raise ValueError("tower snapshot disagrees with PC")


def parse(text, run, build, revision, seconds, scenario="hello", mode="baseline", seed=7, view="full",
          radius=6, far=512, renderer="stable", *, timeline=None, terrain_pass="both"):
    anticipatory = renderer in ("splice-lead", "splice-lead-strips")
    crossing = renderer in CROSSING_MODES
    guard = anticipatory or crossing or renderer in ("guard", "splice-prepare")
    replay = renderer in ("paced", "staged", "ahead")
    prefix = f"PV {run} "
    rows = [s[len(prefix):].split() for s in text.splitlines() if s.startswith(prefix)]
    if not rows or rows[0] != ["START", build, revision]:
        raise ValueError("missing START or incorrect binary")
    if rows[-1][:1] != ["END"] or len(rows[-1]) != len(FIELDS) + 1:
        raise ValueError("missing END")
    result = dict(zip(FIELDS, map(int, rows[-1][1:]), strict=True))
    if scenario != "hello":
        if rows[1][:3] != ["GE", scenario, mode]:
            raise ValueError("wrong geometry workload")
        geom = dict(zip(GE_FIELDS, map(int, rows.pop(1)[3:]), strict=True))
        if (min(geom.values()) < 0 or (view != "sky" and (not geom["draw_calls"] or not geom["vertices"]))
                or geom["vram_bytes"] > 2**21 or geom["display_list_bytes"] > 131072
                or geom["recorded_list_bytes"] > (131072 if view == "fixed" or renderer in ("staged", "ahead") else 32768)
                or sum(geom[k] for k in GE_FIELDS[-3:]) > result["elapsed_us"]):
            raise ValueError("inconsistent geometry counters")
        result.update(geom)
    if scenario in ("stream", "horizon", "walk", "pause", "glide", "build"):
        if rows[1][:2] != ["STREAM", str(seed)]:
            raise ValueError("missing or wrong stream seed")
        stats = dict(zip(("generated", "discarded", "rejected", "mesh_peak_bytes", "center_misses",
                          "pending_frames", "max_update_us"), map(int, rows.pop(1)[2:]), strict=True))
        if (min(stats.values()) < 0 or stats["center_misses"] > result["frames"]
                or stats["pending_frames"] > result["frames"]):
            raise ValueError("invalid streaming counters")
        result.update(stats)
    if scenario in ("horizon", "walk", "pause", "glide", "build"):
        if rows[1][:1] != ["LOD"]:
            raise ValueError("missing LOD")
        lod = dict(zip(("distance_m", "radius", "lod_bytes", "switches", "peak_fallback", "tiles"),
                       map(int, rows.pop(1)[1:]), strict=True))
        if (min(lod.values()) < 0 or lod["radius"] != (8 if mode == "wide" else radius)
                or lod["distance_m"] != {"far": 512, "wide": 512, "km": 1024}.get(mode, 256 if scenario=="horizon" else far)):
            raise ValueError("wrong LOD profile")
        result.update(lod)
    if guard:
        if rows[1][:1] != ["GUARD"]:
            raise ValueError("missing guard sample counters")
        extra, prepared, hits = map(int, rows.pop(1)[1:])
        if extra < 0 or not 0 <= hits <= prepared <= result["frames"] or extra > result["cpu_us"]:
            raise ValueError("inconsistent guard sample counters")
        result.update(guard_us=extra, guard_prepared=prepared, guard_used=hits)
    if scenario in ("walk", "pause", "glide", "build"):
        if rows[1][:1] != ["PLAYER"]:
            raise ValueError("missing player")
        state = dict(zip(("ticks", "player_x", "player_y", "player_z", "paused", "impacts"),
                         map(int, rows.pop(1)[1:]), strict=True))
        if (state["paused"] != int(scenario == "pause") or (state["ticks"] == 0) != (scenario == "pause")
                or not 0 <= state["player_y"] <= 384):
            raise ValueError("unexpected simulation state")
        result.update(state)
    if view in ("current", "bend"):
        allowed = BEND_TRACES if view == "bend" and timeline is not None else ("stable", "window")
        if (scenario != "walk" or seconds != 4 or seed != 7 or renderer not in allowed
                or radius != 6 or far != 512 or rows[1][:1] != ["CURRENT"]):
            raise ValueError("missing four-second channel trial")
        if result["rejected"] or result["center_misses"]:
            raise ValueError("incomplete channel terrain")
        result.update(current_metrics(rows.pop(1)[1:], state, view))
    if view in TOWER_VIEWS:
        if rows[1][:1] != ["TOWER"] or scenario != "walk" or seconds != 4:
            raise ValueError("missing tower measurements")
        t = tower_metrics(rows.pop(1)[1:], view=view)
        if view == "tower-deck" and (
                renderer not in ("stable", "window") or (state["player_x"], state["player_y"], state["player_z"]) != (8, 90, 8)):
            raise ValueError("different night trap observation platform")
        if t["tower_end"] != state["ticks"] or result["rejected"] or result["center_misses"]:
            raise ValueError("invalid tower terrain or tick")
        if view == "tower-pass" and (
                t["tower_ticks"] < 202 or (state["player_x"], state["player_y"], state["player_z"]) != (17, 60, 17)):
            raise ValueError("tower descent did not reach the boxes")
        result.update(t)
        if view == "tower-farm":
            if (renderer not in FARM_RENDERERS or rows[1][:1] != ["FARM"]
                    or (state["player_x"], state["player_y"], state["player_z"]) != (16, 85, 10)):
                raise ValueError("missing farm close-up")
            result.update(farm_metrics(rows.pop(1)[1:], t))
        if view == "tower-unload":
            if rows[1][:1] != ["UNLOAD"]:
                raise ValueError("missing full-bin counts")
            result.update(unload_metrics(rows.pop(1)[1:], t["basalt"]))
        if view == "tower-lines":
            if rows[1][:1] != ["CUTTERS"]:
                raise ValueError("missing cutter updates")
            result.update(cutter_metrics(rows.pop(1)[1:], result["frames"], result["generated"] - 169,
                                         batch=renderer in ("sky-batch", "sky-rims", "sky-initial")))
        if renderer in ("sky-cycle", "sky-shallows", "sky-bank", "sky-batch", "sky-rims", "sky-initial"):
            if rows[1][:1] != ["RECALL"] or len(rows[1]) != 2:
                raise ValueError("missing mesh reuse count")
            count = int(rows.pop(1)[1])
            if not 0 < count <= result["generated"] - 169:
                raise ValueError("invalid mesh reuse count")
            result["mesh_recalled"] = count
        if renderer == "sky-shallows":
            if view != "tower-water" or rows[1][:1] != ["SHALLOWS"]:
                raise ValueError("missing water geometry")
            radius, beds, tops, size, overflow = map(int, rows.pop(1)[1:])
            if (radius != 4 or not 0 < beds <= 4096 or not 0 < tops <= 4096
                    or beds % 3 or tops % 3 or not 24 * (beds + tops) <= size <= 256 * 1024 or overflow):
                raise ValueError("incomplete or oversized water geometry")
            result.update(water_radius=radius, bed_vertices=beds, water_vertices=tops, water_bytes=size)
    if scenario == "build":
        if rows[1][:1] != ["EDIT"]:
            raise ValueError("missing editing counters")
        edits, changes, batches, worst = map(int, rows.pop(1)[1:])
        initial = 0
        if view in ("archive", "workshop", "relamp"):
            expected = "65024" if view == "archive" else "640"
            if rows[1] != [view.upper(), expected]:
                raise ValueError(f"missing or inconsistent initial {view}")
            initial = int(rows.pop(1)[1])
            result["initial_changes"] = initial
            if view == "relamp":
                # Place and remove at ticks 4 and 19 of each 30 tick period.
                expected = (result["ticks"] + 10) // 15
                if edits != expected or changes != initial + (expected % 2):
                    raise ValueError("lamp replay skipped an edit or changed a different number of cells")
        if not 0 < batches <= edits or abs(changes - initial) > edits or changes < 0 or worst <= 0 or result["rejected"]:
            raise ValueError("invalid edit or mesh replacement")
        result.update(edits=edits, changes=changes, edit_batches=batches, edit_max_us=worst)
        if rows[1][:1] != ["RAM"]:
            raise ValueError("missing in-memory save check")
        size, elapsed, restored, *format_info = map(int, rows.pop(1)[1:])
        # Legacy diagnostics had no extension metadata and only proved v1 length.
        version, extension = format_info or [1, 0]
        if not ((version == 1 and extension == 0) or (version == 2 and 6 <= extension <= 512 * 1024)):
            raise ValueError("invalid RAM save version or extension size")
        if changes > 65536 or size != 72 + 10 * changes + extension or elapsed <= 0 or restored != 1:
            raise ValueError("in-memory save recovery failed")
        result.update(ram_save_bytes=size, ram_check_us=elapsed, ram_restored=True,
                      ram_save_version=version, ram_extension_bytes=extension)
    if scenario=="glide":
        if rows[1][:1]!=["AIR"]:
            raise ValueError("missing airspeed")
        speed, flying = map(int, rows.pop(1)[1:])
        if mode=="high" and (speed!=3000 or flying!=1 or result["player_y"]!=200):
            raise ValueError("flight left challenge envelope")
        result.update(speed_cms=speed, gliding=flying)
    if rows[1][:1] == ["PARTS"]:
        parts = dict(zip(("sim_us", "survey_us", "meshing_us", "lod_us", "submit_us"),
                         map(int, rows.pop(1)[1:]), strict=True))
        if min(parts.values()) < 0 or sum(parts.values()) > result["cpu_us"]:
            raise ValueError("inconsistent profile")
        if guard:
            if sum(parts.values()) + extra > result["cpu_us"]:
                raise ValueError("overlapping guard timings")
            result["total_lod_us"] = parts["lod_us"] + extra
        result.update(parts)
    elif guard:
        raise ValueError("missing guard timing breakdown")
    if replay:
        if rows[1][:2] != ["REPLAY", renderer] or scenario not in ("walk", "glide", "build"):
            raise ValueError("missing streaming replay")
        pages, overlap = map(int, rows.pop(1)[2:])
        if (result["frames"] != 60 * seconds or result["ticks"] != result["frames"]
                or overlap != (result["frames"] - 1 if renderer == "ahead" else 0)
                or pages < 0 or (pages > 0) != (renderer != "paced")
                or (result["recorded_list_bytes"] > 0) != (renderer != "paced")):
            raise ValueError("inconsistent streaming replay")
        result.update(page_capacity_high_water=pages, ahead_frames=overlap)
    if renderer == "offsets":
        if (rows[1][:1] != ["OFFSETS"] or len(rows[1]) != 2 or
                scenario not in ("walk", "glide", "build")):
            raise ValueError("missing partial matrix count")
        translations = int(rows.pop(1)[1])
    if renderer == "formats":
        if (rows[1][:1] != ["FORMATS"] or len(rows[1]) != 3 or
                scenario not in ("walk", "glide", "build")):
            raise ValueError("missing vertex format counts")
        sets, reused = map(int, rows.pop(1)[1:])
    if terrain_pass != "both":
        if (terrain_pass not in ("detail", "horizon") or view not in ("current", "tower-deck")
                or renderer != "stable" or rows[1] != ["ISOLATED", terrain_pass]
                or rows[2][:1] != ["DETAIL"]):
            raise ValueError("unconfirmed isolated terrain pass")
        rows.pop(1)
        result["isolated_pass"] = terrain_pass
    detail = ("sum_faces", "sum_vertices", "sum_calls", "matrix_sets", "texture_sets",
              "writeback_bytes", "sum_fallback", "sum_pending", "peak_pending", "vblanks", "missed_vblanks")
    if rows[1][:1] == ["DETAIL"]:
        stats = dict(zip(detail, map(int, rows.pop(1)[1:]), strict=True))
        if min(stats.values()) < 0 or stats["sum_pending"] < stats["peak_pending"]:
            raise ValueError("inconsistent rendering counters")
        result.update(stats)
    if renderer == "offsets":
        if (not 0 <= translations <= result.get("matrix_sets", -1)
                or (view == "sky" and translations != 0)):
            raise ValueError("invalid partial matrix count")
        result.update(partial_matrix_sets=translations, saved_matrix_bytes=translations * 9 * 4)
    if renderer == "formats":
        # One initial word per nonempty terrain pass. Clip repair has its
        # own non-indexed format and may add one independent draw per frame.
        frames = result["frames"]
        passes = 0 if view == "sky" else 1 if view in ("nearonly", "faronly") else 2
        other = result.get("sum_calls", -1) - sets - reused
        if (not 0 <= sets <= passes * frames or reused < 0 or (not sets and reused)
                or not 0 <= other <= (0 if view in ("sky", "faronly") else frames)):
            raise ValueError("inconsistent vertex format counts")
        result.update(terrain_format_sets=sets, reused_formats=reused, saved_format_bytes=4 * reused)
    samples = []
    timings = []
    preload = None
    if timeline is not None and rows[1][:1] == ["PRELOAD"]:
        preload = tuple(map(int, rows.pop(1)[1:]))
    for row in rows[1:-1]:
        if timeline is not None and row[:1] == ["FRAME"] and not samples:
            timings.append(row[1:])
            continue
        if row[:1] != ["US"] or len(row) < 2:
            raise ValueError("unexpected or duplicate record")
        samples.extend(map(int, row[1:]))
    n = len(samples)
    if not n or min(samples) <= 0 or n != result["frames"] or sum(samples) != result["elapsed_us"]:
        raise ValueError("incomplete frame data")
    if timeline is not None:
        if not ((scenario == "glide" and view == "full") or
                (scenario == "walk" and view == "bend" and preload is not None)):
            raise ValueError("timeline requires a full flight or a bend trial with preload")
        records = frame_timeline(timings, samples, result, preload=preload,
                                 anticipatory=None if crossing else anticipatory)
        if preload is not None:
            horizon = [r["horizon_us"] for r in records]
            result.update(horizon_us=sum(horizon), marks_us=result["lod_us"] - sum(horizon),
                          peak_horizon_us=max(horizon), over_500us_frames=sum(t > 500 for t in horizon))
        if guard:
            combined = [r["total_horizon_us"] for r in records]
            result.update(total_horizon_us=sum(combined), peak_total_horizon_us=max(combined),
                          total_over_500us_frames=sum(t > 500 for t in combined))
        peak = max(records, key=lambda r: r["work_us"])
        result.update(peak_work_frame=peak["index"], peak_work_us=peak["work_us"])
        timeline.extend(records)
    if result["elapsed_us"] < seconds * 1_000_000:
        raise ValueError("measurement shorter than requested")
    for field in FIELDS[4:]:
        if result[field] < 0:
            result[field] = None
    if scenario != "hello":
        for k in GE_FIELDS[-3:] + tuple(k for k in detail[:8] if k in result):
            result[k + "_per_frame"] = result[k] / n
    if "vblanks" in result:
        result.update(cadence(result))
    result["frames_50ms"] = sum(us >= 50_000 for us in samples)
    result["slow_fraction"] = result["frames_50ms"] / n
    samples.sort()
    slow = samples[-math.ceil(n / 100):]
    result.update(fps=n * 1e6 / sum(samples), low_1pct_fps=len(slow) * 1e6 / sum(slow),
                  median_ms=median(samples) / 1000, max_ms=samples[-1] / 1000)
    for p in (95, 99):
        result[f"p{p}_ms"] = samples[math.ceil(n * p / 100) - 1] / 1000
    return result


def check_power(power, history):
    pct = power.get("batteryPercent")
    temp = power.get("batteryCelsius")
    if (power.get("externalPower") is not True or type(pct) is not int or not 10 <= pct <= 100
            or power.get("batteryPresent", True) is not True):
        raise RuntimeError("external power absent or insufficient battery")
    if temp is not None and (type(temp) is not int or not 0 <= temp < 45):
        raise RuntimeError("temperature threshold reached")
    if not history or history[-1] != pct:
        history.append(pct)
    if len(history) >= 3 and history[-3] > history[-2] > history[-1]:
        raise RuntimeError("battery continues to discharge")


def memory_snapshot(data, expected=None):
    size, free, largest = (data[k] for k in ("sizeBytes", "totalFreeBytes", "maxFreeBlockBytes"))
    if any(type(x) is not int for x in (size, free, largest)) or not 0 < largest <= free <= size:
        raise RuntimeError("inconsistent partition counters")
    if expected is not None and size != expected:
        raise RuntimeError("partition size changed or differs from requested profile")
    return size, free, largest
