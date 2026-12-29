"""Self-contained Japanese report. Offline relative media, no remote scripts."""
from pathlib import Path
from html import escape
import json
from analysis import out,table,read,normal,summary,sumcol,avg,st
here=Path(__file__).resolve().parent
labels={'base':'ME-29 原版','meter':'計測のみ','sync-start':'計測＋開始同期','light':'照明移管のみ',
        'light-sync':'照明移管＋開始同期','pre-3':'送信前 ＋3 ms','post-3':'送信後 ＋3 ms','perf':'ME-37 512 m',
        'perf3':'ME-37 512 m ＋3 ms','shipping-pre3':'ME-41 送信前 ＋3 ms','shipping':'ME-41 512 m','shipping-3':'ME-41 512 m ＋3 ms',
        'balanced':'ME-37 1024 m','extreme':'ME-37 2048 m','rim-2048':'ME-40 2048 m','cpu':'CPU 参照'}
groups={'原因':['base','meter','sync-start','light','light-sync'],'負荷':['base','pre-3','post-3','shipping','shipping-pre3','shipping-3'],
        '距離':['perf','balanced','extreme','rim-2048']}
names=list(labels)
steps={n:read(n) for n in names}
perf={(r['trial'],r['phase']):r for r in table('performance')}
rgb={r['test']:r for r in table('pixels')}
exits={r['trial']:r for r in table('exit')}
def row(n,p='play'):return perf[n,p]
def ms(v):return f'{float(v)/1000:.3f}' if str(v) else '—'
def num(v):return f'{int(v):,}'
def times(n,ks,p='play'):return [ms(row(n,p)[k]) for k in ks.split()]
def grid(header,data):
    def cells(tag,parts):return '<tr>'+''.join(f'<{tag}>{v}</{tag}>' for v in parts)+'</tr>'
    return '<div class="scroll"><table><thead>'+cells('th',header.split())+'</thead><tbody>'+''.join(cells('td',r) for r in data)+'</tbody></table></div>'
def compare(which,p='play'):
    return grid('条件 n 平均 中央 P95 P99 最大 ＞17ms VBlank前 待ち除外 交換間隔P99 追跡MiB',[
        [labels.get(n,n),row(n,p)['n'],*times(n,'frame_mean frame_median frame_p95 frame_p99 frame_max',p),
         row(n,p)['over17'],*times(n,'preblank_mean active_mean cadence_p99',p),f"{int(row(n,p)['max_memory'])/2**20:.3f}"] for n in which])
def section(tag,lab,title):return f'<section id="{tag}"><div class="eyebrow">{lab}</div><h2>{title}</h2>'
def movie(key,title):
    slug='PPSSPP_ONLY-'+key
    return f'<figure><video controls preload="none" poster="{slug}-345.png" src="{slug}.mp4"></video><figcaption>{title}　<a href="{slug}.mp4">MP4 を開く</a></figcaption></figure>'
