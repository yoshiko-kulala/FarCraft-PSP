"""Explicit stop/unload test. Never accepts a user-provided module ID."""
import fcntl
import os
import shutil
import subprocess
import tempfile

from link import Link, ROOT
from status import mode


def main():
    local = ROOT / ".local"
    if mode() != ["psplink"]:
        raise RuntimeError("PSPLink Type B required")
    with (local / "batch.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        folder = ROOT / "build/lifecycle"
        shutil.copytree(ROOT / "experiments/cpp/lifecycle", folder, dirs_exist_ok=True)
        subprocess.run(["make", "-C", folder], timeout=40, check=True)
        with (local / "client.lock").open("a") as client:
            fcntl.flock(client, fcntl.LOCK_EX | fcntl.LOCK_NB)
            with tempfile.NamedTemporaryFile(dir=local, delete=False) as tmp:
                tmp.write((folder / "lifecycle.prx").read_bytes())
            os.replace(tmp.name, local / "hostfs/lifecycle.prx")
            with tempfile.NamedTemporaryFile(dir=local, delete=False) as tmp:
                tmp.write(b'{"builds":[{"id":"lifecycle","path":"lifecycle.prx"}]}')
            os.replace(tmp.name, local / "lifecycle.json")
        with Link(interactive=True) as link:
            mods = link.call("psp_list_modules")
            if mods["partial"] or any(m["name"].strip().startswith("PV") for m in mods["modules"]):
                raise RuntimeError("check existing modules")
            before = link.call("psp_memory_info")
            uid = link.call("psp_launch", id="lifecycle", timeout=18)["uid"]
            for action in ("stop", "unload"):
                info = link.call("psp_module_info", uid=uid)
                if info["name"] != "PVLifecycle" or info["uid"] != uid:
                    raise RuntimeError("unexpected module identity")
                reply = link.call(f"psp_{action}_module", uid=uid)
                print(reply)
                if reply["state"] != {"stop": "stopped", "unload": "unloaded"}[action]:
                    raise RuntimeError("unexpected module state")
            after = link.call("psp_memory_info")
            mods = link.call("psp_list_modules")
            if before != after or mods["partial"] or any(m["uid"] == uid for m in mods["modules"]):
                raise RuntimeError("module cleanup incomplete")
            print("OK", after)


if __name__ == "__main__":
    os.umask(0o077)
    os.environ["PV_LIFECYCLE"] = "1"
    main()
