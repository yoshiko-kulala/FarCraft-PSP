#!/usr/bin/env python3
"""Build and run a single timed probe at a time, with no launch retries."""
import argparse
import base64
import csv
from datetime import datetime, timezone
import fcntl
import hashlib
import json
import os
from pathlib import Path
import secrets
import struct
import subprocess
import sys
import tempfile
from time import monotonic, sleep

from metrics import BEND_TRACES, CROSSING_MODES, FARM_RENDERERS, SAVE_TRIALS, check_power, check_trial_reference, parse, memory_snapshot, postwait_metrics

ROOT = Path(__file__).resolve().parents[2]
LOCAL = ROOT / ".local"
sys.path.insert(0, str(ROOT / "tools/device"))
from link import Link
from status import mode


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT, text=True, timeout=5).strip()


def check_sfo(data):
    if data[:4] != b"\0PSF" or len(data) < 20:
        raise ValueError("invalid PARAM.SFO header")
    keys, values, count = struct.unpack_from("<III", data, 8)
    if not 20 + count * 16 <= keys <= values <= len(data):
        raise ValueError("invalid PARAM.SFO offsets")
    found = set()
    for i in range(count):
        key, _, size, capacity, offset = struct.unpack_from("<HHIII", data, 20 + 16*i)
        name, end, _ = data[keys+key:values].partition(b"\0")
        if (not end or not name or name != name.strip() or name in found
                or size > capacity or values + offset + size > len(data)):
            raise ValueError("invalid PARAM.SFO entry")
        value = data[values+offset:values+offset+size]
        if name in (b"TITLE", b"APP_VER") and not value.rstrip(b"\0"):
            raise ValueError("empty title or version")
        found.add(name)
    if not {b"TITLE", b"CATEGORY", b"BOOTABLE"} <= found:
        raise ValueError("missing PARAM.SFO entry")


def verify(folder, binary="pvhello.prx"):
    pbp = (folder / "EBOOT.PBP").read_bytes()
    prx = (folder / binary).read_bytes()
    if len(prx) < 52 or prx[:6] != b"\x7fELF\x01\x01" or prx[16:20] != b"\xa0\xff\x08\0":
        raise ValueError("expected a little-endian MIPS PRX")
    for base in (ROOT.resolve(), LOCAL.resolve(), Path.home()):
        if base != Path("/") and os.fsencode(base) + b"/" in pbp:
            raise ValueError("local path embedded in executable")
    offsets = struct.unpack_from("<8I", pbp, 8)
    if (pbp[:4] != b"\0PBP" or offsets[0] < 40 or list(offsets) != sorted(offsets)
            or offsets[7] > len(pbp) or pbp[offsets[6]:offsets[7]] != prx):
        raise ValueError("invalid PBP or different embedded PRX")
    check_sfo(pbp[offsets[0]:offsets[1]])
    return prx


def stage(prx, *, demo=False):
    host = LOCAL / "hostfs"
    host.mkdir(exist_ok=True, mode=0o700)
    if host.is_symlink() or host.stat().st_mode & 0o077:
        raise RuntimeError("HostFS must be a private directory")
    name = "demo" if demo else "hello"
    filename = f"{name}.prx"
    manifest = json.dumps({"builds": [{"id": name, "path": filename}]}).encode()
    for dest, data in ((host / filename, prx), (LOCAL / "launch.json", manifest)):
        with tempfile.NamedTemporaryFile(dir=LOCAL, delete=False) as tmp:
            tmp.write(data)
        os.replace(tmp.name, dest)


def modules(link):
    result = link.call("psp_list_modules")
    if result.get("partial") is not False:
        raise RuntimeError("partial module list")
    entries = result["modules"]
    table = {m["uid"]: m["name"].strip() for m in entries}
    if len(table) != len(entries) or result.get("reportedCount", len(entries)) != len(entries):
        raise RuntimeError("inconsistent module list")
    return table


