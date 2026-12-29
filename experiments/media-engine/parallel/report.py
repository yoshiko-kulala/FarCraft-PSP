"""Build the offline PPSSPP ONLY report. No network or external fonts required."""
import csv, json, re
from statistics import mean,median
from html import escape
from functools import lru_cache
from analysis import logs
from bench import out
from stats import read,summary,write

def csvdata(name):
    with (out/(name+'.csv')).open() as f:
        return list(csv.DictReader(f))
def table(head,rows):
    titles=head.split()
    def cells(row):
        assert len(row)==len(titles),(titles,row)
        return '<tr>'+''.join('<td>'+escape(str(a))+'</td>' for a in row)+'</tr>'
    return '<div class="scroll"><table><thead><tr>'+''.join('<th>'+s+'</th>' for s in titles)+'</tr></thead><tbody>'+''.join(cells(row) for row in rows)+'</tbody></table></div>'
def bars(items,unit):
    peak=max(n for _,n in items) or 1
    return '<div class="bars">'+''.join(f'<div class="bar"><span>{label}</span><b><i style="width:{100*v/peak:.3f}%"></i></b><strong>{v:,.2f} {unit}</strong></div>' for label,v in items)+'</div>'
def link(file,text):
    assert (out/file).exists(),file
    return f'<a href="{file}">{text}</a>'
@lru_cache(None)
def data(name):
    return read(name)
def steady(n):
    rows=data(n)
    return [r for r in rows if len(rows)!=495 or r['i'] not in (108,117,131)]
def avg(n,k):
    return mean(r[k] for r in steady(n))
def row(n,keys):
    return [n]+[f'{avg(n,k):,.1f}' for k in keys.split()]
def quant(n,k):
    return [f'{x:,.1f}' for x in summary(r[k] for r in steady(n))]
def ms(v):
    return f"{float(v)/1000:.2f}"
def clip(k,t,at):
    f='PPSSPP_ONLY-'+k
    return f'<h3>{t}</h3><video controls muted preload="none" poster="{f}-{at}.png" src="{f}.mp4"></video>'+link(f+'.mp4','MP4 を開く')
def section(title):
    return f'</section><section><h2>{title}</h2>'
m=csvdata("matrix")
assert len(m)==48
q=csvdata("quality")
assert q[0]['changed']=='197' and q[2]['pixels']=='0'
groups=csvdata('group-quality')
def lookup(v,s=13,d=512):
    return next(r for r in m if (r['version'],int(r['side']),int(r['distance']))==(v,s,d))
def pair(r):
    return [r['version'],r['side'],r['distance']]+[ms(r[k]) for k in 'mean median p95 p99 maximum sc_mean sc_p95 all_maximum'.split()]+[r[k] for k in 'sent cpu near far scfar fallback cancel gaps'.split()]+[round(int(r['memory'])/1048576,2)]
names=['oldcpu','oldme','cpu','me']
quiet=[f'quiet-{v}-{i}' for i in [1,2] for v in ['cpu','me']]
me='quiet-me-1'
cpu='quiet-cpu-1'
stages='logic prepare visibility list next ge_wait hud vblank swap'.split()
labels='ロジック 準備 可視判定 リスト 次フレーム準備 GE待ち HUD VBlank 入替'.split()
colors='#c49cff #50d8ac #ffc16e #62afff #f678a9 #b3d2ff #ef9072 #58708a #c9daf1'.split()
def timeline(n):
    rows=data(n)
    samples=[[r[k] for k in stages+['frame','active_in','active_out','sent','done']] for r in rows]
    t='<div class="legend">'+''.join(f'<span style="color:{c}">● {l}</span>' for l,c in zip(labels,colors))+'</div>'
    t+='''<p><label>入力フレーム <input type="range" id="pos" min="0" max="494" value="277"></label> <output id="who"></output></p>
    <div id="time"></div><p id="note"></p><script>
    const a=DATA, c=COLORS, labels=LABELS;
    const el=id=>document.getElementById(id);
    function display(){
        const i=+el("pos").value,r=a[i],duration=r[9];
        el("who").textContent=i+" ｜ "+duration+" µs";
        const part=(start,length,color,title)=>'<i title="'+title+'" style="left:'+100*start/duration+'%;width:'+100*length/duration+'%;background:'+color+'"></i>';
        const lane=(name,html)=>'<div class="lane">'+name+'<b>'+html+'</b></div>';
        let now=0,sc="";
        c.forEach((color,j)=>{ sc+=part(now,r[j],color,labels[j]+" "+r[j]+" µs"); now+=r[j]; });
        const finish=r[0]+r[1]+r[2]+r[3], wait=finish+r[4]+r[5];
        const span=(l,w)=>part(l,w,"#62afff","リスト終了からフェンス復帰");
        const marker=(x,n)=>part(x,0.004*duration,"#50d8ac","未回収 "+n);
        el("time").innerHTML=lane("SC",sc)+lane("GE",span(finish,wait-finish))+lane("ME",marker(0,r[10])+marker(duration*0.994,r[11]));
        el("note").textContent="ME 未回収 "+r[10]+" → "+r[11]+" 件　投入 "+r[12]+"　回収 "+r[13]+"　GE フェンス前の次回準備 "+r[4]+" µs　入力処理開始から swap まで "+duration+" µs";
    }
    el("pos").oninput=display;display();</script>'''
    return t.replace('DATA',json.dumps(samples)).replace('COLORS',json.dumps(colors)).replace('LABELS',json.dumps(labels))

