"""Render a portable Japanese report with no external assets or scripts."""
from base64 import b64encode
import csv
import os
from pathlib import Path
import re
from statistics import median

out = Path(os.environ["OUTPUT"])


def load(name):
    with (out / f"{name}.csv").open() as f:
        return list(csv.DictReader(f))


def table(header, rows):
    columns = "".join(f"<th>{x}</th>" for x in header.split())
    cells = "".join("<tr>" + "".join(f"<td>{v}</td>" for v in row) + "</tr>" for row in rows)
    return f'<div class="scroll"><table><thead><tr>{columns}</tr></thead><tbody>{cells}</tbody></table></div>'


def bars(rows, first, second, title):
    limit = max(max(a, b) for _, a, b in rows)
    plot = f'<h2>{title}</h2><p class="legend"><i></i>{first}　<i></i>{second}　単位 ms</p>'
    for label, a, b in rows:
        plot += f'<div class="row"><strong>{label}</strong><div>'
        for v in (a, b):
            plot += f'<div class="bar"><span style="width:{v/limit*100:.2f}%"></span>{v:.2f}</div>'
        plot += '</div></div>'
    return plot


log = (out / "stream.log").read_text()
matrix = re.findall(r"STREAM OK side=(\d+) far=(\d+) matched=(\d+) cancelled=(\d+)", log)
if len(matrix) != 9 or "SC FALLBACK OK stale=1" not in log or "stopped=1" not in log:
    raise ValueError("stream validation incomplete")
screen = b64encode((out / "stream.png").read_bytes()).decode()
route, stages, delay, groups = map(load, ["route", "stages", "delay", "batch"])
labels = dict(cold="初期生成", walk="歩行", build="建築", high="高空", glide30="滑空 30 m/s",
              turn="急旋回", stop="停止", jump="長距離移動")


def ms(side, far, mode, metric="wall_us", phase=None):
    times = []
    for trial in "123":
        items = [r for r in route if r["side"] == side and r["far"] == far and r["backend"] == mode
                 and r["trial"] == trial and (phase is None or phase == r["phase"])]
        if len(items) != (8 if phase is None else 1):
            raise ValueError("missing frame group")
        times.append(sum(int(x[metric] or 0) for x in items))
    return median(times) / 1000


def batch_ms(d, w):
    return median(int(r["wall_us"]) for r in groups if r["delay_us"] == d and r["width"] == w)/1000


rows = [[f"{s}×{s}", f"{f} m", f"{int(n):,}", c,
         *[f"{ms(s, f, m, k):.2f}" for m in ("cpu", "async") for k in ("wall_us", "main_us")]]
        for s, f, n, c in matrix]
timing = [(label, ms("13", "512", "cpu", phase=p), ms("13", "512", "async", phase=p))
          for p, label in labels.items()]
batch = [(f"{int(d)/1000:g} ms", batch_ms(d, "1"), batch_ms(d, "4"))
         for d in ("0", "100", "250", "500", "1000")]
by_stage = {r["stage"]: int(r["median_ns"]) for r in stages}
kernel = [[r["stage"], r["input_bytes"], r["output_bytes"], f'{int(r["median_ns"])/1000:.2f}',
           f'{int(r["p95_ns"])/1000:.2f}'] for r in stages]
latency = [[r["delay_us"], *(f'{int(r[k])/1000:.2f}' for k in ["wall_us", "main_us", "p95_us"])]
           for r in delay]