def check_idle(link, snapshot=None):
    if snapshot is None:
        snapshot = modules(link)
    active = {name.strip('"') for name in snapshot.values()}
    if active & {"PVHello", "FarCraft", "RemoteJoy", "PVLifecycle"} or link.call("psp_get_exceptions")["exceptions"]:
        raise RuntimeError("device not idle or exception pending")
    return snapshot


def verify_release(link, uid, row):
    # END and FC EXIT both precede self-unload. Avoid reading the module
    # table while either memory counter still shows an allocation.
    row["release_confirmed"] = False
    deadline = monotonic() + 6
    while True:
        data = link.call("psp_memory_info")
        _, free, largest = memory_snapshot(data, row["partition_bytes"])
        row.update(free_after=free, largest_after=largest)
        if free >= row["free_before"] and largest >= row["largest_before"]:
            break
        if monotonic() >= deadline:
            raise RuntimeError("memory not released")
        sleep(.15)

    table = modules(link)
    if uid in table:
        raise RuntimeError("module still present after memory recovery")
    check_idle(link, table)
    row["release_confirmed"] = True


def snapshot(link, path):
    reply = link.request("tools/call", {"name": "psp_screenshot", "arguments": {}}, 20)
    if reply["isError"]:
        raise RuntimeError(str(reply["structuredContent"]))
    path.write_bytes(base64.b64decode(reply["content"][1]["data"], validate=True))


