"""Collect a stable Balanced PPSSPP baseline and validate all eleven raw logs."""
import argparse
from pathlib import Path
import secrets
import subprocess
import sys

from render_baseline import CASES, markdown, suite, trial

ROOT = Path(__file__).resolve().parents[2]


def revision():
    if subprocess.check_output(["git", "status", "--porcelain"], cwd=ROOT):
        raise RuntimeError("stable comparisons require a clean working tree")
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()


def command(route, duration):
    scenario, mode, view = route
    return [sys.executable, str(ROOT / "tools/automation/run_benchmark.py"),
            "--target", "ppsspp", "--language", "rust", "--scenario", scenario,
            "--mode", mode, "--view", view, "--renderer", "stable", "--terrain", "balanced",
            "--duration", str(duration), "--budget-ms", "14", "--seed", "7", "--capture"]


def collect(duration):
    head = revision()
    folders = {}
    for name, route in CASES.items():
        print(name, flush=True)
        run = subprocess.run(command(route, duration), cwd=ROOT, text=True, stdout=subprocess.PIPE)
        print(run.stdout, end="", flush=True)
        run.check_returncode()
        if revision() != head:
            raise RuntimeError("HEAD changed during collection")
        batch = Path(run.stdout.splitlines()[0])
        result, = batch.glob("*/result.json")
        folders[name] = result.parent
    return head, folders


def summarize(head, folders, duration):
    rows, links = [], []
    for name, route in CASES.items():
        folder = folders[name]
        row = trial(folder)
        if ((row["scenario"], row["mode"], row["view"]) != route
                or row["git"] != head or row["run_id"] != folder.name or row["target"] != "ppsspp"
                or not row["capture"] or row["duration_s"] != duration or row["seed"] != 7
                or row["budget_ms"] != 14 or row["clip"] != "standard" or row["rust_opt"] is not None):
            raise ValueError(f"{name}: unexpected trial")
        if not (folder / "screen.png").is_file():
            raise ValueError(f"{name}: missing final screenshot")
        rows.append(row)
        source = folder.relative_to(ROOT / "results").as_posix()
        links.append(f"- [{name}](../{source}/screen.png)　[計測値](../{source}/result.json)")
    table = suite(rows)
    return ("# FarCraft PSP　PPSSPP の安定版\n\n"
            f"`{head}`　各 {duration} 秒、シード 7、13×13、512 m、生成予算 14 ms。\n\n"
            "時間は ms。CPU に命令送信と地形生成を含む。GE 待ちは CPU の同期待ち。"
            "GPU 単体の処理時間と実機の描画性能は未計測。"
            "面から WB までは 1 枚あたりの平均。WB は B、容量と空きは KiB。補完と待ちは最大値。\n\n"
            + markdown(table) + "\n\n## 終点の画面と試行記録\n\n" + "\n".join(links) + "\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--duration", type=int, default=2)
    args = parser.parse_args()
    if not 1 <= args.duration <= 60:
        parser.error("duration must be between 1 and 60 seconds")
    git, paths = collect(args.duration)
    body = summarize(git, paths, args.duration)
    report = ROOT / "results/reports" / f"balanced-{git[:8]}-{secrets.token_hex(4)}.md"
    report.parent.mkdir(exist_ok=True, parents=True)
    with report.open("x", encoding="utf-8") as stream:
        stream.write(body)
    print(report)