html='''<!doctype html><html lang="ja"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>FarCraft ｜ PPSSPP ONLY ｜ ME-16–29</title><style>
*{box-sizing:border-box}body{background:#0b1521;color:#eaf2f9;margin:auto;max-width:1240px;padding:4vw 3vw 10vw;font:16px/1.8 system-ui,sans-serif;font-variant-numeric:tabular-nums}main{color:#7de6c3;font-weight:bold;letter-spacing:.14em}h1{font-size:clamp(26px,4vw,50px);line-height:1.3;letter-spacing:-.03em;margin:.35em 0}section{margin-top:2em;padding:1em 0;border-top:1px solid #31516b}h2{font-size:24px;margin:.4em 0;color:#85eccd}h3{font-size:18px}a{color:#93c9ff}p{max-width:86ch;color:#cad7e3}em{color:#ffcb89;font-style:normal}video,img{width:100%;border-radius:8px;background:#132438;display:block}video{aspect-ratio:auto} .scroll{overflow:auto;max-height:34em;border-radius:8px;margin:1em 0;background:#112337}table{border-collapse:collapse;width:100%;font-size:14px;text-align:right;white-space:nowrap}td,th{padding:7px 12px;border-bottom:1px solid #253e54}th{position:sticky;top:0;background:#20394f;color:#afcfed}td:first-child,th:first-child{position:sticky;left:0;text-align:left;background:#192f43;color:#e0edf9}th:first-child{z-index:1}tr:hover td{background:#264159} .cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(210px,1fr));gap:10px}.cards div,.bars,#time{border-radius:10px;padding:16px;background:#15283b}.cards strong{display:block;font-size:31px;color:#80e8c3}.bars{margin:1em 0}.bar,.lane{display:grid;grid-template-columns:minmax(80px,18%) 1fr 122px;align-items:center;gap:12px;font-size:14px}.bar strong{text-align:right}.lane{grid-template-columns:36px 1fr}.bar b,.lane b{display:block;background:#243d54;height:12px;position:relative}.bar i,.lane i{position:absolute;background:#59d6b0;height:100%;min-width:1px}.bar:nth-child(odd) i{background:#78adf9}.lane b{height:19px}.legend{display:flex;gap:14px;flex-wrap:wrap;font-size:14px}input{vertical-align:middle;width:min(56vw,640px);accent-color:#62e4c2}
</style><main>FARCRAFT　/　PPSSPP ONLY　/　ME-16 – 29</main>
<h1>地形生成を待たずに滑空する</h1>
<p>比較基準 22e91c4　｜　seed 7　｜　13×13・512m　｜　PPSSPP Headless、JIT、ソフトウェア描画。以下はエミュレーターのゲーム内時計と PC の観察値。PSP go の実時間性能は未検証。</p><section>'''
html+='<div class="cards">'+''.join(f'<div>{l}<strong>{v}</strong>{hint}</div>' for l,v,hint in [
    ('ME-29 ME　録画なし',ms(avg('columns-quiet','frame'))+' ms','通常区間の平均'),
    ('ME-29 CPU　録画なし',ms(avg('columns-cpu','frame'))+' ms','通常区間の平均'),
    ('RGB 差のある画像',q[0]['changed']+' → '+q[1]['changed'],'タイトルを含む 496 枚'),
    ('ME 応答の同期待ち',str(sum(r['response_wait'] for r in steady('columns-quiet')))+' µs','保存と再読み込みを除外')])+'</div>'