def chart(data,numbers,low,high,ticks,unit):
    left=58
    width=950
    X=lambda i: left+i*width/(len(numbers)-1)
    Y=lambda y: 218-179*(y-low)/(high-low)
    a='<div class="plot"><svg viewBox="0 0 1040 252" role="img" aria-label="'+escape('、'.join(k for k,_,_ in data))+'">'
    def txt(x,y,label,fill='#bcd0de',align='middle'):
        return f'<text x="{x}" y="{y}" font-size="14" fill="{fill}" text-anchor="{align}">{label}</text>'
    for y in ticks:
        a+=f'<path d="M{left} {Y(y)} h{width}" stroke="#314857"/>'+txt(47,Y(y)+4,y,align='end')
    for i,v in enumerate(numbers):
        if i%max(1,len(numbers)//10)==0 or i==len(numbers)-1:a+=txt(X(i),242,v)
    a+=txt(14,18,unit,align='start')
    for j,(label,values,color) in enumerate(data):
        a+=txt(85+j*230,20,'●  '+label,color,'start')
        a+='<polyline stroke-width="2.4" stroke="'+color+'" fill="none" points="'+' '.join(f'{X(i):.2f},{Y(v):.2f}' for i,v in enumerate(values))+'"/>'
        for i,v in enumerate(values):
            a+=f'<circle cx="{X(i)}" cy="{Y(v)}" r="3.25" fill="{color}"><title>{numbers[i]} ／ {label}　{v:.3f} {unit}</title></circle>'
    return a+'</svg></div>'
def timeline():
    cols='logic prepare visibility list next ge_wait hud vblank swap frame apply seam preblank sent done triangles'.split()
    data={n:[[r[k] for k in cols] for r in steps[n]] for n in names}
    a='<div class="panel"><div class="controls"><select id="scope" aria-label="比較対象">'+''.join('<option>'+k+'</option>' for k in groups)+'</select>'
    a+='<output id="pos"></output><input type="range" min="0" max="494" value="345" id="step" aria-label="フレーム番号">'
    a+=''.join(f'<button data-i="{i}">{i}</button>' for i in (0,117,315,326,345,397))
    a+='</div><div id="keys" class="legend"></div><div id="lanes"></div><small id="scale"></small></div>'
    a+='<script>const rails='+json.dumps(data,separators=(',',':'))+',labels='+json.dumps(labels,ensure_ascii=False)+',groups='+json.dumps(groups,ensure_ascii=False)+'\n'
    return a+(here/'timeline.js').read_text()+'</script>'
def policy():
    result=[]
    for p,label in enumerate(['無制限','1 件','時間上限','残時間','GE 予測','優先キュー']):
        for k in ([4] if p<2 else [1,2,3,4,6]):
            n='sync-start' if p==0 else f'p{p}-{k}'
            r=row(n)
            result.append([label,'—' if p<2 else k*.25,r['over17'],ms(r['apply']),ms(r['preblank_mean']),r['sum_defer'],r['sum_force'],r['max_ready'],r['max_queue'],r['end_queue'],num(r['sum_fill']),r['end_gaps']])
    return grid('方式 予算ms ＞17ms 反映 VBlank前 延期 例外 近景完成待ち最大 生成待ち最大 終端残 補完延べ 足元欠落',result)
def workloads():
    data=[]; lines=[]
    for label,key,color in [('送信前・混合計算','pre','#ff8a84'),('送信後・混合計算','post','#65edcd'),('送信後・待機','sleep','#ffc477')]:
        pts=[]
        for i in range(6):
            n=f'{key}-{i}' if i else 'light-sync'
            r=row(n);pts.append(int(r['over17']))
            data.append([label,i,ms(r['workload']),num(r['sum_batches']),r['over17'],*times(n,'frame_p99 preblank_mean active_mean ge_wait fence'),r['end_queue']])
        lines.append((label,pts,color))
    # Two zero lines would hide one another. Use the table to compare sleep.
    return chart(lines[:2],list(range(6)),0,100,[0,20,40,60,80,100],'件')+grid('位置 追加ms 実測ms 32件単位 ＞17ms P99 VBlank前 待ち除外 GE待ち 送信〜同期 終端残',data)
def graphics():
    rows=[]
    for n,label,delta in [('ge-0','対照','ge-control'),('ge-1','頂点形式再利用','draw-1'),('ge-2','地下遮蔽','draw-2'),('ge-4','平水面','draw-4'),('ge-8','投影寸法','draw-8'),('ge-3','形式＋遮蔽','draw-3'),('ge-15','全て','draw-15'),('packet-rgb','索引結合','packet')]:
        r=row(n,'dive')
        rows.append([label,*[f"{float(r[k]):,.1f}" for k in ['triangles','draws','types','water','projected']],*times(n,'list ge_wait preblank_mean','dive'),rgb[delta]['changed'],num(rgb[delta]['pixels'])])
    return grid('収録条件 三角形 命令 形式指定 水面枚数 投影枚数 リスト GE待ち VBlank前 差あり枚数 差画素',rows)
def stress():
    rows=[]
    for seed in [7,73,91]:
        for n in [f'stress-{seed}-0',f'stress-{seed}-3',f'settle-{seed}']:
            r=row(n);a=read(n)
            last=max((u['i'] for u in a if u['queue'] or u['guard'] or u['active_out']),default=-1)
            rows.append([n,len(a),row(n,'moving')['over17'],r['over17'],ms(r['frame_p99']),r['end_gaps'],r['end_stale'],r['max_queue'],r['end_queue'],'—' if last==len(a)-1 else last+1,exits[n]['cpu']])
    return grid('試行 全長 移動中超過 全超過 P99 足元欠落 旧版破棄 生成待ち最大 終端残 安定開始 CPU生成',rows)

def render():
    r=row('shipping')
    q=row('shipping-3')
    old=row('base')
    p=table('routes-summary')
    a=f"""<!doctype html><html lang="ja"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>FarCraft ｜ ME-30–41 ｜ PPSSPP ONLY</title><style>{(here/'style.css').read_text()}</style>
<nav><div><strong>FC　/　ME</strong><a href="#results">総合</a><a href="#cause">超過の原因</a><a href="#work">3 ms の使い道</a><a href="#rules">反映予算</a><a href="#render">描画負荷</a><a href="#world">距離・画質</a><a href="#stress">長距離</a><a href="#files">資料</a></div></nav>
<main><header><div class="eyebrow"><span class="badge">PPSSPP ONLY</span>　 FARCRAFT　 /　 ME-30 — ME-41</div>
<h1>512 m の描画と、次のフレームに使える時間</h1>
<p>比較基準は 0033cbf。13×13、480×272、seed 7 で同じ操作を再生。編集のない近景の天空光計算を ME へ移し、境界の再構築を局所化した。GE にリストを渡した後なら、混合計算を 3 ms 追加しても通常区間で 17 ms 超過は {q['over17']} 件。現在の表示に必要な計算を送信前に増やすと結果は変わる。</p>
<div class="numbers"><div><small>通常区間の 17 ms 超過</small><span>10 → {r['over17']}</span>492 フレーム</div>
<div><small>ME-41 の P99</small><span>{ms(r['frame_p99'])} ms</span>VBlank 込み</div>
<div><small>送信後に追加した混合計算</small><span>{ms(q['workload'])} ms</span>平均 ／ 32 件ずつ</div>
<div><small>ME-29 → ME-41 の RGB 差</small><span>{rgb['shipping']['changed']} / 496</span>同一画角・同一距離</div></div></header>"""
    a+=section('results','01　 /　 ME-37・41','通常区間と全区間を分けて読む')
    a+=movie('final','ME-29、ME-41、送信後に 3 ms 追加。収録は別走行。バーは非収録のゲーム内時間、白線は 16.683 ms。動画は比較のため毎秒 30 ステップで再生する。')
    main=['base','cpu','perf','perf3','rim-512','shipping','shipping-3']
    a+=compare(main)
    a+='<p>表の単位は ms。通常区間は 0〜494 から保存 108、世界生成 117、復元 131 を除いた 492 件。開始直後の 0 を含む。平均・中央・P95・P99・最大は VBlank と交換を含む。VBlank 前は GE 待ちと HUD まで。待ち除外は全体から GE・VBlank・明示的な ME 応答待ちと模擬待機を引いた経過時間。CPU 使用率ではない。</p>'
    a+=f"""<p>交換間隔は直前の交換完了から次の交換完了まで。ME-29 では未取得。最新版の平均 {ms(r['cadence_mean'])} ms、最大 {ms(r['cadence_max'])} ms。開始前に 1 回だけ位相を合わせた待機 {ms(r['align'])} ms は別計上。元の収録、無収録、開始同期なしの値も保存した。</p>"""
    a+='<details><summary>保存・生成・復元を含む 495 件の統計</summary>'+compare(main,'total')
    a+=grid('試行 保存108 世界117 復元131',[[labels[n],*[ms(steps[n][i]['frame']) for i in [108,117,131]]] for n in ['base','perf','shipping','shipping-3']])+'</details>'
    a+=grid('試行 ME投入 完了 近景ME 遠景ME CPU近景 取消 旧版破棄 エラー 終了時ME残 スタックB',
        [[labels[n],*[num(exits[n][k]) for k in 'sent done chunks far cpu cancelled stale errors pending stack'.split()]] for n in ['base','perf','shipping','shipping-3']])
    a+='<p class="hint">終了ログは初期生成と切り替えを含む。コア生成ログ、ゲーム内 core、sent と done、正常停止を照合。P95 と P99 は昇順の切り上げ順位。収録なしではゲームの毎フレームのファイル・ログ出力を停止し、メモリ内の計測列を最後に保存。エミュレーターの起動・診断ログは残す。</p></section>'
    a+=section('cause','02　 /　 ME-30・33','急降下で期限を越えた理由')
    a+='<p>基準の 17 ms 超過は 0、315、316、317、318、320、340、343、345、346。フレーム 0 は処理 9.354 ms と VBlank 待ち 9.031 ms が重なった初回の位相。残る 9 件は高い GE 負荷に近景の公開処理が加わった区間に集中した。</p>'
    a+=grid('基準315〜346 n 描画準備 うち反映 GE待ち VBlank前 三角形 Draw',
            [[lab,row('base',tag)['n'],*times('base','prepare apply ge_wait preblank_mean',tag),*[round(float(row('base',tag)[k])) for k in ['triangles','draws']]] for lab,tag in [('通常','hit'),('遅延','miss')]])
    a+='<h3>VBlank 待ちを呼ぶまでの時間</h3>'
    a+=chart([(labels[n],[r['preblank']/1000 for r in steps[n][315:347]],color) for n,color in [('base','#ff8a84'),('light-sync','#ffc477'),('shipping','#65edcd')]],list(range(315,347)),11,18,[11,12,13,14,15,16,17,18],'ms')
    a+='<p>メーターを同じにした対照で、ME の入力スナップショットに周囲 3×3 の編集がない場合だけ照明を移管した。315〜346 の反映は 1.026 → 0.399 ms、うち天空光は 0.628 → 0.001 ms。GE 待ちは 11.177 → 11.176 ms。三角形・命令・コピー量は同水準で、遅延は 10 → 0。GE の基礎負荷が大きい状況で、CPU の再計算が期限を越える直接の引き金だった。</p>'
    a+=compare(['base','meter','sync-start','light','light-sync'])
    a+='<details><summary>ME-37 で照明移管の効果を分離した比較動画</summary>'+movie('timing','ME-29 と照明移管後の比較。右端は送信後の 3 ms 追加。')+'</details>'
    a+='<p>例として 345 は待ちに入るまでが 17.491 → 16.279 ms。326 は基準 16.474 ms に対し計器追加で 16.481 ms に増え、初回 0 と入れ替わって遅延した。<a href="https://github.com/hrydgard/ppsspp/blob/v2.0.2/Core/HLE/sceDisplay.cpp#L1049-L1069">PPSSPP v2.0.2 の待機処理</a>は次の垂直帰線まで 115 µs 以下だと待ちを 1 回増やす。呼び出し時の位相と計測範囲外の処理も影響するため、固定の 16.67 ms だけでは予測できない。開始同期だけでは超過は消えず、照明移管のみでも消えた。</p>'
    a+='<h3>全フレームを調べる</h3>'+timeline()
    a+='<p class="hint">時間の合計は色分けした 9 区間のみ。反映・境界は準備の内数。ME は発行と完了を観測し、実行区間を推測で加算しない。GE は送信後も動き得るため、GE 待ちと GE 実行時間を区別した。入力から画面交換の代理値は frame 列。物理入力やパネル遅延は含まない。</p>'
    a+=grid('急降下32件 容量管理 交換・複製 天空光 リム公開 要求削除 境界同期 明示書戻し 複製B',
        [[labels.get(n,n),*times(n,'capacity transfer sky rim retire seam cache','dive'),num(round(float(row(n,'dive')['copied'])))] for n in ['sync-start','light-sync','perf','stitch','rim-512','extreme','rim-2048']])
    a+='<p>AO はワーカーの頂点展開に含まれ、公開時の再計算はない。Tile は公開中に借用し、複製しない。編集や光源がある場合は CPU が計算する。容量管理は予備の取得、予約、解放を含む。書戻しは近景と遠景で明示した呼び出しのみ。境界の書戻しは境界同期に含めた。PPSSPP の観測値から物理キャッシュの所要時間は求められない。</p>'
    c=table('component-stats')
    a+='<details><summary>PC の単独検査と確保・解放</summary><p>各 807 件。実際の反映関数でホストの確保・解放を計数。AO は展開済みの上面頂点色と照合した後、同じサンプルで算術部のみを反復。Tile も比較用に別途複製した。これら 2 項目は仮想コスト。単位は PC の ns、OS の割込みを含む。</p>'
    a+=grid('照明済み 指標 中央 P95 P99 最大 合計',[[r[k] for k in 'lit metric median p95 p99 max sum'.split()] for r in c])+'</details></section>'
    a+=section('work','03　 /　 ME-34','描画送信後に独立した計算を回す')
    a+='<p>横軸は追加した計算量の目標 ms、縦軸は 17 ms 超過件数。物理の接地反発、Mob の隣接評価、液体流量、回路減衰、ローカル通信パケットの差分とチェックサムを交替で実行。256 要素の専用配列を使い、32 件ごとに時計を読む。外部通信やワールド状態の変更は行わない。</p>'+workloads()
    a+='<p>急降下で送信後に約 3.007 ms の計算を入れると、GE 待ちが平均 11.176 → 8.169 ms に縮んだ。次回準備と待ちを合わせた時間はほぼ一定。照明移管の対照版では送信前に置くと 70 件の超過。最終ビルド ME-41 でも同じ 3 ms を送信前に置くと 60 件、送信後は 0 件だった。将来の AI 候補計算など、今の描画に依存せず次回以降に結果を確定できる処理に向く。物理・入力全体を一律で遅らせてよい証拠にはならない。</p>'
    a+=compare(['shipping-pre3','shipping','light-sync','verify-0','post-3','verify-3','pre-3','pre-sleep-3','shipping-3'])
    a+='<p class="hint">待機は sceKernelDelayThread で比較した。待機中は演算件数ゼロ。処理の余力は合成負荷での条件付き結果で、ゲーム側の計算は全て従来どおり進めた。</p></section>'
    a+=section('rules','04　 /　 ME-31','反映を後回しにすると、近景の完成が遅れる')
    a+='<p>照明移管を切り、開始同期だけをそろえた。件数は遠景・近景合計。時間は処理開始前の見積もりで、公開を途中で分割しない。残時間方式は 16.3 ms からロジック、過去の CPU 処理、8.5 ms を引く。GE 予測は最後の項を直近の送信〜同期時間の平滑値に替える。優先方式は近景に最大 0.75 ms を予約する。</p>'+policy()
    a+='<p>近景予約 2 枠、遠景は固定枠。足元と編集を優先し、近景は連続 2 回の保留後に例外を認める。遠景の進行も保証するためソフト上限。補完は未完成の詳細スロットを遠景で覆う延べ件数。同じ 17 ms 超過ゼロでも、補完増加と終了時の未完成が残った条件は標準から外した。採用は追加上限なし、照明移管と局所更新。</p></section>'
    a+=section('render','05　 /　 ME-32・38','命令をまとめても、フレーム全体の短縮は小さい')
    a+='<p>上段は描画条件を 1 つずつ変えた収録走行。三角形はストリップの縮退を含み、Draw は実際の送信回数。最初の 7 条件は同じ計測用ビルド。最終行は ME-37 に対する索引結合。数値は 315〜346 の平均。画素差だけは全 496 枚の合計。水面・投影の枚数は 1 フレームの対象パッチ数。</p>'+graphics()
    a+='<p>従来の視錐台、セクション、背面、8 B 頂点、16 bit 索引、アトラスを維持。前後の並べ替えや、座標原点をずらす旧スカート方式は以前の画素差を理由に再採用していない。</p>'
    a+='<ul><li>同一頂点形式の再指定はほぼ消えたが、リスト生成の短縮の大半を GE 待ちが相殺した。</li><li>高度 96 m 超の下向きで、手前から対象まで共通の面がある場合だけ地下セクションを除いた。223 画素が変化し、うち 220 は下帯。覆われるはずの面と最終画素の一致は別に検査する必要がある。</li><li>遠景の外周頂点を残す扇形化は、平坦な海面でも色差が出た。投影幅の近似が約 40 px 未満かつ高低差 5 m 以下のパッチも同様。いずれも実験限定。実ピクセルの重ね描き回数は未計測。</li><li>ME-38 は高度 114 m 超で、同じメッシュ内の断片を 1 本の索引に結合。最大 384 面、1 フレーム 768 面まで再構築。現在のリストが参照しない領域だけを更新した。約 790 KiB 増に対して短縮が小さく標準から外した。</li></ul>'
    a+=compare(['ge-q0','ge-q3','ge-q15','perf','packet'])
    a+='<p class="hint">非収録対照は ge-q0、形式＋遮蔽が ge-q3、全てが ge-q15。フレーム時間だけで品質を判断しない。</p></section>'
    a+=section('world','06　 /　 ME-36・39・40','距離別の提案と画面比較')
    a+=movie('range','ME-40 で 512、1024、2048 m を同時再生。近景範囲は同じ。距離で霧と遠景の格子間隔が変わる。')
    a+=compare(['perf','balanced','extreme','stitch-control','stitch','stitch-pre','rim-512','rim-1024','rim-2048','rim-512-3','rim-1024-3','rim-2048-3'])
    a+='<p>ME-39 は同じ原点で 1 件だけ近景が確定したとき、該当チャンクと隣の境界を更新し、頂点と Draw の順序を維持する。原点の変更や複数確定では全再構築。ME-40 はさらに遠景の欠落走査を外周 2 列に限定。前の未完成外周は原点が 1 パッチ動くと内側 1 列まで来る。大きな移動は全走査。近景マスクは前後の矩形のみ更新する。PC で欠落キー順、マスク、スカート、描画区間を全再構築版と比較した。</p>'
    a+=grid('モード 遠景 格子 詳細 方針',[
        ['Performance','512 m','8 m','13×13','画質優先の初期設定。2 枠、照明移管、局所境界'],
        ['Balanced','1024 m','16 m','13×13','遠景の階層判定を追加。中距離の細かさに注意'],
        ['Extreme','2048 m','16 m','13×13','階層判定と外周走査。高負荷を想定した研究設定']])
    a+='<p>ME-41 は対話時の初期設定を 512 m にした。距離別試験は計画ファイルで指定する。30 fps 固定や間引きはしていない。1024 m と 2048 m は距離別の従来格子をそのまま使う。単一の移動経路で実機の 60 fps や安定性全般は判定できない。</p>'
    a+=movie('rgb','CPU 参照、照明移管後の非同期 ME、増幅した RGB 差。足元欠落と遠景補完はゲーム内部のカウンターで別に記録。')
    a+=grid('左 右 差あり枚数 差画素 上帯 中帯 下帯 中央 最大差≧32 最終',
        [[k['first'],k['second'],*[num(k[f]) for f in 'changed pixels horizon middle foot center strong last'.split()]] for k in rgb.values() if not k['test'].startswith('draw-')])
    a+='<p>ME-37 と ME-40 の同距離比較では 1024 m が 13 枚、2048 m が 12 枚変化。すべて下帯で、最後には一致した。各距離の CPU 参照と比べると差のある枚数は 25 → 18、29 → 17 に減少。1024 m の 13 枚では補完数も違った。2048 m は補完数が同じで三角形数が異なり、生成順や公開対象の違いを残す。個々の差の原因は未確定。</p>'
    a+='<p class="hint">全 496 枚、RGB のいずれかが違う画素。上・中・下は縦 91、90、91 px で分割。中央 160×90 は中帯と重なる。異なる距離の差には霧、格子、投影距離の変更も含む。同距離の比較とは区別する。動画圧縮前の数値を掲載した。</p></section>'
    a+=section('stress','07　 /　 ME-35・41','通常経路を外れたときの限界')
    a+='<p class="warn">100 m/s で往復し、旋回、急降下、上昇、180 度反転、6 ステップごとの編集を同時に行う合成カメラ。最初の 216 ステップが移動。stress は ME-37 で末尾の数字が追加 ms、settle は ME-41 で送信後 3 ms と長い停止を組み合わせた。移動中の超過が残る。足元欠落ゼロは全近景の即時完成を意味しない。</p>'+stress()
    a+='<p>旧版破棄は編集で古くなった結果を拒否した回数。処理した世代、座標と予約を検査し、編集と衝突の確定を CPU に残した。未照合の全経路について誤適用ゼロを数学的に保証するものではない。</p>'
    a+=f"""<h3>PC の並列ワーカーを使った往復試験</h3><p>全 {len(p)} 経路、{num(sumcol(p,'steps'))} ステップで {sumcol(p,'edits')} 件の編集。足元欠落 {sumcol(p,'holes')} 件、旧版破棄 {sumcol(p,'rejected')} 件。同期点でセーブを再符号化し、停止後の近景頂点、リム、遠景とスカートを CPU で再構築して照合した。実時間はホスト OS の負荷と 150 µs の待機を含む。ゲーム内秒への換算は行わない。</p>"""
    a+='<details><summary>14 経路の内訳</summary>'+grid('seed 出発地 距離 ステップ 足元欠落 編集 旧版破棄 取消 待ち最大 ピークB',[list(line.values()) for line in p])+'</details></section>'
    a+=section('files','08　 /　 DATA','メモリと再現資料')
    a+=grid('対象 内訳',[
        ['常駐頂点・生成','フレーム行の memory は近景メッシュ、遠景、パイプライン、追加判定表などの追跡ピーク'],
        ['近景','メッシュ 8 MiB 上限、ME 2 枠、各 2,048 面、予備 64 KiB × 最大 4'],
        ['ME-39','再利用する境界作業領域は 256 頂点 × 8 B'],
        ['別計上','表示リスト 512 KiB × 2、ME スタック 64 KiB、表示バッファ、ゲーム状態など'],
        ['計測配列','48 語＋28 語を各 496 行で 150,784 B。ME-29 より 55,552 B 増加。再生時のみ']])
    a+=f"""<p>ME-29 から ME-41 の 512 m 追跡ピーク差は {int(r['max_memory'])-int(old['max_memory']):+,} B。全ヒープの変化ではない。PC でワーカー確保を検査。直接呼び出しの静的検査では Rust O32 と C EABI32 を分離して扱った。境界処理や間接分岐を含む全経路の証明は未完了。PPSSPP の共有 RAM とスライス実行では、実機のキャッシュ整合性、実効帯域、発熱、表示遅延、独立した 3 プロセッサの稼働率は検証できない。</p>"""
    a+='<p>ゲーム用 Rust 試験 23 件、研究機能を有効にしたエンジン 74 件、通常機能のエンジン 67 件に合格。旧ワーカーの比較 16,005 件、取消 117 件を再確認した。PPSSPP ボタン操作でも建築・保存・復元・滑空・終了を確認し、建築と復元の RGB が一致した。</p>'
    a+='<p>全試行の個別値は steps-試行名.csv。単位は µs、メモリは B。base の追加計器、旧ビルドの描画補助列は未計測で生データ上は 0。詳細は同梱文書に記載。展開後はこの HTML を直接開ける。</p>'
    a+='<div class="links">'+''.join(f'<a href="{f}">{lab}</a>' for f,lab in [('performance.csv','全条件'),('quantiles.csv','分位点'),('cause.csv','急降下'),('policies.csv','予算'),('components.csv','PC 内訳'),('capacity.csv','余力'),('render.csv','GE'),('stress.csv','負荷'),('routes.csv','PC 長距離'),('pixels.csv','画素'),('exit.csv','終了検査'),('README.md','条件と再現'),('callgraph.txt','静的検査')])+'</div></section>'
    a+='<footer>FARCRAFT　/　PPSSPP ONLY　/　研究用バイナリを実機へ転送しないでください。</footer></main></html>'
    (out/'index.html').write_text(a)
if __name__=='__main__':render()
