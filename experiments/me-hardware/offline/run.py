"""Offline only. python3 -I -B -S experiments/me-hardware/offline/run.py"""
import csv
import io
import json
import os
import sys
from collections import Counter
from dataclasses import asdict
from html import escape
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from memory import REFERENCE_CPU, REFERENCE_ME, budgets, required
from monitor import Decision, Memory, Power, STAGES, OBSERVED, clean, failures


# Normalized excerpts of recorded trial aggregates, never generated samples.
# Source paths identify the records, not input paths. No raw log reader.
REPLAY = (
    ("phase0_stage4", "phase-0.md L64-74", 100, 51, 53_456_640, 53_456_640, 12, 3600),
    ("phase0_stage5", "phase-0.md L64-74", 3, 55, 57_650_944, 57_650_944, 12, 3600),
    ("phase0_24", "phase-0.md L50-57", 2, 24, 25_149_440, None, None, None),
    ("terrain_return", "experiments.md L258-261", 10, 55, 57_655_296, 57_655_296, 100, 4150),
)


def historical():
    for name, citation, trials, mib, pre, post, charge, voltage in REPLAY:
        before = Memory(mib, pre, pre)
        after = None if post is None else Memory(mib, post, post)
        memory_status = "unknown" if after is None else (after.compare(before) or "recovered")
        # No trustworthy temperature, ME observations or stop receipt in these
        # old aggregate reports. Record recovery separately from eligibility.
        power_status = "unknown" if charge is None else Power(True, charge, None).check([])
        yield dict(name=name, source="docs/benchmarks/" + citation, trials=trials,
                   partition_mib=mib, baseline_free_largest=pre, after_free_largest=post,
                   percent=charge, millivolts=voltage, celsius=None,
                   power_status=power_status, memory_status=memory_status,
                   **asdict(Decision("history", "incomplete_history")))


def simulate():
    normal = (clean(stage, mib) for stage in STAGES for mib in OBSERVED)
    for case in (*normal, *failures()):
        trial = case.trial(required(case.stage))
        decision = trial.evaluate()
        reads = trial.observations.reads, trial.results.reads
        again = trial.evaluate()
        stable = (decision is again and reads == (trial.observations.reads, trial.results.reads))
        passed = (stable and decision.reason == case.expect and not decision.advance
                  and not decision.deployment and
                  (decision.review_candidate is None or decision.reason == "review_only"))
        yield dict(name=case.name, stage=case.stage, source="synthetic",
                   partition_mib=case.events[0].memory.partition_mib,
                   expected=case.expect, passed=passed, observations=reads[0], receipts=reads[1],
                   **asdict(decision))


def report():
    cases, history = list(simulate()), list(historical())
    controls = sum(c["expected"] == "review_only" for c in cases)
    return dict(schema=1, mode="dry-run", deployment=False, advance=False,
                warning="NOT TESTED ON HARDWARE / DO NOT DEPLOY",
                summary=dict(synthetic=len(cases), nominal=controls,
                             faults=len(cases) - controls, passed=sum(c["passed"] for c in cases),
                             history_groups=len(history),
                             history_stopped=sum(c["reason"] == "incomplete_history" for c in history)),
                reasons=dict(Counter(c["reason"] for c in cases)),
                reference_ppsspp_only_pt_load=dict(cpu=REFERENCE_CPU, me=REFERENCE_ME),
                cases=cases, history=history, memory=list(budgets()))


def table(headers, rows):
    head = "".join(f"<th scope=col>{escape(h)}</th>" for h in headers)
    body = []
    for row in rows:
        cells = "".join(f"<td>{escape(str(value if value is not None else '―'))}</td>"
                        for value in row)
        body.append(f"<tr>{cells}</tr>")
    return f'<div class=scroll><table><thead><tr>{head}</tr></thead><tbody>{"".join(body)}</tbody></table></div>'