html+='''<p>測定中は描画リストの終了後に次回の近景と遠景を予約し、完了済みデータだけを次の描画前に反映。初期生成とワールド再読み込みには待ちが残る。<em>16.67 ms は目安であり、実機 60 fps の達成判定には使えない。</em></p>'''
html+='<p>上段は ME-29 の通常区間。以下の動画と 4 系統比較は ME-26。ME-27〜29 の追加測定は第 6 節に記載した。ME-28 の CPU と ME はそれぞれ ME-26 の同系統と 496 枚すべて一致した。</p>'
html+=clip('pair' ,'同じ移動経路での CPU と非同期 ME',245)
html+=section('01　ME-26 の通常区間の時間とばらつき')
html+='<p>タイトルの後の 495 フレーム中、保存 108、ワールド生成 117、復元 131 を除く 492 件。単位は µs。毎フレームの画面転送とログを停止し、終了時に固定長の記録を保存した。ライフサイクルのログと計測コードは残る。中央値は中央 2 値の平均、P95 / P99 は順位を切り上げた観測値。</p>'
html+=table('試行 平均 中央 P95 P99 最大',[[n]+quant(n,'frame') for n in quiet])
html+=bars([(label,avg(me,k)/1000) for label,k in zip(labels,stages)],'ms')
html+=table('非同期ME 平均 中央 P95 P99 最大',[[label]+quant(me,k) for label,k in zip(labels+['フレーム全体'],stages+['frame'])])
html+='<h3>内訳とカウンタ</h3><p>投入・回収・反映は上の区間の内数。コピーは反映に含む。時間への加算はしない。三角形はストリップの縮退を含むコマンドからの集計。頂点参照はインデックスの重複を含む。内部テキスト描画は対象外。</p>'
html+=table('指標 平均 中央 P95 P99 最大',[[l]+quant(me,k) for k,l in zip('submit response_wait collect apply copy copied writeback mesh_vertices vertex_refs triangles draws indexed matrices textures memory'.split(),'投入µs 同期待ちµs 回収µs 反映µs コピーµs 転送B 書戻しB メッシュ換算頂点 頂点参照 三角形 DrawCall 索引付き描画 行列 テクスチャ 追跡ピークB'.split())])
html+=section('02　ME-26 のフレームの時間軸')
html+=timeline(me)
html+='<p>SC の 9 区間だけが排他的で、合計は swap までの時間と一致する。GE の帯はリスト終了からフェンス復帰まで。実行開始や占有時間は不明。ME の両端は未回収数の観測点。処理が重なる可能性のある区間を示し、稼働率には換算しない。入力遅延はスクリプト処理開始から swap までを代理値とした。物理入力やパネル表示までの遅延は測れない。</p>'
html+=link('quiet-me-1.csv','フレーム別の時系列')+'　'+link('quantiles.csv','全試行の分位点')
def segment(n,a,b):
    frame_rows,unused=logs(n)
    r=data(n)[a:b]
    first,last=frame_rows[a-1],frame_rows[b-1]
    def delta(index):
        return int(last[index])-int(first[index])
    return [n,a,b-1,delta(10),delta(11),delta(12),delta(13),delta(14),delta(16),
            sum(x['active_out']>0 for x in r),round(delta(20)/max(1,delta(11))),round(delta(22)/max(1,delta(23)))]
html+='<h3>処理分担と遅延</h3><p>同一経路での累積カウンタの差。未回収は終了時点で 1 件以上が残ったフレーム数。受取はジョブ単位、画面は確定単位の平均 µs。初回の画面交換までを測り、その生成物が実際に視野に入ったかは問わない。区間をまたぐジョブは回収側で計上する。</p>'
html+=table('試行 開始 終了 投入 回収 CPU近 ME近 ME遠 CPU遠 未回収 受取µs 画面µs',
            [segment(n,a,b) for n in ['me-13-512','fixed-me','columns-me'] for a,b in [(60,108),(140,315),(315,467)]])
