"""Build a local, offline PPSSPP ONLY dashboard. No CDN or network requests."""
import csv
import re
from html import escape
from metrics import out, log

def read(name):
    with (out/f"{name}.csv").open() as f:
        return list(csv.DictReader(f))

def table(header,rows):
    head="".join(f"<th>{s}</th>" for s in header.split())
    body="".join("<tr>"+"".join(f"<td>{v}</td>" for v in row)+"</tr>" for row in rows)
    return f'<div class="scroll"><table><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table></div>'

def photo(file,label):
    path=f'PPSSPP_ONLY-{file}.png'
    assert (out/path).exists()
    return f'<figure><a href="{path}"><img loading="lazy" src="{path}" alt="{label}"></a><figcaption>{label}</figcaption></figure>'

def graph(values,title,unit,color="#3cdebc"):
    m=max(max(values),1)
    points=" ".join(f"{i*940/(len(values)-1):.2f},{120-114*v/m:.2f}" for i,v in enumerate(values))
    return f'''<div class="graph"><strong>{title}</strong><span>最大 {m:,} {unit}</span>
    <svg viewBox="0 0 940 125" preserveAspectRatio="none" role="img" aria-label="{title}">
    <path stroke="#294052" d="M0 5H940 M0 62H940 M0 120H940"/>
    <polygon points="0,120 {points} 940,120" fill="{color}" opacity=".14"/>
    <polyline fill="none" stroke="{color}" stroke-width="2" points="{points}"/></svg>
    <div class="axis"><span>0　建築</span><span>140　高空滑空</span><span>315　降下</span><span>494　着地</span></div></div>'''

def bar(n,limit):
    return f'<div class="bar"><i style="width:{100*n/limit:.2f}%"></i></div>'

