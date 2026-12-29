"""One RemoteJoy debug pass with a dedicated manifest. Reset PSPLink afterwards."""
import argparse
import fcntl
import json
import os
import secrets
import subprocess
import tempfile
from time import sleep

from link import Link, ROOT
from status import mode


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--existing-joy-uid", help="only for a verified current RemoteJoy session")
    existing = parser.parse_args().existing_joy_uid
    local = ROOT / ".local"
    if mode() != ["psplink"]:
        raise RuntimeError("expected PSPLink")
    run = secrets.token_hex(8)
    with (local / "batch.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        subprocess.run([ROOT / "tools/setup/build.sh", "cpp", "psp", "10"], check=True,
                       timeout=90, env=dict(os.environ, PV_RUN=run, PV_CAPTURE="1"))
        files = {"pad": ROOT / "build/cpp/pvhello.prx",
                 "remotejoy": local / "src/pspdev-psplinkusb/tools/remotejoy/remotejoy.prx"}
        with (local / "client.lock").open("a") as client:
            fcntl.flock(client, fcntl.LOCK_EX | fcntl.LOCK_NB)
            for name, src in files.items():
                with tempfile.NamedTemporaryFile(dir=local, delete=False) as tmp:
                    tmp.write(src.read_bytes())
                os.replace(tmp.name, local / f"hostfs/{name}.prx")
            with tempfile.NamedTemporaryFile(dir=local, delete=False, mode="w") as tmp:
                json.dump({"builds": [{"id": k, "path": k + ".prx"} for k in files]}, tmp)
            os.replace(tmp.name, local / "input.json")
        with Link(interactive=True) as link:
            mods = link.call("psp_list_modules")
            p = link.call("psp_device_info")
            if (mods["partial"] or not p["externalPower"] or (p["batteryPercent"] or 0) < 10
                    or link.call("psp_get_exceptions")["exceptions"]
                    or any(m["name"].strip('" ') in ("PVHello", "PVLifecycle") for m in mods["modules"])):
                raise RuntimeError("check power and loaded modules")
            joy = [m["uid"] for m in mods["modules"] if m["name"] == "RemoteJoy"]
            if joy != ([existing] if existing else []):
                raise RuntimeError("unexpected RemoteJoy session")
            if not existing:
                print(link.call("psp_launch", id="remotejoy", timeout=18))
            print("RemoteJoy loaded. Release controls and reset PSPLink after this test.")
            sleep(0.5)
            cursor = link.call("psp_get_logs", stream="stdout")["nextCursor"]
            uid = link.call("psp_launch", id="pad", timeout=18)["uid"]
            ready = link.call("psp_wait_for_output", stream="stdout", literal=f"PV {run} START",
                              cursor=cursor, timeout_ms=3000)
            if not ready["matched"] or link.call("psp_module_info", uid=uid)["name"] != "PVHello":
                raise RuntimeError("input probe not active")
            try:
                print(link.call("psp_press", buttons=["cross"], duration_ms=250))
                print(link.call("psp_analog", x=255, y=0, duration_ms=250))
                print(link.call("psp_sequence", steps=[
                    {"kind": "press", "buttons": ["square"], "duration_ms": 250},
                    {"kind": "wait", "duration_ms": 100}]))
                print(link.call("psp_capture_video", frames=5, timeout=15))
            finally:
                print(link.call("psp_release"))
            log = link.call("psp_wait_for_output", stream="stdout", literal=f"PV {run} END",
                            cursor=ready["nextCursor"], timeout_ms=10000, timeout=14)
            print(log["text"])
            if not log["matched"] or f"PAD {run} CROSS=1 SQUARE=1 ANALOG=1" not in log["text"]:
                raise RuntimeError("input delivery not verified")


if __name__ == "__main__":
    os.umask(0o077)
    os.environ["PV_INPUT_TEST"] = "1"
    main()