def page(data):
    summary = data["summary"]
    history = table(("記録群", "試行", "区画 MiB", "空きと最大 B", "復帰", "給電判定", "根拠"),
                    ((e["name"], e["trials"], e["partition_mib"],
                      f'{e["baseline_free_largest"]:,}', e["memory_status"],
                      e["power_status"], e["source"]) for e in data["history"]))
    cases = table(("ケース", "段階", "区画 MiB", "最終観測", "判定", "期待値", "模擬照合", "次のレビュー候補"),
                  ((c["name"], c["stage"], c["partition_mib"], c["phase"], c["reason"],
                    c["expected"], "一致" if c["passed"] else "要調査", c["review_candidate"])
                   for c in data["cases"]))
    charts = []
    samples = [m for m in data["memory"] if m["partition_mib"] == 24]
    for m in samples:
        label = (f'{m["distance_m"]} m　{m["phase"]}' if m["distance_m"]
                 else m["profile"])
        charts.append((label, f'{m["planned_p2"]:,}', f'{m["free_after"]:,}', f'{m["margin"]:,}'))
    bars = "".join(
        f'<div class="bar"><span>{m["distance_m"]} m</span>'
        f'<div class="track"><div class="fill" style="width:{100*m["planned_p2"]/m["observed_free"]:.3f}%"></div></div>'
        f'<b>{m["margin"]:+,} B</b></div>'
        for m in samples if m["phase"] == "peak" and m["distance_m"])
    return f"""<!doctype html><html lang=ja><meta charset=utf-8>
<meta name=viewport content="width=device-width, initial-scale=1">
<title>HW-10・12　メモリと終了判定</title>
<style>
body{{font-family:system-ui,sans-serif;color:#122639;background:#f4f6f7;margin:auto;max-width:1100px;padding:2rem 4vw;line-height:1.7}}
h1{{font-size:clamp(1.4rem,4vw,2rem)}}h2{{margin:2rem 0 .5rem}}b{{font-variant-numeric:tabular-nums}}
strong{{color:#8c3313}}a{{color:#03665b}}.scroll{{overflow:auto}}
table{{border-collapse:collapse;font-size:.88rem;white-space:nowrap;width:100%;font-variant-numeric:tabular-nums}}
th,td{{text-align:left;padding:.5rem .7rem;border-bottom:1px solid #d9e0e2}}
th{{background:#173950;color:white}}tr:nth-child(odd){{background:white}}
.bar{{display:grid;grid-template-columns:4.5em auto 7em;gap:.6em;padding:.3em 0;align-items:center}}
.track{{background:#e5b89e}}.fill{{height:1em;background:#007865}}.bar b{{text-align:right}}
</style>
<main><strong>{data["warning"]}</strong>
<h1>HW-10・12　メモリと終了判定</h1>
<p>オフライン専用　模擬 {summary["synthetic"]} 件中 <b>{summary["passed"]} 件</b> が期待値と一致。
正常系 {summary["nominal"]} 件、異常系 {summary["faults"]} 件。過去の集計 {summary["history_groups"]} 群は別枠。
全件で実機投入、次段階への自動移行は不可。</p>
<p><a href="report.json">全結果 JSON</a>　<a href="memory.csv">全予算 CSV</a>
<a href="cases.csv">模擬判定 CSV</a>　<a href="history.csv">記録再生 CSV</a></p>
<h2>24 MiB 条件のピーク見積り</h2>
<p>緑が計上額、薄橙が未使用分。棒全体は待機時の空き 25,149,440 B。
右端の数値はさらに 2 MiB を残した場合の余裕。VRAM は別枠。
2048 m はこの条件で余裕が不足する。</p>
{bars}
<p>ゲームの設計試算。停止・GE 完了を確認できなければ exit へ進まずピーク相当を保持する。
51・55 MiB 条件と費目別の計算は CSV に収録。</p>
{table(("構成", "予算 B", "残り B", "予備控除後 B"), charts)}
<h2>過去の通常版記録</h2>
<p>文書化済みの集計から再生。復帰の記録はあるが温度や ME 停止証跡が欠けるため全群を保留。
unknown は欠測、temperature は温度判定不能。新規の端末観測はない。</p>
{history}
<h2>正常系と異常注入</h2>
<p>review_only は次に確認する項目の提案。期待値と実際の停止理由を各行で照合。
すべての模擬入力は独立し、再送も連続起動も行わない。</p>
{cases}</main></html>"""


def csv_text(rows):
    output = io.StringIO(newline="")
    writer = csv.DictWriter(output, fieldnames=rows[0].keys(), lineterminator="\n")
    writer.writeheader()
    writer.writerows(rows)
    return output.getvalue()


def outputs(data):
    return {"report.json": json.dumps(data, ensure_ascii=False, indent=2) + "\n",
            "memory.csv": csv_text(data["memory"]), "cases.csv": csv_text(data["cases"]),
            "history.csv": csv_text(data["history"]), "index.html": page(data)}


def save(files):
    # The only write sink. Traverse fixed directories relative to this worktree.
    # Never follow an existing output directory symlink or truncate another file
    # through a hard link. The final component is replaced atomically.
    flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW
    directory = os.open(HERE.parents[2], flags)
    try:
        for item in ("results", "hw", "offline"):
            try:
                os.mkdir(item, dir_fd=directory)
            except FileExistsError:
                pass
            child = os.open(item, flags, dir_fd=directory)
            os.close(directory)
            directory = child
        for name in ("report.json", "memory.csv", "cases.csv", "history.csv", "index.html"):
            pending = f".{name}.pending"
            fd = os.open(pending, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW,
                         mode=0o644, dir_fd=directory)
            try:
                with os.fdopen(fd, "w", encoding="utf8", newline="") as stream:
                    stream.write(files[name])
                os.replace(pending, name, src_dir_fd=directory, dst_dir_fd=directory)
            except BaseException:
                os.unlink(pending, dir_fd=directory)
                raise
    finally:
        os.close(directory)


def main(args):
    if args not in ([], ["--dry-run"]):
        raise SystemExit("offline-only usage: run.py [--dry-run]")
    data = report()
    save(outputs(data))
    print("DRY-RUN", data["warning"], data["summary"])
    if data["summary"]["passed"] != data["summary"]["synthetic"]:
        raise SystemExit(1)


if __name__ == "__main__":
    main(sys.argv[1:])
