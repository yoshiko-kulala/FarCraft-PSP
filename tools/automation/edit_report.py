"""Build an offline comparison of two PPSSPP --edit-frames runs."""
import argparse
import base64
from html import escape
from pathlib import Path
import struct

from play_timing import EDIT_TIMES, compare_play


STYLE = """
*{box-sizing:border-box}body{margin:0;background:#101d25;color:#edfaf9;font:16px/1.6 system-ui,sans-serif}
main{max-width:1080px;margin:auto;padding:32px 18px}h1,h2,h3,p,figure{margin:0}
h1{font-size:clamp(24px,4.6vw,42px);letter-spacing:.01em;line-height:1.3;margin:8px 0 15px}
h2{font-size:24px;margin-bottom:8px}h3{font-size:16px;margin:4px 0 12px}
small,p{color:#c2d5db}header{padding:14px 0 24px}strong{color:#75e6c8}
section,footer{border-top:1px solid #45606c;padding:24px 0}
section{break-inside:avoid}.timing,.pair{display:grid;grid-template-columns:repeat(2,minmax(0,1fr));gap:16px}
article{background:#1b303b;border-radius:12px;padding:18px;margin:12px 0}
article p{font-variant-numeric:tabular-nums}b{font-size:21px}
.track{height:10px;position:relative;background:#10232d;margin:12px 0 3px}
.bar{height:100%;background:#ffb778}.after .bar{background:#75e6c8}
.mark{position:absolute;top:-5px;bottom:-5px;border-left:2px solid white}
fieldset{padding:0;border:0;min-width:0;margin:22px 0 0}legend{font-weight:700;padding:0 0 8px}
label{display:inline-block;background:#283e49;cursor:pointer;padding:5px 10px;
border:1px solid transparent;margin:2px;border-radius:6px;font-variant-numeric:tabular-nums}
input{position:absolute;opacity:0;width:1px;height:1px}
input:focus-visible+label{outline:3px solid #ffd69f}input:checked+label{background:#75e6c8;color:#10232d}
.pair{display:none}figure{min-width:0}figcaption{color:#d5e3e9;font-size:14px;padding:10px 0 6px}
.screen{border-radius:6px;overflow:hidden;aspect-ratio:480/272}
img{width:100%;display:block;image-rendering:pixelated}img.padded{width:106.666667%}
code{display:block;color:#bcd5df;overflow-wrap:anywhere;margin:3px 0 14px}
@media(max-width:690px){.timing,.pair{grid-template-columns:1fr;gap:6px}article{margin:6px 0}main{padding:15px 12px}}
"""


def screen(path, caption):
    buf = path.read_bytes()
    if buf[:8] != b"\x89PNG\r\n\x1a\n" or len(buf) < 24 or buf[12:16] != b"IHDR":
        raise ValueError("expected PPSSPP PNG")
    w, h = struct.unpack(">II", buf[16:24])
    if h != 272 or w not in (480, 512):
        raise ValueError("unexpected framebuffer dimensions")
    cls = "padded" if w == 512 else "visible"
    data = base64.b64encode(buf).decode("ascii")
    return (f'<figure><figcaption>{caption}</figcaption><div class="screen">'
            f'<img class="{cls}" alt="{caption}" src="data:image/png;base64,{data}"></div></figure>')


def measurements(label, row, key, scale):
    peak = row["peak_work_us"] / 1000
    refresh = 1000 / 59.94
    return f"""<article class="{key}"><h3>{label}</h3>
<b>{row["fps"]:.3f} fps</b>　1% Low {row["low_1pct_fps"]:.3f}
<p>交換間隔 {row["frames"]} 件　VBlank 逸失 {row["missed_vblanks"]} 回</p>
<div class="track"><div class="bar" style="width:{peak/scale:.3%}"></div>
<div class="mark" style="left:{refresh/scale:.3%}"></div></div>
<p>処理最大 {peak:.3f} ms</p></article>"""


def inspection(name, event, title, runs, comparison):
    group = f"{name}-{event}"
    default = EDIT_TIMES.index(68)
    output = [f"<fieldset><legend>{title}　撮影指定時刻（ms）</legend>"]
    rules, pairs = [], []
    for index, ms in enumerate(EDIT_TIMES):
        slot = f"{group}-{index}"
        selected = " checked" if index == default else ""
        output.append(f'<input type="radio" id="t-{slot}" name="{group}"{selected}>'
                      f'<label for="t-{slot}">{ms:+d}</label>')
        rules.append(f"#t-{slot}:checked~#p-{slot}{{display:grid}}")
        pairs.append(f'<div class="pair" id="p-{slot}">')
        for key, (folder, label) in runs.items():
            info = comparison[key]["edits"][event]
            caption = (f'{label}　反映 {info["vblanks"]} VBlank　'
                       f'最終像 +{info["settled_capture_ms"]} ms')
            pairs.append(screen(folder / f"{name}-edit-{event}-{ms:+04d}.png", caption))
        pairs.append("</div>")
    return "".join(output + pairs) + "</fieldset>", "".join(rules)


def report(left, right, a="比較元", b="試験版"):
    runs = {"before": (left, escape(a)), "after": (right, escape(b))}
    rules, sections = [STYLE], []
    identities = {}
    for name, title, events in [("archive", "大きな島で建築", ("ブロックを設置",)),
                                ("workshop", "照明 32 個の作業場", ("床を 1 マス掘る", "次の 1 マスを掘る"))]:
        comparison = compare_play(name, left, right, check_edits=True)
        sections.append(f'<section><h2>{title}</h2><div class="timing">')
        scale = max(20, *(comparison[key]["peak_work_us"] / 1000 for key in runs))
        for key, (_, label) in runs.items():
            row = comparison[key]
            if identities.setdefault(key, row["sha256"]) != row["sha256"]:
                raise ValueError("PBP changed between scenarios")
            sections.append(measurements(label, row, key, scale))
        sections.append('</div><small>白線は 1 回の画面更新に使える約 16.68 ms。棒は CPU 処理と GE 完了待ちの合計の最大値。</small>')
        for i, event in enumerate(events):
            pane, selector = inspection(name, i, event, runs, comparison)
            rules.append(selector)
            sections.append(pane)
        sections.append("</section>")
    foot = "".join(f'<small>{label}</small><code>{escape(identities[k])}</code>'
                   for k, (_, label) in runs.items())
    return f"""<!doctype html><html lang="ja"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>FarCraft PSP　編集の反映と画面更新</title><style>{''.join(rules)}</style>
<main><header><strong>FARCRAFT PSP　／　PPSSPP　・　13×13　・　512 m</strong>
<h1>編集した地形が見えるまで</h1>
<p>時刻を選ぶと、同じボタン入力の前後を見比べられます。時刻はエミュレーターに撮影を依頼した値です。実機の遅延は未計測です。</p>
</header>{''.join(sections)}
<footer><p>反映は入力を受けたフレームから、地形の面数が変わって生成待ちが空になるまでの VBlank 数。
最終像は最後の画像と同じ表示が続き始めた最初の撮影指定時刻です。メニューをまたぐ時間は集計から外しました。
1% Low は時間が長かった上位 1% のフレームの平均所要時間から計算しています。</p>
<h3>計測した PBP の SHA-256</h3>{foot}</footer></main></html>"""


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--labels", nargs=2, default=("比較元", "試験版"))
    args = parser.parse_args()
    page = report(args.before, args.after, *args.labels)
    with args.output.open("x", encoding="utf-8") as handle:
        handle.write(page)