doc = """<!doctype html><html lang="ja"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>FarCraft PSP | Media Engine 試験記録</title><style>
*{box-sizing:border-box}body{margin:0;background:#f6f7f3;color:#152e32;font:15px/1.7 system-ui,sans-serif}
main,header>div{max-width:1000px;margin:auto;padding:32px 4%}header{background:#12232a;color:white}
small{color:#7ce5c6;letter-spacing:.12em}h1{margin:8px 0 20px;font-size:clamp(24px,4vw,40px)}
h2{margin:34px 0 12px;font-size:21px;border-top:1px solid #c6d5cd;padding-top:22px}
.grid{display:grid;grid-template-columns:1fr 1.2fr;gap:20px;align-items:center}
b{color:#acff97;font-size:38px;display:block;font-variant-numeric:tabular-nums}
img{display:block;width:100%;image-rendering:pixelated}p{margin:9px 0 17px}
.scroll{overflow:auto}table{width:100%;border-collapse:collapse;white-space:nowrap}
th,td{text-align:right;padding:7px 10px;border-bottom:1px solid #d6e0db;font-variant-numeric:tabular-nums}
th{background:#e2ece6}th:first-child,td:first-child{text-align:left}
.row{display:grid;grid-template-columns:110px 1fr;align-items:center;border-bottom:1px solid #dfe7df}
.row>div{margin:6px 70px 6px 0}.bar{display:flex;align-items:center;font-size:12px;font-variant-numeric:tabular-nums}
.bar span,.legend i{height:10px;background:#307ab4;margin-right:8px;flex-shrink:0}
.bar+.bar span,.legend i+i{background:#008267}.legend i{display:inline-block;width:20px}
@media(max-width:650px){.grid{display:block}.scroll{font-size:13px}.row{grid-template-columns:95px 1fr}}
</style>"""
doc += f"""<header><div><small>FARCRAFT PSP　 /　 ME-1 – ME-7</small>
<h1>Media Engine の生成結果と処理時間</h1><div class="grid"><section>PPSSPP 2.0.2　独自起動
<b>{sum(int(m[2]) for m in matrix):,} 件一致</b>
9 条件で CPU と ME の頂点列を照合。<br>停止時に {sum(int(m[3]) for m in matrix)} 件を破棄。
<p>実機、MIST、描画 fps は未検証。</p></section>
<img alt="完了した近景と遠景の頂点を上から見た比較" src="data:image/png;base64,{screen}"></div>
</div></header><main>
<p>左図は 13×13 チャンクの詳細地形、右図は 512 m 設定の遠景。生成済み頂点をメイン CPU が俯瞰表示した。</p>
<h2>9 条件の走行試験</h2>
<p>一致・取消は PPSSPP の件数。時間は PC 上の各行程の合計を 3 回測った中央値（ms）。
主処理はメイン側の投入・確認・検算区間の経過時間で、待機と停止区間を除く。</p>
{table('詳細 遠景 一致 取消 逐次合計 逐次主処理 非同期合計 非同期主処理',rows)}
{bars(timing,'逐次','別スレッド','13×13・512 m での行程別完了時間')}
<p>主処理が短くても、全件完了にはワーカーの待ち時間が加わる。各区間は新規生成分を処理し終えるまでを測定した。</p>
{bars(batch,'1 件ずつ','4 件ずつ','通信遅延と一括投入')}
<p>縦軸は投入 1 回に加えた模擬遅延。近景 48 件と遠景 48 件を同時に 1 組だけ投入し、3 回の中央値を比較。</p>
<h2>4 枠のキューで 1 件ずつ投入</h2>
<p>同じ 96 件を各 1 回測定。P95 はキュー待ちを含む 1 件の遅延。</p>
{table('追加遅延(µs) 合計(ms) 主処理(ms) P95(ms)',latency)}
<h2>各処理の所要時間とデータ量</h2>
<p>PC の予約量は 1 枠 {int(stages[0]["reserved_bytes"]):,} B。遠景の格子点を共有すると、
各頂点で再計算する場合に比べ処理時間は {by_stage["Far"]/by_stage["FarDirect"]:.1%} になった。
通常版の遠景も格子点を共有する。入力・出力は論理サイズ。測定は 128 回。</p>
{table('処理 入力(B) 出力(B) 中央値(µs) P95(µs)',kernel)}
</main></html>"""
(out / "index.html").write_text(doc)