def device(row, folder, prx, history):
    if mode() != ["psplink"]:
        raise RuntimeError("expected one PSPLink Type B")
    # Stage only when the previous client has released the bridge.
    with (LOCAL / "client.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        stage(prx)
    run = row["run_id"]
    with Link() as link, (folder / "stdout.log").open("w", buffering=1) as log:
        row["bridge"] = link.call("psp_status")["version"]
        row["firmware"] = link.call("psp_info")["firmware"]
        power = link.call("psp_device_info")
        row.update(model_id=power["modelId"], battery_before=power["batteryPercent"],
                   voltage_before_mv=power["batteryMillivolts"], power_before=power["externalPower"],
                   charging_before=power.get("charging"), temperature_before_c=power.get("batteryCelsius"))
        check_power(power, history)
        check_idle(link)
        before = link.call("psp_memory_info")
        row["partition_bytes"], row["free_before"], row["largest_before"] = memory_snapshot(before)
        memory_snapshot(before, row.get("expected_partition"))
        if row.get("renderer") == "window" and not row.get("deck_geometry_checked"):
            raise RuntimeError("night deck geometry not verified")
        if row.get("renderer") == "sky-rims" and not row.get("rims_geometry_checked"):
            raise RuntimeError("stationary tower comparison not verified")
        if (row.get("view") == "tower-farm" and row.get("renderer") != "stable"
                and (row.get("renderer") != "sky-cycle" or not row.get("farm_geometry_checked"))):
            raise RuntimeError("farm comparison not verified")
        if row.get("view") in SAVE_TRIALS and (
                not row.get("tower_emulated") or (power["cpuMHz"], power["busMHz"]) != (222, 111)
                or row["largest_before"] < 48 * 1024 * 1024):
            raise RuntimeError("save trial preflight differs from the tested profile")
        cursor = link.call("psp_get_logs", stream="stdout")["nextCursor"]
        started = monotonic()
        row["phase"] = "launch"
        row["uid"] = link.call("psp_launch", id="hello", timeout=18)["uid"]
        row["phase"] = "startup"
        first = link.call("psp_wait_for_output", stream="stdout", cursor=cursor,
                          literal=f"PV {run} START", timeout_ms=5000, timeout=8)
        log.write(first["text"])
        if not first["matched"] or first["droppedBytes"]:
            raise RuntimeError("startup log missing")
        row["launch_ms"] = (monotonic() - started) * 1000
        if row["capture"]:
            sleep(0.2)
            snapshot(link, folder / "screen.png")
        # No device polling in the timed loop. The MCP server drains stdout locally.
        row["phase"] = "measurement"
        cursor = first["nextCursor"]
        text = first["text"]
        deadline = started + row["duration_s"] + 12
        while not any(s.startswith(f"PV {run} END ") and s.endswith("\n")
                      for s in text.splitlines(keepends=True)):
            if monotonic() > deadline:
                raise TimeoutError("no complete END record")
            chunk = link.call("psp_get_logs", stream="stdout", cursor=cursor, timeout=4)
            log.write(chunk["text"])
            text += chunk["text"]
            cursor = chunk["nextCursor"]
            if chunk["droppedBytes"] or len(text) > 65536:
                raise ValueError("stdout overflow")
            if not chunk["text"]:
                sleep(0.08)
        row["phase"] = "shutdown"
        verify_release(link, row["uid"], row)
        power = link.call("psp_device_info")
        row.update(battery_after=power["batteryPercent"], voltage_after_mv=power["batteryMillivolts"],
                   power_after=power["externalPower"], charging_after=power["charging"],
                   temperature_after_c=power["batteryCelsius"])
        check_power(power, history)


def emulate(row, folder, output):
    home = LOCAL / "emulator"
    home.mkdir(exist_ok=True)
    exe = LOCAL / "squashfs-root/bin/PPSSPPHeadless"
    cmd = [exe, "--graphics=software", f"--memstick={home}", output / "EBOOT.PBP"]
    if row["capture"]:
        cmd.append(f"--screenshot-save={folder / 'screen.png'}")
    row["emulator"] = "PPSSPPHeadless v2.0.2"
    with (folder / "stdout.log").open("wb") as log:
        subprocess.run(cmd, env=dict(os.environ, HOME=str(home)), cwd=output,
                       stdout=log, stderr=subprocess.STDOUT, check=True,
                       timeout=row["duration_s"] * 15 + 30)


def check_deck_window(sample):
    # Fixed view, 240 swaps in the software emulator. Match the verified
    # geometry and the exact save before making a connection to PSPLink.
    expected = dict(frames=240, ticks=779, generated=169, rejected=0, center_misses=0,
                    peak_fallback=0, sum_pending=0, sum_fallback=0, tower_crc32=2798469470,
                    faces=11258, vertices=45032, draw_calls=254, display_list_bytes=18796,
                    sum_faces=2701920, sum_vertices=10808400, sum_calls=60960)
    if any(sample.get(k) != v for k, v in expected.items()):
        raise ValueError("night deck disagrees with the verified PPSSPP culling trial")


def check_rim_batch(sample):
    # The PPSSPP control fixes coverage and the number of swaps. Also
    # check the lower writeback count specific to unchanged borders.
    expected = dict(frames=234, ticks=3191, generated=286, mesh_recalled=111,
                    center_misses=0, rejected=0, sum_pending=6, sum_fallback=0,
                    tower_crc32=2303835185, faces=20798, vertices=83192,
                    draw_calls=554, display_list_bytes=38608, sum_faces=4865906,
                    sum_vertices=19463624, sum_calls=129636, writeback_bytes=1868832)
    if any(sample.get(k) != v for k, v in expected.items()):
        raise ValueError("tower disagrees with the verified PPSSPP unchanged-border trial")


def check_farm_cycle(sample):
    # Exact four-second reference from the full PPSSPP farm benchmark.
    # The device may end on another tick and uses its own PC reference.
    expected = dict(frames=236, ticks=3281, generated=209, mesh_recalled=35,
                    center_misses=0, rejected=0, sum_pending=1, sum_fallback=0,
                    farm_stages=27, grain_delivered=5, tower_crc32=1171080038,
                    faces=17862, vertices=71448, draw_calls=457, display_list_bytes=39304,
                    sum_faces=4215792, sum_vertices=16863168, sum_calls=107972)
    if any(sample.get(k) != v for k, v in expected.items()):
        raise ValueError("farm disagrees with the verified PPSSPP mesh reuse trial")


def check_trial_prx(row, folder, output, prx):
    """Exercise the precise HostFS payload in PPSSPP before touching the bridge."""
    fixture = ROOT / "build/tower" / (row["run_id"] + ".fcs")
    if fixture.read_bytes() not in prx:
        raise ValueError("missing initial island")
    symbols = subprocess.check_output([LOCAL / "pspdev/bin/psp-nm", output / "farcraft-psp.prx"],
                                      text=True, timeout=10)
    imports = {s.split()[-1] for s in symbols.splitlines() if s.endswith("_stub")}
    if ("__sceKernelSelfStopUnloadModule_stub" not in imports
            or any(s.startswith(("__sceKernelExitGame", "__scePowerSet", "__sceKernelLoadExec", "__sceNet"))
                   for s in imports)
            or {s for s in imports if s.startswith("__sceIo")} - {"__sceIoWrite_stub", "__sceIoChdir_stub"}):
        raise ValueError("unsafe save trial module imports")
    home = folder / "emulator"
    home.mkdir()
    # Self-unload leaves the emulator running without a game. Bound it
    # independently and require a complete matching END before proceeding.
    log = folder / "emulation.log"
    cmd = [LOCAL / "squashfs-root/bin/PPSSPPHeadless", "--graphics=software",
           f"--memstick={home}", "--timeout-emulated=9", "--timeout-wall=50",
           f"--screenshot-at=5.9:{folder / 'ppsspp.png'}", output / "EBOOT.PBP"]
    with log.open("wb") as f:
        subprocess.run(cmd, env=dict(os.environ, HOME=str(home)), cwd=output,
                       stdout=f, stderr=subprocess.STDOUT, timeout=55, check=True)
    text = log.read_text()
    sample = parse(text, row["run_id"], row["build_id"], row["git"][:12], 4, "walk", view=row["view"], renderer=row["renderer"])
    check_trial_reference(sample, fixture.with_suffix(".fcs.txt").read_text())
    if row["renderer"] == "sky-rims":
        if row["view"] != "tower-lines" or row["terrain_pass"] != "both":
            raise ValueError("unexpected unchanged-border trial")
        check_rim_batch(sample)
        row["rims_geometry_checked"] = True
    if row["renderer"] == "window":
        if row["view"] != "tower-deck" or row["terrain_pass"] != "both":
            raise ValueError("unexpected window trial")
        check_deck_window(sample)
        row["deck_geometry_checked"] = True
    if row["view"] == "tower-farm" and row["renderer"] != "stable":
        if row["renderer"] != "sky-cycle" or row["terrain_pass"] != "both":
            raise ValueError("unexpected farm trial")
        check_farm_cycle(sample)
        row["farm_geometry_checked"] = True
    if verify(output, "farcraft-psp.prx") != prx:
        raise ValueError("save trial PRX changed during emulation")
    row["tower_emulated"] = True


def run_one(row, folder, history):
    lang = row["language"]
    app = row["scenario"] != "hello"
    output = ROOT / "build" / ("farcraft" if app else lang)
    row["phase"] = "build"
    start = monotonic()
    build_env = os.environ.copy()
    if row.get("rust_opt") is not None:
        build_env["CARGO_PROFILE_RELEASE_OPT_LEVEL"] = row["rust_opt"]
    with (folder / "build.log").open("wb") as log:
        subprocess.run([ROOT / "tools/setup/build.sh", lang, row["target"], str(row["duration_s"])],
                       cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, timeout=300, check=True,
                       env=dict(build_env, PV_RUN=row["run_id"], PV_BUILD=row["build_id"],
                                FC_TERRAIN_PASS=row["terrain_pass"], FC_CLIP=row["clip"],FC_RENDER=row["renderer"],FC_BUDGET=str(row["budget_ms"]),FC_VIEW=row["view"], FC_RADIUS=str(row["detail_radius"]), FC_FAR=str(row["far_m"]),
                                FC_SCENE=row["scenario"], FC_MODE=row["mode"], FC_SEED=str(row["seed"]),
                                FC_TIMELINE=str(int(row.get("timeline", False))),
                                PV_CAPTURE=str(int(row["capture"]))))
    row["build_ms"] = (monotonic() - start) * 1000
    prx = verify(output, "farcraft-psp.prx" if app else "pvhello.prx")
    row["prx_bytes"] = len(prx)
    row["prx_sha256"] = hashlib.sha256(prx).hexdigest()
    if row["view"] in SAVE_TRIALS and row["target"] == "psp":
        row["phase"] = "emulation"
        check_trial_prx(row, folder, output, prx)
    row["phase"] = "connection"
    if row["target"] == "psp":
        device(row, folder, prx, history)
    else:
        row["phase"] = "emulation"
        emulate(row, folder, output)
    row["phase"] = "results"
    if row["capture"]:
        header = (folder / "screen.png").read_bytes()[:24]
        size = (480 if row["target"] == "psp" else 512, 272)  # Headless includes row padding.
        if header[:8] != b"\x89PNG\r\n\x1a\n" or struct.unpack(">II", header[16:]) != size:
            raise ValueError("invalid screenshot format or size")
    raw_log = (folder / "stdout.log").read_text()
    timeline = [] if row.get("timeline") else None
    row.update(parse(raw_log, row["run_id"], row["build_id"],
                     row["git"][:12], row["duration_s"], row["scenario"], row["mode"], row["seed"], row["view"], row["detail_radius"], row["far_m"], row["renderer"], timeline=timeline, terrain_pass=row["terrain_pass"]))
    if row["view"] in SAVE_TRIALS:
        oracle = ROOT / "build/tower" / (row["run_id"] + ".fcs.txt")
        check_trial_reference(row, oracle.read_text())
        row["tower_pc_match"] = True
    if timeline:
        with (folder / "timeline.csv").open("w", newline="") as stream:
            writer = csv.DictWriter(stream, fieldnames=timeline[0].keys())
            writer.writeheader()
            writer.writerows(timeline)
    if row["renderer"] in ("postwait", "postwait30"):
        counters = postwait_metrics(raw_log, row["frames"])
        if counters["postwait_us"] > row["cpu_us"]:
            raise ValueError("postwait time exceeds total CPU time")
        row.update(counters)
    row.update(phase="done", result="ok")


def save(batch, rows, planned):
    row = rows[-1]
    (batch / row["run_id"] / "result.json").write_text(json.dumps(row, indent=2) + "\n")
    keys = list(dict.fromkeys(k for r in rows for k in r))
    with (batch / "results.csv").open("w", newline="") as f:
        writer = csv.DictWriter(f, keys)
        writer.writeheader()
        writer.writerows(rows)
    success = sum(r["result"] == "ok" for r in rows)
    summary = dict(planned=planned, attempted=len(rows), success=success,
                   success_rate=success / len(rows), runs=rows)
    (batch / "results.json").write_text(json.dumps(summary, indent=2) + "\n")


SCENES = ("hello", "triangle", "islands", "grid", "flat", "ridge", "caves", "checker", "arch", "panorama", "stream", "horizon", "walk", "pause", "glide", "build")
MODES = ("baseline", "rgb565", "i8", "i16", "indexed", "strip", "small", "reuse", "overlap",
         "rgba", "clut4", "clut8", "swizzle", "vram", "flush")
SEAM_TRACES = ("splice", "fringe", "splice-fringe", "splice-pack", "splice-align", "splice-wide",
               "splice-scroll", "splice-retire", "splice-lattice", "splice-shade",
               "splice-queue", "splice-prepare", "splice-columns", "splice-lead", "splice-strips", "splice-lead-strips",
               *CROSSING_MODES)
SEAM_MODES = (*SEAM_TRACES, "footprint", "splice-mask", "splice-rows")
BANK_TRIALS = ("sky-bank", "sky-batch", "sky-rims", "sky-initial")
CUTTER_TRIALS = ("sky-window", "sky-fair", *BANK_TRIALS)
TOWER_TRIALS = ("sky-limit", "sky-copy", "sky-merge", "sky-slabs", "sky-cycle", "sky-shallows", *CUTTER_TRIALS)
LIGHTING = ("lamps", "roofs", "lit", "reach", "lightwork", "litmask", "retain", "stride", "strata", "late", "relight")
TERRAIN_PROFILES = {"performance": (4, 512), "balanced": (6, 512), "quality": (8, 512), "extreme": (6, 1024)}
FLIGHTS = ("summit", "high", "forest", "dive", "turn", "coast", "frontier")
LOD_MODES = ("unculled", "far", "wide", "km")
MESH_MODES = ("all", "visible", "greedy", "binary")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--target", choices=["psp", "ppsspp"], required=True)
    parser.add_argument("--language", choices=["cpp", "rust"], default="rust")
    parser.add_argument("--scenario", choices=SCENES, default="hello")
    parser.add_argument("--mode", choices=MODES + MESH_MODES + LOD_MODES + FLIGHTS + ("sliced",), default="baseline")
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument("--duration", type=int, default=10)
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--partition-mib", type=int, choices=range(1, 65), metavar="N",
                        help="require this PSP user partition size before launch")
    parser.add_argument("--capture", action="store_true")
    parser.add_argument("--timeline", action="store_true",
                        help="save per-frame CPU and wait times in a PPSSPP flight or bend trial")
    parser.add_argument("--view", choices=("full",*SAVE_TRIALS,"archive","workshop","relamp","geology","underground","still","spin","fixed","faronly","nearonly","nohud","sky"), default="full")
    parser.add_argument("--terrain-pass", choices=("both", "detail", "horizon"), default="both",
                        help="PPSSPP only, isolate drawing without changing the save or streaming")
    parser.add_argument("--terrain", choices=TERRAIN_PROFILES, default="balanced")
    parser.add_argument("--clip", choices=("standard", "ge", "overlap"), default="standard",
                        help="PPSSPP experiment for the near clipping correction")
    parser.add_argument("--renderer", choices=("stable",*TOWER_TRIALS,*LIGHTING,"ranges","words","offsets","formats","equipment","colors","inlays","buried","guard","occlusion","crop","window","slabs","paced","staged","ahead","projected","sphere","patchbits","materials","lattice","linear","water","predict","portals","rim","border","tileedges","gridfar",*SEAM_MODES,"aged","aged-ring","carry","postwait","postwait30","direct","buffered","pipeline","origin","batch","masks","slices","adaptive","adaptive-15","order","seams","sections","atlas","balanced"), default="stable")
    parser.add_argument("--rust-opt", choices=("2", "3", "s", "z"),
                        help="override Cargo release optimization in a PPSSPP Rust build")
    parser.add_argument("--budget-ms", type=int, choices=(2,4,6,8,14), default=14)
    args = parser.parse_args()
    if args.terrain_pass != "both" and (args.target != "ppsspp" or args.view not in ("current", "tower-deck")
                                         or args.renderer != "stable" or args.scenario != "walk"):
        parser.error("isolated terrain passes require a PPSSPP channel or night deck trial")
    deck_window = args.renderer == "window" and args.view == "tower-deck"
    if (args.renderer in ("ranges", "words", "offsets", "formats", "equipment", "colors", "inlays",
                          "crop", "window", "tileedges", "gridfar", *SEAM_MODES)
            and args.target != "ppsspp" and not deck_window):
        parser.error("these rendering experiments require PPSSPP")
    bend_trace = (args.timeline and args.target == "ppsspp" and args.language == "rust"
                  and args.scenario == "walk" and args.view == "bend"
                  and args.renderer in BEND_TRACES)
    if args.renderer == "adaptive-15" and (not bend_trace or args.budget_ms != 14):
        parser.error("adaptive-15 requires a PPSSPP bend trace with the 14 ms ceiling")
    if not bend_trace and (args.timeline or args.renderer in ("aged", "aged-ring", "carry")) and (
            args.target != "ppsspp" or args.language != "rust" or args.scenario != "glide" or args.view != "full"):
        parser.error("these flight experiments require PPSSPP and full view")
    if args.timeline and not bend_trace and args.renderer not in (
            "stable", "masks", "slices", "adaptive", "carry", *SEAM_TRACES):
        parser.error("unsupported renderer for the flight timeline")
    if args.renderer == "postwait30" and args.terrain != "quality":
        parser.error("postwait30 is a Quality-only experiment")
    if args.renderer in ("postwait", "postwait30") and (
            args.target != "ppsspp" or args.language != "rust" or args.scenario != "glide"
            or args.view != "full" or args.budget_ms != 14):
        parser.error("postwait requires a PPSSPP flight, full view and 14 ms")
    if args.rust_opt and (args.target != "ppsspp" or args.language != "rust"):
        parser.error("--rust-opt requires Rust and PPSSPP")
    if args.clip!="standard" and (args.target!="ppsspp" or args.scenario not in ("walk","glide","build")):
        parser.error("clip diagnostics require PPSSPP walk, glide or build")
    if (args.renderer!="stable" or args.budget_ms!=14) and args.scenario not in ("walk","glide","build"):
        parser.error("renderer diagnostics require walk, glide or build")

    radius, far = TERRAIN_PROFILES[args.terrain]
    if args.renderer in ("paced", "staged", "ahead") and (
            args.target != "ppsspp" or args.view != "full" or args.terrain != "balanced" or args.budget_ms != 14):
        parser.error("streaming list replays require PPSSPP, full view, Balanced and 14 ms")
    if args.renderer in ("linear", "direct", "buffered", "pipeline") and (args.view != "fixed" or args.target != "ppsspp"):
        parser.error("command list diagnostics require PPSSPP and --view fixed")
    if args.renderer in TOWER_TRIALS and args.view not in SAVE_TRIALS:
        parser.error("tower experiments require a tower view")
    diagnostic = bend_trace or deck_window or (
        args.target == "ppsspp" and args.view in ("current", "bend", "tower-farm") and args.renderer == "window")
    if args.view == "tower-farm" and (args.renderer not in FARM_RENDERERS
            or args.target == "psp" and args.renderer not in ("stable", "sky-cycle")):
        parser.error("use a supported PPSSPP farm comparison or stable / sky-cycle on the PSP")
    if args.view in ("tower-deck", "current", "bend") and args.renderer != "stable" and not diagnostic:
        parser.error("use stable, the supported window trial or a PPSSPP bend trace")
    if (args.view == "tower-water" and args.renderer not in ("sky-cycle", "sky-shallows")
            or args.renderer == "sky-shallows" and args.view != "tower-water"):
        parser.error("select the water channel with sky-cycle or sky-shallows")
    if (args.view == "tower-lines" and args.renderer not in CUTTER_TRIALS
            or args.renderer in BANK_TRIALS and args.view != "tower-lines"):
        parser.error("select a matching tower-lines renderer")
    if args.view in SAVE_TRIALS and (
            args.scenario != "walk" or args.duration != 4 or args.seed != 7 or args.repeat != 1
            or (args.renderer not in ("stable", *TOWER_TRIALS) and not diagnostic)
            or (args.budget_ms != 14 and not bend_trace) or args.terrain != "balanced"
            or args.clip != "standard" or args.rust_opt or args.target == "psp" and (
                args.partition_mib != 55 or args.capture)):
        parser.error("save trial requires one four-second Balanced walk with seed 7, "
                     "on PSP use --partition-mib 55 without capture")
    if args.view in ("geology","underground") and args.target!="ppsspp":
        parser.error("geology diagnostic requires PPSSPP")
    if args.view in ("workshop", "relamp") or args.renderer in LIGHTING:
        if (args.target != "ppsspp" or args.scenario != "build" or args.view not in ("workshop", "relamp")
                or args.renderer not in ("stable", *LIGHTING)):
            parser.error("lighting experiments require the workshop build in PPSSPP")
    elif args.view == "archive":
        if args.target != "ppsspp" or args.scenario != "build" or args.renderer not in ("stable", "ranges", "words"):
            parser.error("archive requires PPSSPP build with stable, ranges or words")
    elif args.view != "full" and args.scenario != "walk":
        parser.error("--view is a walk diagnostic")
    if args.terrain != "balanced" and args.scenario not in ("walk","build","glide"):
        parser.error("profiles require walk, build or glide")
    if not 1 <= args.duration <= 60 or args.repeat < 1:
        parser.error("duration 1..60 seconds, repeat >= 1")
    if not 0 <= args.seed < 2**32:
        parser.error("seed must be an unsigned 32-bit integer")
    if (args.scenario == "glide") != (args.mode in FLIGHTS):
        parser.error("glide requires a flight route as --mode")
    if ((args.scenario == "horizon" and args.mode not in LOD_MODES + ("baseline",))
            or (args.mode in LOD_MODES and args.scenario != "horizon")):
        parser.error("horizon supports baseline, unculled, far, wide and km")
    if ((args.scenario == "stream" and args.mode not in ("baseline", "sliced"))
            or (args.mode == "sliced" and args.scenario != "stream")):
        parser.error("stream supports baseline and sliced")
    if args.scenario in ("panorama","walk","pause","build") and args.mode != "baseline":
        parser.error("scenario requires baseline")
    if (args.scenario == "arch") != (args.mode in MESH_MODES):
        parser.error("arch requires --mode all, visible, greedy or binary")
    if args.scenario != "hello" and args.language != "rust":
        parser.error("geometry scenarios require Rust")
    if args.scenario == "hello" and args.mode != "baseline":
        parser.error("hello is the unmodified reference")
    if args.partition_mib and args.target != "psp":
        parser.error("--partition-mib requires --target psp")
    expected = args.partition_mib * 1048576 if args.partition_mib else None
    os.umask(0o077)
    LOCAL.mkdir(exist_ok=True)
    lock = (LOCAL / "batch.lock").open("a")
    fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
    batch = ROOT / "results" / (datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ-")
                               + secrets.token_hex(3))
    batch.mkdir(parents=True)
    print(batch, flush=True)
    history, rows = [], []
    revision = git("rev-parse", "HEAD")
    dirty = bool(git("status", "--porcelain"))
    for i in range(args.repeat):
        run = secrets.token_hex(8)
        folder = batch / run
        folder.mkdir()
        row = dict(utc=datetime.now(timezone.utc).isoformat(), run_id=run, git=revision,
                   dirty=dirty, expected_partition=expected, target=args.target, language=args.language, scenario=args.scenario, mode=args.mode, seed=args.seed,
                   build_id=f"{args.language}-{run[:12]}", profile="release", rust_opt=args.rust_opt, renderer=args.renderer, clip=args.clip, budget_ms=args.budget_ms, view=args.view, terrain=args.terrain, detail_radius=radius, far_m=far, capture=args.capture,
                   terrain_pass=args.terrain_pass, timeline=args.timeline, duration_s=args.duration, result="failed", reason="", phase="preflight",
                   sdk="pspdev-v20261203" if args.language == "cpp" else
                   "rust-psp-dced052 / nightly-2026-12-15")
        rows.append(row)
        try:
            if git("rev-parse", "HEAD") != revision:
                raise RuntimeError("HEAD changed during batch")
            run_one(row, folder, history)
            if args.target == "psp":
                expected = row["partition_bytes"]
        except (Exception, KeyboardInterrupt) as error:
            row["reason"] = f"{type(error).__name__} {error}"
            if args.target == "psp" and row["phase"] in ("launch", "startup", "measurement", "shutdown"):
                # Observe only. The device may have started even without a reply.
                with (folder / "recovery.log").open("w") as log:
                    try:
                        subprocess.run([sys.executable, ROOT / "tools/device/status.py", "--health"],
                                       stdout=log, stderr=subprocess.STDOUT, timeout=15)
                    except (OSError, subprocess.TimeoutExpired) as exc:
                        print(exc, file=log)
        finally:
            save(batch, rows, args.repeat)
        print(i + 1, run, row["result"], row["reason"] or f'{row["fps"]:.2f} fps',
              row.get("battery_after"), flush=True)
        if row["result"] != "ok":
            return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