html+=section('03　非同期動作による画面差')
html+=clip('delta','RGB の絶対差を強調したリプレイ',397)
html+='''<p>512 画素ピッチから表示部 480×272 を切り出し、圧縮前の RGB を比較。動画は固定 30 ステップ/秒、差分のみ 279 と 397 を各 2 秒延長。上帯は y=0–90、中帯は 91–180、下帯は 181–271。中央は x=160–319 の中帯と重なる。地平線と足元は画面上の近似領域で、物体の分類ではない。強差は最大チャンネル差が 32 以上。</p>'''
html+=table('組合せ 画像 差あり 差分画素 上帯 中帯 下帯 中央 強差 最終',[[r[k] for k in r] for r in q])
html+='''<p>フレーム 397 は位置 (33,103,−181) で急降下。旧 ME の差は右端 x=428–479、y=85–130 の 1,461 画素。CPU の累積 744 チャンクに対して旧 ME は 742、遠景補完は 4 対 5、描画面数は 20,330 対 20,100。新 ME は 744、補完 4、20,330 面で差は消えた。プレイヤー直下の欠落カウンタは両方 0。近景が揃うまでの遠景補完と形状切替に整合する。全画素について奥行きやオブジェクト ID による原因の確定はしていない。</p>
<p>旧版から試作を重ね、予約順で処理した初期版では 290 枚に差が出た。優先度に従い完成済みの代替を採用すると 114 枚、次のチャンク原点で候補を採点すると 7 枚になった。未一致は 277–280、295–296、315。これらは CPU と補完数が同じでも公開順が違い得る。急旋回・編集の別試験では中央にも差があり、停止後の最後の 60 枚は一致。17×17 や別距離の残差にも注意。</p>'''
html+=link('diff-original.csv','旧版の差分矩形')+'　'+link('diff-final.csv','新版の差分矩形')+'　'+link('diff-settle.csv','停止後の検証')
html+=section('04　4 系統 × 12 条件')
html+=clip('range','同じ高度・視線での遠景距離比較',245)
html+='<p>oldcpu / oldme は 22e91c4 の保存版。cpu / me は ME-26。シード、命令列、論理時刻、カメラ経路を固定し、全フレームのフェーズと整数位置を照合。描画収録あり。ロジック処理開始から swap までの ms、SC はリスト終了後の予約まで。全最大のみ保存・復元を含む。近と遠は ME 確定件数。補完は各フレームの近景未生成セルを遠景で覆った数の合計、CPU 補助とは別。メモリは追跡ピーク MiB。</p>'
html+=bars([(f"{s}×{s} / {d}",float(lookup('me',s,d)['sc_mean'])/1000) for s in [9,13,17] for d in [256,512,1024,2048]],'ms SC')
html+=table('系統 詳細 距離 平均 中央 P95 P99 最大 SC平均 SC-P95 全最大 投入 CPU近 ME近 ME遠 CPU遠 補助 取消 欠落 MiB',[pair(r) for r in m])
html+=link('matrix.csv','比較表 CSV')
html+='<p>録画時はフレーム外の RAW 保存とログが次の VBlank の位相を変える。録画停止時と直接比較して速度向上率を出せない。メモリはメッシュ、地平線、作業領域の推定で、総空きメモリとは異なる。</p>'
html+=section('05　予約数と転送量')
html+='<p>ME-18 の同じ 180 フレームの負荷経路。1・2・3・4・8 は近景用の予約数。深さは遠景を含む同時未回収の最大。CPU・ME は開始時の生成を含む。応答待ちとバックプレッシャーは別の量。</p>'
def qrow(n):
    r=data(n)
    end=r[-1]
    log=(out/(n+'.log')).read_text(errors='replace')
    cancel=int(re.search('LAB END .*cancelled=(\\d+)',log)[1])
    return [n,ms(avg(n,'frame')),ms(avg(n,'next')),max(x['depth'] for x in r),sum(x['backpressure'] for x in r),
            end['cpu'],end['near'],cancel,max(x['memory'] for x in r)//1024]
html+=table('近枠 平均ms 次準備ms 深さ 制約イベント CPU近 ME近 終了時取消 KiB',[qrow('q'+str(n)) for n in [1,2,3,4,8]])
html+='<p>単一ワーカーに対する深い先読みでは反転時の取消が増えた。2 枠で処理中と次の要求を分け、遠景は 4 パッチ単位。3 枠以上による安定した短縮は観測できなかった。キューが満杯なら再採点し、緊急時は CPU で代行する。</p>'
html+=table('試行 準備µs 反映µs コピー計時µs コピーB 書戻しB 再利用 フレームµs',[row(n,'prepare apply copy copied writeback reused frame') for n in ['ab0','ab32','ab64']])
html+='<p>ab0 はバッファを所有権ごと渡す方式、ab32 は従来コピー、ab64 は境界スカートを再利用する実験。従来コピーの計時は陰影処理も含み、純粋なメモリ帯域は算出できない。転送量は追跡した CPU コピーと書き戻し要求に限定する。</p>'
html+=section('06　描画実験と追加の可視判定')
html+='<p>同じ経路・同じ長さの組内で比較。draw は 120、idle は 60、lod と group は 180 フレーム。2 はカリング解除、8 は手前から描画、16 はセクション判定、64 は境界キャッシュ、80 は両者。128 は視点と生成状態が同一のときに可視集合を再利用する。lod の末尾 4 は多段 LOD。</p>'
variants=['draw-'+str(i) for i in [0,2,8,16,64,80]]+['idle-0','idle-128']
for d in [512,1024,2048]:
    variants.extend([f'lod-{d}-0',f'lod-{d}-4',f'group-{d}'])
html+=table('試行 可視µs 準備µs リストµs GE待ちµs 全体µs Draw 参照頂点 三角形 索引付き テクスチャ変更 追跡B',
            [row(n,'visibility prepare list ge_wait frame draws vertex_refs triangles indexed textures memory') for n in variants])
html+=bars([(n,avg(n,'visibility')) for n in variants if n.startswith('group') or (n.startswith('lod') and n.endswith('-0'))],'µs')
html+=table('組合せ 画像 差のある画像 差分画素',[[r[k] for k in ['name','frames','changed','pixels']] for r in groups])
html+='''<p>ME-27 は物理スロットを 6×6 パッチにまとめ、保守的な境界箱で候補を絞ってから従来の視錐台判定を適用した。ビットを昇順に走査し描画順を保つ。2048m で効果が大きく、512m は従来の判定を維持。境界キャッシュは微小な RGB 差を伴うので独立試験に留めた。</p>
<p>多段 LOD は 13×13 の近景の外側で 4/8/16/32m 格子を使用。高度 160m 以上では 4m 帯を 256m から 192m へ縮小。粗い側の節点に細かい側を接続し、マスク部分の既存形状とスカートを保持した。距離ごとの単独格子の平均高さ誤差は 0.261 / 0.368 / 0.653 / 1.462m（ME-14、各 116,964 点）。段階切替時の見え方と CPU 再構築負荷が課題であり標準には採用しない。</p>'''
html+='<h3>追加比較　ME-27</h3><p>セクション判定、同一視点の再利用、可視ビットの走査を併用。1024m 以上では階層判定も使った。収録あり、単位 ms。画面差の基準は各条件の ME-26 CPU。17×17 は CPU 同士にも差があるため独立した試験として扱う。</p>'
extra=csvdata("additional")
html+=table('系統 詳細 距離 平均前 平均後 P95後 SC可視前 SC可視後 GE待ち前 GE待ち後 差の枚数 中央画素',
   [[r["version"],r["side"],r["distance"]]+[ms(r[k]) for k in "before_mean after_mean after_p95 before_visibility after_visibility before_ge_wait after_ge_wait".split()]+[r["changed"],r["center"]] for r in extra])
html+=link("additional.csv","追加比較 CSV")
if (out/"control-quality.csv").exists():
    html+=table('17×17対照 画像 差の枚数 画素 上帯 中帯 下帯 中央 強差 最終',[list(r.values()) for r in csvdata('control-quality')])
if (out/"fixed-quality.csv").exists():
    html+='<h3>固定容量版　ME-28</h3><p>13×13・512m。上から順に、ME-26 CPU と最終 CPU、最終 CPU と最終 ME、ME-27 ME と最終 ME を比較した。</p>'
    html+=table('比較 画像 差の枚数 画素 上帯 中帯 下帯 中央 強差 最終',[list(r.values()) for r in csvdata('fixed-quality')])
silent=[n for n in ['silent-cpu-512','silent-me-512','silent-cpu-2048','silent-me-2048','fixed-quiet-cpu','fixed-quiet-me','repeat-quiet-cpu','repeat-quiet-me','columns-cpu','columns-quiet','columns-repeat'] if (out/(n+'.ok')).exists()]
if silent:
    html+='<p>追加設定の録画停止試験。silent は ME-27、fixed と repeat は ME-28 の 512m。columns は ME-29。時間は µs。処理負荷の変化と VBlank 位相の影響が両方含まれる。</p>'
    html+=table('試行 平均 中央 P95 P99 最大 判定 リスト GE待ち VBlank',[[n]+quant(n,'frame')+row(n,'visibility list ge_wait vblank')[1:] for n in silent])
def slow(n):
    a=steady(n)
    return [n,*[sum(r['frame']>17000 for r in a if lo<=r['i']<hi) for lo,hi in [(0,60),(60,140),(140,315),(315,467),(467,495)]],
            round(mean(a[i]['prepare'] for i in [2,8,13,20,25,36,42,47]))]
html+='<h3>長いフレームの発生箇所</h3><p>通常区間のうち 17ms を超えた回数。右端は初回を除く 8 件の編集フレームの準備時間。ME-29 では緊急時の CPU 再生成にプレイヤーの地形列を使う。原点が異なる場合は再生成する。</p>'
html+=table('試行 開始・編集 歩行等 滑空 急降下 着地 編集準備µs',[slow(n) for n in ['fixed-quiet-cpu','fixed-quiet-me','columns-quiet'] if (out/(n+'.ok')).exists()])
if (out/'columns-quality.csv').exists():
    html+=table('比較 画像 差の枚数 画素 上帯 中帯 下帯 中央 強差 最終',[list(r.values()) for r in csvdata('columns-quality')])
html+='<p>最終候補の 13×13・512m ではゲーム内の局所列を編集時だけ SC で再利用した。ME に共有ポインタを渡さず、編集の overlay と発光の再計算は維持した。17×17 のセクション判定は採用範囲に含めない。基準 CPU から 35 枚、461 画素の差があり、視点キャッシュだけでは 0 枚だった。</p>'
html+=section('07　PC の長距離試験と追加ジョブ')
pc=csvdata('host-final')
assert len(pc)==624 and not any(int(r[k]) for r in pc for k in ['errors','holes','rejected'])
html+='<p>1 ワーカーの FIFO、固定ステップ、描画なし。PC の old は互換経路。PPSSPP の旧バイナリとは別の検証。100m/s で 1.5km 進み帰還。保存を再エンコードし、停止後の近景頂点・外周・遠景・スカートを単独生成と照合した。表は 13×13・512m。時間はホスト負荷を含み、ゲームの FPS を示さない。</p>'
html+=table('経路 ステップ PC時間ms CPU近 ME近 ME遠 CPU遠 取消 欠落 生成待ち最大 転送KiB',[
    [r['phase'],r['n'],ms(r['wall_us'])]+[r[k] for k in 'cpu me far scfar cancel holes queue'.split()]+[int(r['copied'])//1024]
    for r in pc if (r['name'],r['side'],r['distance'],r['slots'])==('me','13','512','2')])
html+=link('host-final.csv','PC 全 624 行')+'　'+link('jobs.csv','単独ジョブ 5 回の計測')
jobs=csvdata('jobs')
assert sum(int(r['n']) for r in jobs)==320
def jobrow(k):
    rs=[r for r in jobs if r['kind']==k]
    return [k]+[round(median(int(r[f]) for r in rs)/8000,2) for f in ['serial_ns','fifo_ns']]+[rs[0]['words']]
html+=table('処理 直列µs/件 FIFOµs/件 結果語数/8件',[jobrow(k) for k in dict.fromkeys(r['kind'] for r in jobs)])
html+='''<p>lamps は光源伝播、mesh_ao は AO を含むセクション再構築、caves / trees は同じ列計算から対象フィールドを抽出。codec は既存圧縮形式の往復、paths は 16×16 の表面経路探索。fluid と pulse は水流方向と入力信号の候補を返す。各ジョブで不変の状態を渡し配列全体が直列結果と一致した。PC 実験での動的確保を含み、現在の ME には投入していない。</p>
<p>水平 64 方位、4m ごとの高さで手前の地形より低い投影点を調べると、32,768 点のうち高度 40m で 29,585 点、100m で 22,775 点、200m で 15,704 点。洞窟、編集、建物を含む遮蔽の保証がないため描画省略には使わない。実ピクセルの overdraw は未測定。</p>'''
html+=section('08　メモリ、安定性、採否')
def loads(d):
    log=(out/f"me-13-{d}.log").read_text(errors="replace")
    init=re.search('LAB LOAD seed=7 near_us=(\\d+) far_us=(\\d+) buffer=(\\d+) resident=(\\d+)',log)
    r=lookup("me",13,d)
    return [d,*map(ms,init.groups()[:2]),*init.groups()[2:],r['memory'],r['stack'],r['oldest_us']]
html+=table('距離 初回近ms 初回遠ms パイプラインB 初回地形B 追跡最大B MEスタックB 最長未回収µs',[loads(d) for d in [256,512,1024,2048]])
html+='''<p>パイプラインと常駐地形は初期時点の推定。追跡最大はこれらを含むため加算不可。別枠に 64 KiB の ME スタック、8×64B の記述子、1 MiB の表示リスト 2 本分、496×192B の測定用確保。VRAM はカラー 2 面と深度 1 面で 1,392,640B。このほかアプリ本体、ランタイム、テクスチャ、ゲーム状態が必要。割当器のオーバーヘッドと最大同時使用総量は未計測。</p>'''
html+=table('対象 判定 理由',[
    ['近景 2 枠・遠景 4 枚','採用','進行予測と即時の再採点。深い予約より取消が少ない'],
    ['所有権の移動','採用','GE 完了後の排他バッファに限定。容量不足時にコピー'],
    ['局所編集リビジョン','採用','境界の隣接チャンクを無効化。衝突時は保守的に再生成'],
    ['視錐台・背面・索引','維持','既存 8B 頂点とストリップ、テクスチャアトラスを使用'],
    ['手前からの描画','保留','並べ替えのコストと GE 待ちの差が相殺'],
    ['スカート再利用・多段 LOD','実験限定','画面差と再構築負荷'],
    ['光源・AO・圧縮・経路','PC 限定','固定 scratch と上限超過時の扱いが必要'],
    ['液体・回路','候補のみ','適用順と編集世代の決定権を SC に保持']])
html+='''<p>主系統では通常ゲームへの候補は局所リビジョン、計測、既存のカリングに対する保守的な絞り込み。ME 起動処理は対象外。タイムアウト時は新規発行を止め、未返却領域を隔離し CPU 継続を検証。PPSSPP は SC の進行に合わせて ME の命令を実行するため、物理的な同時実行を実証できない。実機では LME、モジュール所有権、非コヒーレントキャッシュ、ABI、スタック、停止保証が未解決。</p>'''
html+='<p>ME-28 で容量上限を各頂点の格納前に検査した結果、解析したワーカーから grow_one への直接経路が消えた。直接のスタック推定 1,800B、リプレイでの観測 1,832B。間接分岐 3 件のテーブルは全 159 項目が関数内を指す。panic 関連 4 境界の先と再配置後の動作は保証しない。</p>'
html+=link('columns-audit.txt','ME-29 呼び出し解析')+'　'+link('columns-tables.txt','ME-29 分岐表')+'　'+link('tables.txt','ME-28 分岐表')+'　'
html+=link('pilot-audit.txt' ,'ME-26 の呼び出し解析')+'　'+link('callgraph.txt','追加実験版の解析')+'　'+link('tests.log','PC 試験')+'　'+link('regression.log','回帰試験')+'　'+link('../../docs/research/me/parallel.md','手順と実機移行の課題')
html+='</section><footer>PPSSPP ONLY　·　研究用　·　実機への転送・起動禁止</footer></html>'
(out/'index.html').write_text(html)