def build_report():
    widths=read("batches")
    ranges=read("ranges")
    windows=read("windows")
    rgb=read("rgb")
    time=read("temporal")
    pc=read("pc")
    peaks=max(time,key=lambda r:int(r["strong"]))
    asynchronous=read("async-rgb")[0]
    names={"tour-cpu":"CPU","split-tour":"ME 列＋CPU メッシュ","tour-me":"ME 同期","async-tour":"ME 非同期"}
    raw={name:log(name) for name in names}
    a=raw["async-tour"][1]
    end=raw["async-tour"][2]
    stress=log("async-stress")[2]
    assert sum(int(r["differing"]) for r in rgb)==0
    maxrange=read("max")
    moving=read("moving-batch")
    assert int(maxrange[1]["changed"])==0 and len(moving)==5
    n=sum(int(r["frames"]) for r in rgb)
    assert n==1221 and len(pc)==14670
    n+=int(maxrange[1]["frames"])+(len(moving)-1)*181
    paired=next(r for r in windows if r["name"]=="async-tour" and r["first"]=="140")
    from PIL import Image, ImageChops
    for shot in ("title","explore","built","saved","restored"):
        def frame(v):
            return Image.open(out/f"PPSSPP_ONLY-{v}-{shot}.png").convert("RGB")
        for variant in ("cpu","me"):
            assert ImageChops.difference(frame("baseline"),frame(variant)).getbbox() is None
    for v in ("me","cpu","baseline"):
        for step in ("save","load","free"):
            path=out/f"PPSSPP_ONLY-{v}-{step}.log"
            text=path.read_text(errors="replace")
            assert "FC EXIT" in text and "sceKernelExitGame" in text
    reg=(out.parent/"me/stream.log").read_text(errors="replace")
    pairs=re.findall(r"matched=(\d+) cancelled=(\d+)",reg)
    assert tuple(map(sum,zip(*[(int(x),int(y)) for x,y in pairs])))==(16005,117)
    stack=(out/"callgraph.txt").read_text().splitlines()[0]
    lod=re.findall(r"LOD step=(\d+) n=(\d+) mae=([.\d]+) max=([.\d]+)",(out/"pc.log").read_text())
    versions=[]
    for mode in ("Cpu","Split","Full"):
        rows=[r for r in pc if r["mode"]==mode]
        row=rows[-1]
        assert int(row["queue"])==0 and int(row["inflight"])==0
        sec=sum(int(r["wall_us"]) for r in rows)/1e6
        count=lambda k:int(row[k])
        mx=lambda k:max(int(r[k]) for r in rows)
        versions.append([mode,round(sec,3),round((count("cpu")+count("chunks"))/sec,1),
                         round((count("far")+count("scfar"))/sec,1),mx("queue"),mx("fill"),
                         sum(int(r["gap"]) for r in rows),round(mx("oldest_us")/1000,2),
                         round(count("wait_us")/1000,2),count("fallback"),count("waste"),count("discarded"),
                         f'{mx("bytes")/1048576:.2f}'])
    cold=[]
    for k,label in names.items():
        load,frames,last=raw[k]
        cold.append([label,load["near_us"]/1000,load["far_us"]/1000,last["done"],last["cols"],
                     last["chunks"],last["cpu"],last["far"],last["scfar"],last["cancelled"],
                     last["fallback"],max(r["queue"] for r in frames),frames[-1]["gaps"]])
    flight=[]
    for r in windows:
        if r["first"]=="140":
            flight.append([names[r["name"]]]+[r[k] for k in "ms sc_ms near_s far_s response_ms swap_ms wait_ms fill".split()])
    pressure=[]
    for speed,r in zip((0,5,15,30,60,100),[x for x in windows if x["name"]=="async-stress"],strict=True):
        pressure.append([speed]+[r[k] for k in "frames near_s far_s response_ms swap_ms queue fill gaps fallback cancelled".split()])
    idle=sum(r["inflight"] for r in a[140:315])
    host=(out/"tests.log").read_text()
    tests=sum(map(int,re.findall(r"test result: ok. (\d+) passed",host)))
    assert "67 passed; 0 failed" in (out.parent/"me/engine.log").read_text()
    assert tests>=17 and len(lod)==4 and len(pairs)==9
    print(f"tests={tests}, n={n}, async={end}, peak={peaks}, flight={idle}")
    body=f'''<!doctype html><html lang="ja"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>FarCraft · ME 08–15 · PPSSPP ONLY</title>
<style>
*{{box-sizing:border-box}}body{{margin:0;background:#0b1620;color:#e2edf2;font:16px/1.8 system-ui,sans-serif}}
main{{max-width:1200px;margin:auto;padding:3vw}}a{{color:#69e6c7;text-underline-offset:4px}}
h1,h2,h3{{line-height:1.4;letter-spacing:.01em}}h1{{font-size:clamp(26px,4vw,52px);margin:16px 0}}
h2{{margin:8px 0 20px;font-size:clamp(21px,3vw,29px)}}h3{{margin:28px 0 10px;font-size:19px}}
header,section{{margin-bottom:40px}}section{{border-top:1px solid #2c4153;padding-top:26px}}
p,li{{color:#c0d1dd}}small,figcaption,.axis{{color:#a2bbc9;font-size:14px}}strong{{color:#fff}}
.tag{{color:#64dfbf;letter-spacing:.14em;font:700 14px monospace}}.caution{{color:#ffd184}}
nav{{display:flex;gap:22px;flex-wrap:wrap;margin:22px 0}}nav a{{text-decoration:none;font-size:15px}}
.grid,.two,.kpi{{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:14px}}
.two{{grid-template-columns:repeat(2,minmax(0,1fr))}}figure{{margin:0}}img,video{{width:100%;display:block;border-radius:6px}}
figcaption{{padding:6px 0 12px}}.kpi div,.graph{{background:#122737;padding:16px 20px;border-radius:8px}}
.kpi b{{display:block;font:700 28px monospace;color:#78ebcc}}.kpi{{margin:18px 0}}.kpi div{{font-size:14px}}
.graph{{margin:12px 0}}.graph>span{{float:right;color:#bbced9;font-size:14px}}svg{{display:block;width:100%;height:125px;clear:both}}
.axis{{display:flex;justify-content:space-between}}.scroll{{overflow:auto}}table{{width:100%;font-size:14px;border-collapse:collapse;font-variant-numeric:tabular-nums;white-space:nowrap}}
td,th{{padding:10px 12px;text-align:right;border-bottom:1px solid #253d50}}td:first-child,th:first-child{{text-align:left}}
th{{color:#acbdcd;background:#122737}}tr:hover{{background:#193044}}.bar{{width:200px;background:#1a3447;height:10px}}.bar i{{display:block;background:#48d8bd;height:100%}}
code{{font-size:.91em;overflow-wrap:anywhere;color:#ffc979}}summary{{cursor:pointer}}details{{padding:16px 0}}
@media(max-width:700px){{.grid,.two,.kpi{{grid-template-columns:1fr}}.axis{{font-size:11px}}main{{padding:18px}}}}
</style><main><header><div class="tag">FARCRAFT　 /　 ME 08 – 15　 ·　 <span class="caution">PPSSPP ONLY</span></div>
<h1>滑空中の地形生成を ME に渡す</h1>
<p>seed 7　·　詳細 13 × 13　·　遠景 512 m　·　PPSSPP Headless 2.0.2　·　JIT / software GE</p>
<nav><a href="#film">実ゲーム映像</a><a href="#timing">処理分担</a><a href="#quality">画面差</a><a href="#ranges">描画距離</a><a href="#batch">バッチ</a><a href="#host">連続移動</a><a href="#checks">検証と限界</a></nav>
<div class="kpi"><div><b>{n:,} / {n:,}</b>同期比較で RGB が一致した画面対</div>
<div><b>{paired["chunks"]} + {paired["far"]}</b>非同期滑空中の ME 近景チャンク＋遠景パッチ</div>
<div><b>{a[-1]["gaps"]} / 495</b>非同期ツアーで足元チャンクが未生成のフレーム</div></div>
<p>ME 非同期では滑空中の SC 側の処理区間が短くなった。一部の詳細地形は後のフレームで現れる。同期版と非同期版で生成済みの量が違うため、時間差だけで性能を判断できない。実機性能への換算は行っていない。</p></header>
<section id="film"><div class="tag">01　/　GAMEPLAY</div><h2>高度 200 m から着地まで</h2>
<video controls muted playsinline preload="none" poster="PPSSPP_ONLY-glide.png" src="PPSSPP_ONLY-glide.mp4"></video>
<p><a href="PPSSPP_ONLY-glide.mp4">非同期滑空 11.8 秒</a>　下段は完了／投入、公開した ME チャンク、ME パッチ、CPU チャンクと高度の累計・現在値。同期比較動画は左右に同じ入力を再生する。</p>
<video controls muted playsinline preload="none" poster="PPSSPP_ONLY-comparison.png" src="PPSSPP_ONLY-comparison.mp4"></video>
<p><a href="PPSSPP_ONLY-comparison.mp4">CPU と ME の比較 17.5 秒</a>　通常のゲーム描画とフレーム交換後の VRAM を収録。先頭のタイトルを 1 秒保持。両動画とも無音、30 fps の固定再生。ロード待ちや記録時間は動画の長さに含めない。</p>
<div class="grid">{photo("me-title","通常起動とタイトル")}{photo("me-built","建築と配置")}{photo("me-saved","メニューから保存")}{photo("me-restored","再起動して復元")}{photo("me-launch","ボタン操作で滑空と HUD")}{photo("tour-me-490","自動経路の着地")}</div>
<p>検証用経路は破壊 3 回、設置 6 回、歩行、回転、保存、seed 73 への切替、seed 7 の復元を通過。復元後の再エンコードも一致。高空への移行には既存の high 経路を使用。ボタン試験は計測用プランなしで通常メニューから終了した。研究機能なしの版ともタイトル、探索開始、設置後、保存、復元の 5 画面を照合した。</p></section>
<section id="timing"><div class="tag">02　/　WORKLOAD</div><h2>メイン CPU と ME の分担</h2>
{table("方式 初回近景ms 初回遠景ms 完了 列ME 近景ME 近景CPU 遠景ME 遠景CPU 取消 代行 待ち最大 足元欠落",cold)}
<p>列 ME は受理した地形データ。統合方式では近景 ME と重複する。CPU 代行には緊急編集と遠景のパッチ数を含む。ワールドを 2 回切り替えた全 495 フレームの合計。待ち最大は初期ロード後のフレーム末尾で数えた要求数。</p>
<h3>滑空区間のみ　140 〜 314 フレーム</h3>
{table("方式 区間ms SC平均ms 近景/s 遠景/s 応答ms 反映ms 同期待ち計ms 最大補完",flight)}
<p>近景と遠景の毎秒値は発行済み件数を PPSSPP 内の各フレーム処理時間の合計で割った値。SC は入力から描画リスト確定までで同期待ちを含む。応答は投入から応答を SC が観測するまで、反映は採用結果の最初のバッファ交換までの平均。視錐台内に入ることは条件にしていない。CPU 行の応答・反映は対象外。非同期ではキャプチャやログ出力をまたいで応答するため、区間の分母と応答時間の範囲は異なる。</p>
{graph([r["sc"] for r in a],"非同期版の SC 処理区間","µs")}
{graph([r["queue"] for r in a],"近景の未生成・再生成要求","件","#ffc979")}
<p>非同期滑空のフレーム末尾で ME に未回収の要求があった割合は {idle}/175（{idle/175:.1%}）。ツアーの近景公開に占める ME の割合は {end["chunks"]/(end["chunks"]+end["cpu"]):.1%}。これは利用状況の指標であり、ME の命令実行時間の占有率は未計測。<a href="windows.csv">区間集計</a>　<a href="async-tour.csv">フレームログ</a></p></section>
<section id="quality"><div class="tag">03　/　VISUAL CHECK</div><h2>同一カメラの比較</h2>
<div class="two">{photo("tour-cpu-245","CPU 参照　245 枚目")}{photo("tour-me-245","ME 同期　245 枚目")}</div>
<p>描画後の 480 × 272 RGB を全画素比較。パディングとアルファは除外。基本の同期比較はツアー 496 対、列分担 496 対、速度試験 181 対、描画距離 12 条件の各 4 対で一致。各再生のタイトルを含む。さらに最大距離とバッチ幅変更 4 通りの各 181 対を含めると全 {n:,} 対になる。同じ CPU 映像を複数の条件と比較している。<a href="rgb.csv">基本比較</a></p>
<p>非同期版は {asynchronous["frames"]} 枚中 {asynchronous["differing"]} 枚、合計 {int(asynchronous["pixels"]):,} 画素が CPU と異なる。カメラ移動と地形の置き換えを区別するため、同一時刻の中央 480 × 198 で色成分の差が 32 以上の画素を数えた。</p>
{graph([int(r["strong"]) for r in time],"CPU と非同期版の色差","画素","#ffc979")}
<div class="grid">{photo("peak-cpu","CPU 参照")}{photo("peak-async","ME 非同期")}{photo("peak-diff","RGB 絶対差")}</div>
<p>最大は降下中のフレーム {peaks["frame"]} で {peaks["strong"]} 画素。遠景から詳細への切替に段差が見える。保存中と着地後の静止区間内では閾値を超えるフレーム間変化はなかった。パッチの共有辺・マスク・境界スカートの一致も試験した。動きのある全視点での隙間やちらつきの完全な排除は未確認。<a href="temporal.csv">時系列</a></p></section>
'''
    body+=f'''<section id="ranges"><div class="tag">04　/　HORIZON</div><h2>詳細 3 段階と遠景 4 段階</h2>
{photo("ranges","同じ高度・姿勢。クリックで 12 条件を原寸表示")}
{table("詳細 遠景m パッチ CPU初期ms ME初期ms ME側計上MiB 面数 足元欠落",
       [[r["side"]+"²",r["distance"],r["patches"],round((int(r["cpu_near"])+int(r["cpu_far"]))/1000,1),
         round((int(r["me_near"])+int(r["me_far"]))/1000,1),round(int(r["peak_bytes"])/1048576,2),r["faces"],r["gaps"]] for r in ranges])}
<p>512 m は従来の 8 m 格子。1024 m と追加目標の 2048 m は 16 m 格子。1024 m ではパッチあたり頂点が減っている。各条件の測定は初期生成と 3 フレームの短い試験。最大設定では追加で 180 フレームの移動と編集を試験した。長時間の安定性は未確認。</p>
<h3>詳細 17 × 17、遠景 2048 m での移動</h3>
{table("方式 比較枚数 CPUとの差異枚数 差異画素計 近景ME 近景CPU 遠景ME 遠景CPU 取消 最大補完 足元欠落 計上B",[list(row.values()) for row in maxrange])}
<p>タイトルを含む。CPU 行が参照。非同期は世代を検査して古い結果を破棄する。<a href="max.csv">最大距離の結果</a>　<a href="ranges.csv">12 条件の初期生成</a></p>
<details><summary>多段階 LOD の標高近似と誤差</summary>
{table("格子m 標本数 平均絶対誤差m 最大誤差m",lod)}
<p>PC で seed 7 の地表と格子四隅の双線形補間を比較した。描画した三角形の画素誤差ではない。4 〜 8 m の中距離と 32 m の超遠距離を同時に描く場合、16 m チャンク単位のマスク境界で共有点を追加する必要がある。今回は格子を距離設定ごとに固定した。</p></details></section>
<section id="batch"><div class="tag">05　/　DISPATCH</div><h2>遠景 361 パッチの一括投入</h2>
{table("一括数 投入回数 遠景スロットB 作業領域B 中央値ms 初期生成時間",[[r["width"],r["jobs"],int(r["width"])*2112,r["bytes"],int(r["median_us"])/1000,bar(int(r["median_us"]),max(int(w["median_us"]) for w in widths))] for r in widths])}
<p>9 × 9 と 512 m、各 3 回。1 から 16 への変更で遠景初期化が {(1-int(widths[-1]["median_us"])/int(widths[0]["median_us"])):.1%} 短縮した。計測区間には通常のマスク生成と書き戻しも含む。16 が最短。ゲームの既定は 4 とし、16 に対して 25,344 B を節約した。<a href="batches.csv">反復値</a></p>
<h3>移動中の一括投入</h3>
{table("幅 区間ms SC平均ms 応答件数 同期待ち計ms 近景ME 遠景ME 足元欠落",[list(row.values()) for row in moving])}
<p>13 × 13 と 512 m で速度試験を 1 回ずつ実行。初回を除く 179 フレームの集計。移動時は遠景の新規要求が少なく、フレーム交換の待ちもあるため、初期化時の短縮率を直接当てはめられない。<a href="moving-batch.csv">移動時の記録</a></p>
<h3>メモリ構成</h3>
{table("種別 バイト 範囲",[
["既存の汎用枠","104,944","ME-7 診断用、ゲームと別"],
["遠景 4 枚","8,448","64 B 整列、1 枚最大 256 頂点"],
["列分担の追加分","4,224","18 × 18 列、バイオーム、記述子"],
["統合の追加分","75,464","作業領域、断面、65,536 B の頂点予約、記述子"],
["4 枚＋統合の合計","88,072","512 m の要求キー、記述子込み"],
["ME スタック","65,536","別枠、観測した高水位 "+str(end["stack"])+" B"],
["GE リスト","524,288","研究ビルド。別枠"],
["非同期の計上ピーク",f'{a[-1]["bytes"]:,}',"Stream メッシュ＋Horizon＋作業領域"]
])}
<p>統合メッシュのピークは {a[-1]["peak_mesh"]:,} B、65,536 B に対し {a[-1]["peak_mesh"]/65536:.1%}。8 m 格子は遠景頂点枠を 100%、16 m は 25% 使用。要求キーの容量は描画距離で変化する。計上ピークはプロセス全体ではなく、編集スナップショット、ゲーム状態、スタック、GE、VRAM、アロケータ管理分などを除く。</p></section>
<section id="host"><div class="tag">06　/　MOTION</div><h2>急旋回と帰還を含む連続移動</h2>
<h3>PPSSPP　非同期の速度試験</h3>
{table("m/s 枚 近景/s 遠景/s 応答ms 反映ms 最大待ち 最大補完 足元欠落 代行 取消",pressure)}
<p>各 30 枚の座標入力で直進、斜め、急旋回、反転、停止と高度変更を繰り返し、地形を編集。先頭の 1 枚は初期ロードとの分離のため集計外。非同期では {stress["cancelled"]} 件を破棄し、うち {stress["stale"]} 件は編集世代が異なった。未完了の最長観測は {log("async-stress")[1][-1]["oldest_us"]/1000:.2f} ms。<a href="async-stress.csv">明細</a></p>
<h3>PC　各 4,890 ステップ、往路 3 km ＋ 復路 3 km を含む</h3>
{table("方式 実測秒 近景/s 遠景/s 最大待ち 最大補完 足元欠落 最長ms 待機ms 代行 破棄 要求取消 計上MiB",versions)}
<p>Cpu はメインのみ、Split は列生成を別スレッド、Full はメッシュまで別スレッド。論理 1/30 秒刻みで各ステップに 250 µs の休止を要求。実測秒は各ステップのホスト経過時間の和。描画は省略し、完了を確認するため最後の 200 ステップのみ同期。入力は同じでも移動に追いつかない要求は捨てるため仕事量が異なる。破棄は処理済み結果、要求取消は範囲外への移動で消えた待ち要求。補完は遠景で代用する詳細枠の数。<a href="pc.csv">全 14,670 行</a></p></section>
<section id="checks"><div class="tag">07　/　VALIDATION</div><h2>障害、回帰、実機移行の前提</h2>
<p>ゲーム機能付きホスト試験 {tests} 件。engine 67 件。ME-1 〜 7 は PPSSPP の C と Rust の JIT・インタープリタ、16,005 件の比較、117 件のキャンセル、PC の並列負荷を再実行。<a href="../me/index.html">従来の結果</a></p>
{table("ケース 確認方法",[
["遅延・順序反転・満杯","PC で 2 ワーカーと満杯のキュー、遅延した返信の回収"],
["失敗・出力容量超過","失敗時 CPU 代行、孤立立方体で上限を超えた出力を消去"],
["取消中の完了・旧世代","編集中とワールド切替後の古い返信を公開しない"],
["ME 不在・競合","CPU 専用 PBP、PC の backend 不在、CPU が先着した後の重複排除"],
["停止未確認","遅延したバッファの隔離、後続は別領域で CPU 処理"],
["通常終了","メニュー終了、ME 停止応答とリセット保持、sceKernelExitGame"]
])}
<p>PPSSPP のログに Media Engine created、起動時に core=1、完了および停止の応答を記録。Sony の ME イメージは未使用。<a href="tour-me.log">同期ログ</a>　<a href="async-tour.log">非同期ログ</a>　<a href="tests.log">テスト</a></p>
<p><code>{escape(stack)}</code>　<a href="callgraph.txt">静的呼び出し一覧</a></p>
<p>同一 Rust バイナリ内での受け渡し。C と Rust の ABI は異なる。リンク時の abicalls 混在警告、境界検査、panic、容量拡張への分岐と間接ジャンプが残る。PC 正常経路のワーカー実行で追加割り当ては 0。実機にはキャッシュ所有権の検証、停止保証、スタック余裕、異常処理、メモリ上限の調査が必要。実機・通信機器の操作は行っていない。</p>
<p class="caution">PPSSPP ONLY　研究用 PBP・PRX を実機に転送しないこと。固定基点 d51cfdd53fb59fb47390834f3b7c1f97bcdd3e73</p>
</section></main></html>'''
    for target in re.findall(r'(?:href|poster|src)="([^"]+)"',body):
        if not target.startswith("#"):
            assert (out/target).is_file(),target
    (out/"index.html").write_text(body)
if __name__=="__main__":
    build_report()
