"""One synchronous JSON-RPC session. No retry of device requests."""
import json
from pathlib import Path
import select
import subprocess
from time import monotonic

ROOT = Path(__file__).resolve().parents[2]


class Link:
    def __init__(self, interactive=False):
        self.args = [ROOT / "tools/device/mcp.sh"]
        if interactive:
            self.args.append("--interactive")
        self.serial = 0

    def __enter__(self):
        self.proc = subprocess.Popen(self.args, stdin=subprocess.PIPE, stdout=subprocess.PIPE)
        try:
            self.request("initialize", {"protocolVersion": "2025-11-25", "capabilities": {},
                                        "clientInfo": {"name": "farcraft-psp", "version": "0.1"}})
            self.send({"method": "notifications/initialized"})
            return self
        except BaseException:
            self.__exit__()
            raise

    def __exit__(self, *exc):
        self.proc.stdin.close()
        try:
            self.proc.wait(timeout=3)
        except subprocess.TimeoutExpired:
            self.proc.kill()
            self.proc.wait()
        self.proc.stdout.close()

    def send(self, obj):
        self.proc.stdin.write(json.dumps({"jsonrpc": "2.0", **obj}).encode() + b"\n")
        self.proc.stdin.flush()

    def request(self, method, params, timeout=8):
        self.serial += 1
        self.send({"id": self.serial, "method": method, "params": params})
        deadline = monotonic() + timeout
        buf = bytearray()
        while not buf.endswith(b"\n"):
            if not select.select([self.proc.stdout], [], [], max(0, deadline - monotonic()))[0]:
                raise TimeoutError(f"MCP {method} timeout")
            part = self.proc.stdout.read1(65536)
            if not part or len(buf) > 2**22:
                raise RuntimeError("MCP stopped or oversized response")
            buf.extend(part)
        reply = json.loads(buf)
        if reply.get("id") != self.serial or "error" in reply:
            raise RuntimeError(str(reply.get("error", "wrong MCP response")))
        return reply["result"]

    def call(self, name, timeout=8, **args):
        result = self.request("tools/call", {"name": name, "arguments": args}, timeout)
        data = result.get("structuredContent", {})
        if result.get("isError") or not data.get("ok"):
            raise RuntimeError(f"{name} {data}")
        return data
