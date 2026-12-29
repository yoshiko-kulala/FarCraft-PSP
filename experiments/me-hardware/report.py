"""Offline HW-15 evidence bundle. Explicit inputs only. Never package an executable."""
import csv
from hashlib import sha256
from html import escape as esc
from html.parser import HTMLParser
import io
import json
from pathlib import Path
import re
import subprocess
from xml.etree import ElementTree
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

root = Path(__file__).resolve().parents[2]
out = root / 'results/hw'
doc = root / 'docs/research/me-hardware'
dst = out / 'report'
archive = out / 'FarCraft-ME-HW-offline.zip'
ver = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=root, text=True).strip()
base = 'https://github.com/yoshiko-kulala/FarCraft-PSP/blob/'
pin = '4342b9813ac8f85ba7b7eff0635bfa404237658c'
files = {}
notice = 'NOT TESTED ON HARDWARE / DO NOT DEPLOY'


def put(name, value):
    assert name not in files and '..' not in name and not name.startswith('/')
    suffix = Path(name).suffix
    assert suffix in {'.csv', '.json', '.svg', '.html', '.txt', '.png'}
    if suffix == '.png':
        assert value.startswith(b'\x89PNG') and name.startswith('PPSSPP_ONLY')
    else:
        if isinstance(value, bytes):
            value = value.decode()
        assert not re.search(r'/home/|/Users/|/mnt/[a-z]/|BEGIN .*PRIVATE KEY|[\w.+-]+@[\w.-]+\.\w+|\x00', value), name
        if suffix == '.svg':
            ElementTree.fromstring(value)
        value = value.encode()
    files[name] = value


def rows(name):
    return list(csv.DictReader(io.StringIO(files[name].decode())))


def export(name, header, data):
    b = io.StringIO()
    writer = csv.writer(b, lineterminator='\n')
    writer.writerow(header.split())
    writer.writerows(data)
    put(name, b.getvalue())


def read(name):
    return (out / name).read_text(errors='replace')


def digest(p):
    return sha256(p.read_bytes()).hexdigest()


def evidence():
    for name in ['soak.csv', 'asan-soak.csv', 'abi/abi.csv', 'abi/manifest.json',
                 'candidates/artifacts.csv', 'candidates/manifest.json',
                 'offline/index.html', 'offline/history.csv', 'offline/cases.csv',
                 'offline/memory.csv', 'offline/report.json',
                 'replay/games.csv', 'replay/rgb.csv']:
        put(name, (out/name).read_bytes())
    for d in (512, 1024, 2048):
        key = f'replay/diff-{d}.csv'
        put(key, (out/key).read_bytes())
        assert len(rows(key)) == 496
    pic = 'PPSSPP_ONLY-512-397-me.png'
    put(pic, (out/'replay'/pic).read_bytes())
    for stem, num in [('prior-art', 24), ('backend-selection', 12)]:
        key = stem + '.csv'
        put(key, (doc/key).read_bytes())
        assert len(rows(key)) == num
    manifest = json.loads(files['candidates/manifest.json'])
    assert len(manifest) == 22
    for r in manifest:
        p = root/'build/hw/candidates/DO_NOT_DEPLOY'/r['stage']/r['file']
        assert r['sha256'] == digest(p) and r['submit'] is False and r['status'] == notice
        assert r['source'] == digest(root/'experiments/me-hardware/candidate/entry.c')
    abi = json.loads(files['abi/manifest.json'])
    assert not abi['changed'] and abi['source_commit']
    for fn, fingerprint in abi['sources'].items():
        assert digest(root/'experiments/me-hardware/abi'/fn) == fingerprint
    for k, link in abi['links'].items():
        if link['status'] == 0:
            assert not link['deploy'] and link['sha256'] == digest(
                root/'build/hw/abi/NOT_TESTED_ON_HARDWARE_DO_NOT_DEPLOY'/(k+'.elf'))
    assert abi['worker']['covered'] == 28
    assert 'paths=7 passed=7' in read('parent-host.txt')
    assert json.loads(files['offline/report.json'])['summary']['passed'] == 75
    assert all(s['deployment'] == s['advance'] == 'False' for s in rows('offline/cases.csv'))
    for name, jobs in [('soak.csv', 3200000), ('asan-soak.csv', 192000)]:
        r = rows(name)
        assert len(r) == 8 and sum(int(a['submitted']) for a in r) == jobs
        for a in r:
            assert a['submitted'] == a['retired'] and a['published'] == a['fenced']
            assert int(a['retired']) == int(a['published']) + int(a['dropped'])
            assert int(a['faults']) == 0
    for log in ['route.log', 'asan.log']:
        msg = read(log)
        assert 'FAILED' not in msg and sum(map(int, re.findall(r'ok\. (\d+) passed;', msg))) == 15
        put(log.split('.')[0]+'-tests.txt', msg)
    for filename, count in [('engine-tests.txt',74), ('me-tests.txt',23)]:
        msg = read(filename)
        assert re.search(r'test result: ok\. [1-9]\d* passed; 0 failed', msg) and 'FAILED' not in msg
        assert sum(map(int,re.findall(r'ok\. (\d+) passed; 0 failed', msg))) == count
        put(filename,msg)
    assert read('replay/legacy.log').splitlines() == [
        k+' PASS' for k in ['disabled','probe-interpreter','probe-jit','rust-jit','rust-interpreter','stream']]
    assert 'ORDER all=40320 observed=1680 old=1540 strict=1' in read('route.log')
    bad = re.findall(r'INJECT (\w+) (\w+) pinned=(\d+)', read('route.log'))
    assert len(bad) == 16
    export('faults.csv', 'injection rejected_by pinned', bad)
    pc = [list(map(int, s.split(','))) for s in re.findall('ROUTE ([0-9,]+)', read('route.log'))]
    old = [list(map(int, row)) for row in re.findall(
        r'STREAM OK side=(\d+) far=(\d+) matched=(\d+) cancelled=(\d+)', read('replay/stream.log'))]
    assert len(pc) == len(old) == 9
    assert [[s,d,n+f,c] for s,d,n,f,e,c in pc] == old
    assert sum(r[2] for r in old) == 16005 and sum(r[3] for r in old) == 117
    export('routes.csv', 'side metres PC_near PC_far edited PC_cancelled ME41_matched ME41_cancelled',
           [p+o[-2:] for p,o in zip(pc, old)])
    control = []
    for cpu in ['jit', 'interpreter']:
        msg = read('wire/'+cpu+'.log')
        assert 'Media Engine created' in msg and 'HW WIRE core=1' in msg
        hit = re.search('HW WIRE OK matched=(320) near=(64) stopped=1 stack=(\\d+)', msg)
        parent = read('parent/'+cpu+'.log')
        assert 'HLE STOP' not in parent and 'HLE PARENT END' in parent
        assert parent.count('HLE START') == parent.count('HLE RELEASED') == 4
        control.append([cpu, *hit.groups(), 4])
    export('emulator.csv', 'PPSSPP_ONLY matched near stack_bytes T00_released', control)
    scores = rows('replay/games.csv')
    assert len(scores) == 9 and all(s['sent'] == s['done'] and s['stopped'] == '1' and
        s['pending'] == s['errors'] == s['gaps'] == s['stale'] == '0' for s in scores)
    assert len(rows('replay/rgb.csv')) == 3
    for r in rows('replay/rgb.csv'):
        a = rows('replay/diff-'+r['m']+'.csv')
        assert int(r['pixels']) == sum(int(x['full']) for x in a)
        assert int(r['changed']) == sum(int(x['full']) != 0 for x in a)
        assert a[-1]['full'] == r['final'] == '0'


STYLE = """
*{box-sizing:border-box}body{margin:0;color:#163346;background:#f1f5f6;font:16px/1.8 system-ui,'Noto Sans JP',sans-serif;font-variant-numeric:tabular-nums}
main,nav{max-width:1160px;margin:auto;padding:0 4%}main{padding-bottom:5em}nav{display:flex;flex-wrap:wrap;gap:1.25rem;padding-block:1.1em}
a{color:#00656b;text-decoration-thickness:1px;text-underline-offset:4px;overflow-wrap:anywhere}
header,article,section,figure{background:white;border:1px solid #cedce0;border-radius:12px;padding:clamp(15px,3vw,32px);margin:0 0 20px}
header{background:#112f43;color:white;display:grid;grid-template-columns:1.18fr 1fr;gap:28px;align-items:center}
header a{color:#92e0d8}header img{border-radius:6px;width:100%;display:block}header small{color:#b3cfdb}
h1{font-size:clamp(25px,3.3vw,41px);letter-spacing:-.025em;line-height:1.35;margin:10px 0 16px}
h2{font-size:1.48em;margin:0 0 10px}article h2{border-top:1px solid #d2dcdf;padding-top:1.1em;margin-top:1.65em}
p{margin:.65em 0 1em}h3{font-size:1.12em}strong{color:#8d321d}header strong{color:#ffba96}
.split{display:grid;grid-template-columns:1fr 1fr;gap:1.5em}.split>div{min-width:0}
.caption,figcaption{color:#486674;font-size:.88em}.cap{font-weight:760;font-size:.8em;color:#137472;letter-spacing:.08em}
.tbl,pre{overflow:auto;max-width:100%;margin:1em 0}table{border-collapse:collapse;width:100%;font-size:.91em;line-height:1.6}
td,th{padding:10px 12px;text-align:left;vertical-align:top;border-bottom:1px solid #dce5e8;min-width:6em}
td:first-child,th:first-child{min-width:3em}th{background:#e7f0f0;color:#123e50}tr:nth-child(2n){background:#f7f9fa}
code,pre{font:14px/1.8 ui-monospace,monospace;background:#eef3f5;border-radius:4px;overflow-wrap:anywhere}
pre{padding:16px}figure{padding:14px}figure img{display:block;width:100%;max-width:930px;margin:auto}
summary{cursor:pointer;color:#00656b;font-weight:bold;padding:.55em 0}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(190px,1fr));gap:10px}
.grid a{padding:10px;background:#edf4f5;border-radius:5px;text-decoration:none}details{border-top:1px solid #dce5e8;margin-top:16px}
@media(max-width:760px){header,.split{grid-template-columns:1fr}body{font-size:15px}.wide{overflow:auto}.wide img{min-width:660px}}
@media print{nav{display:none}section,header{break-inside:avoid}body{background:white}header,header small,header strong{color:#132e3a}}
"""


def page(title, body):
    return f'''<!doctype html><html lang="ja"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; img-src 'self' data: file:; style-src 'unsafe-inline'">
<title>{esc(title)} | FarCraft PSP</title><style>{STYLE}</style>
<nav><a href="index.html">FarCraft　/　HW</a><a href="index.html#results">計測</a>
<a href="index.html#design">構成と寿命</a><a href="index.html#docs">資料</a>
<a href="readiness.html">移行判定</a><a href="next-session.html">再現</a></nav>
<main>{body}<p class="caption">{notice}　·　基点 {pin[:7]}　·　research/me-hardware</p></main></html>'''


def table(cols, data, render=esc):
    def row(tag, fields):
        return '<tr>'+''.join(f'<{tag}>{render(str(f))}</{tag}>' for f in fields)+'</tr>'
    return '<div class="tbl"><table><thead>'+row('th', cols)+'</thead><tbody>'+''.join(
        row('td', values) for values in data)+'</tbody></table></div>'


def inline(s):
    def link(m):
        label, url = m.groups()
        if not url.startswith('https://'):
            name, _, anchor = url.partition('#')
            p = (doc/name).resolve()
            assert p.is_file(), p
            if p.parent == doc:
                url = p.name.replace('.md', '.html')
            else:
                url = base+ver+'/'+str(p.relative_to(root))+('#'+anchor if anchor else '')
        return f'<a href="{url}">{label}</a>'
    s = re.sub(r'\[([^\]]+)\]\(([^)]+)\)', link, esc(s))
    s = re.sub(r'\*\*(.+?)\*\*', r'<strong>\1</strong>', s)
    return re.sub(r'`([^`]+)`', r'<code>\1</code>', s)


def render_md(path):
    lines = path.read_text().splitlines()
    buf = []
    i = 0
    while i < len(lines):
        line = lines[i]
        i += 1
        if not line.strip():
            continue
        if line.startswith('```'):
            j = lines.index('```', i)
            buf.append('<pre>'+esc('\n'.join(lines[i:j]))+'</pre>')
            i = j+1
        elif line.startswith('|'):
            data = [line.strip('|').split('|')]
            while i < len(lines) and lines[i].startswith('|'):
                data.append(lines[i].strip('|').split('|'))
                i += 1
            buf.append(table(data[0], data[2:], inline))
        elif m := re.match(r'^(#{1,4}) (.+)', line):
            h = 'h'+str(len(m[1]))
            buf.append(f'<{h}>{inline(m[2])}</{h}>')
        else:
            buf.append('<p>'+inline(re.sub('^- ', '●　', line))+'</p>')
    put(path.stem+'.html', page(lines[0].lstrip('# '), '<article>'+''.join(buf)+'</article>'))

BLUE, GREEN, RED = '#315879', '#05766f', '#a73e27'


def text(x, y, body, color='#14374b', size=16, anchor='start'):
    return (f'<text x="{x}" y="{y}" fill="{color}" font-size="{size}" '
            f'text-anchor="{anchor}">{esc(str(body))}</text>')


def rect(x, y, w, h, color):
    return f'<rect x="{x}" y="{y}" width="{w}" height="{h}" rx="5" fill="{color}"/>'


def figure(key, title, h, svg, width=900):
    name = key+'.svg'
    put(name, f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {h}" '
        f'width="{width}" height="{h}" font-family="system-ui,sans-serif">'
        f'<title>{esc(title)}</title>{rect(0,0,width,h,"white")}{svg}</svg>')
    return f'<figure><div class="wide"><img src="{name}" alt="{esc(title)}"></div><figcaption>{esc(title)}</figcaption></figure>'


def lanes(key, label, groups):
    graph = ''
    for i, (name, values, color) in enumerate(groups):
        y = 12 + i*65
        graph += text(7, y+29, name, color, 16)
        w = (740-(len(values)-1)*30)//len(values)
        for j, item in enumerate(values):
            x = 146+j*(w+30)
            if j:
                graph += text(x-15, y+30, '→', color, 23, 'middle')
            graph += rect(x,y,w,48,color)+text(x+w/2,y+30,item,'white',16,'middle')
    return figure(key, label, 16+65*len(groups), graph)


def diagrams():
    layout = lanes('architecture', '実行環境ごとの境界。起動部を相互にリンクしない。', [
        ('PC','CPU 対照 / Wire v1 / 模擬 ME'.split(' / '),BLUE),
        ('PPSSPP ONLY',['専用親プログラム','仮想コア用リング','ME 専用作業域'],GREEN),
        ('CPU 候補',['HW-T00','終了要求 1 回','実機では未確認'],BLUE),
        ('ME 候補',['HW-T01〜10','起動拒否','インポート 0'],RED)])
    life = lanes('lifecycle','正常時と異常時の遷移。応答がない場合の戻り道は設けない。',[
        ('開始',['Disabled','Initializing','Ready','Running'],BLUE),
        ('正常終了',['Draining','Stopping','停止・復元証跡','Stopped'],GREEN),
        ('開始前失敗',['Faulted','参照不在の証明','CPU 切替可'],BLUE),
        ('停止不明',['新規投入禁止','Quarantined','コード・領域保持'],RED)])
    ownership = lanes('ownership','CPU・ME・GE の所有権。受信と再利用は別に判定。',[
        ('入力',['CPU 専有','書戻し・通知','ME 取得'],BLUE),
        ('応答',['ME が生成','結果公開','完了通知','CPU が照合'],GREEN),
        ('採用',['CPU が確定','GE に公開','GE フェンス','枠返却'],BLUE),
        ('破棄',['取消・世代違い','所有権返却を検査','非公開のまま返却'],GREEN)])
    mem = ''
    for i, (offset, length, owner, part) in enumerate([
            (0,64,'CPU','要求と範囲'),(64,256,'CPU','固定長の入力'),(320,64,'ME','応答と検査値'),
            (384,65536,'ME','頂点または計算結果'),(65920,64,'固定','境界検査用の値'),(65984,64,'ME','完了通知')]):
        y = 14+i*43
        c = {'CPU':BLUE,'ME':GREEN,'固定':RED}[owner]
        mem += text(95,y+23,f'{offset:,}',anchor='end')+rect(112,y,99,34,c)
        mem += text(162,y+23,owner,'white',16,'middle')+text(235,y+23,part)
        mem += text(625,y+23,f'{length:,} B',anchor='end')
    for i in range(4):
        mem += rect(675,14+i*64,210,56,'#e3eff1')+text(780,49+i*64,f'枠 {i}　66,048 B',BLUE,16,'middle')
    return (layout + figure('layout','左列は枠内の相対位置（B）。高さは模式図。4 枠で 264,192 B。',278,mem)
            + life + ownership)


def bars(key, title, values, limit):
    g = ''
    for i,(name,v,color) in enumerate(values):
        y = 11+36*i
        w = round(v/limit*547)
        g += text(6,y+18,name)
        g += rect(216,y,547,23,'#edf2f4')+rect(216,y,w,23,color)
        g += text(880,y+18,str(v),color,17,'end')
    return figure(key, title, 17+36*len(values),g)


def charts():
    frames, sums = [], []
    for s in sorted(rows('replay/games.csv'),key=lambda a:(int(a['PPSSPP_ONLY'].split('-')[1]),a['PPSSPP_ONLY'])):
        kind, d, extra = s['PPSSPP_ONLY'].split('-')
        tag = 'CPU' if kind=='cpu' else 'ME +3 ms' if extra=='3' else 'ME'
        color = {'CPU':BLUE,'ME':GREEN,'ME +3 ms':'#367d96'}[tag]
        frames.append((f'{d} m　{tag}',int(s['slow']),color))
        sums.append((d,tag,s['p99'],s['all_slow'],s['sent'],s['gaps'],s['stale']))
    performance = bars('delays','通常 492 枚中の 17 ms 超過数。横軸上限 240 枚。',frames,240)
    performance += table(['m','経路','P99 µs','全 495 枚の超過','送信＝回収','中心欠落','stale'],sums)
    diff = rows('replay/rgb.csv')
    performance += '<h3>同視点の RGB 差分</h3>'
    g = ''
    for i, item in enumerate(diff):
        d = item['m']
        y = 35+i*55
        g += text(5,y,f'{d} m')+rect(91,y-20,660,23,'#eef2f3')
        for j, s in enumerate(rows('replay/diff-'+d+'.csv')):
            if int(s['full']) > 0:
                x = 91+j*660/496
                g += rect(x,y-20,2,23,RED if int(s['horizon']) else GREEN)
        g += text(889,y,item['changed']+' / 496 枚',BLUE,16,'end')
    for j in [0,108,140,315,397,494]:
        g += text(91+(j+1)*660/496,185,j,BLUE,14,'middle')
    performance += figure('frames','差分のあるフレーム。緑は下帯のみ、赤は上帯に差。タイトルは −1。',200,g)
    performance += table(['m','差のある枚数','延べ差分画素','上帯','中帯','下帯','最終画素'],
        [[r[key] for key in 'm changed pixels horizon middle foot final'.split()] for r in diff])
    memory = [r for r in rows('offline/memory.csv') if r['profile']=='game' and r['phase']=='peak']
    g = ''
    for i,r in enumerate(memory):
        y = 8+i*37
        amount = int(r['margin'])
        color = RED if amount<0 else GREEN
        left = 239+min(0,amount/1048576*15)
        g += text(5,y+20,r['partition_mib']+' MiB　'+r['distance_m']+' m')
        g += rect(239,y,480,24,'#e9f1f2') + rect(left,y,abs(amount/1048576*15),24,color)
        g += text(889,y+20,f'{amount:+,} B',color,16,'end')
    g += rect(238,0,2,333,BLUE)
    assert len(memory) == 9
    return performance, figure('margin','区画 2 のピーク予算から予備 2 MiB も差し引いた余裕。左向きは不足。',345,g)


def homepage():
    perf, mem = charts()
    docs = ['overview','prior-art','psplink-compatibility','psp-go-compatibility','backend-selection',
            'architecture','abi','cache-coherency','static-analysis','lifecycle','failure-recovery',
            'memory-budget','test-results','hardware-test-plan','readiness','next-session']
    titles = '概要 先行事例 PSPLinkの監査 PSP_goの条件 方式比較 構成 ABI 共有とキャッシュ 命令と到達性 終了処理 障害対応 メモリ予算 試験の詳細 試験計画 移行判定 引継ぎ・再現'.split()
    navigation = ''.join(f'<a href="{name}.html">{idx:02}　{title.replace("_"," ")}</a>'
        for idx,(name,title) in enumerate(zip(docs,titles,strict=True),1))
    for name in docs:
        render_md(doc/(name+'.md'))
    matrix = table(['ID','方式','区分','判断材料'],[list(r.values())[:4] for r in rows('backend-selection.csv')])
    refs = table(['事例','対象機種と FW・CFW','FarCraft での判断'],[
        [r['事例'],r['対象機種とFW・CFW'],r['FarCraftでの判断']] for r in rows('prior-art.csv')])
    readiness = [s.strip('|').split('|') for s in (doc/'readiness.md').read_text().splitlines()
                 if re.match(r'^\|\d+\|',s)]
    assert len(readiness)==18
    status = table(['#','項目','判定','証拠と限界'],readiness)
    downloads = ''.join(f'<li><a href="{s}">{esc(s)}</a></li>' for s in sorted(files)
                        if Path(s).suffix in {'.json','.csv','.txt'})
    notes = table(['段階','ロード範囲','スレッド追加','インポート','試験状態'], [
        ['T00','800 B','16,384 B','6','CPU 限定。HLE で 8 回の回復'],
        ['T01〜10','各 472 B','なし','0','起動拒否。ME 初期化なし']])
    body = f'''
<header><div><small>FARCRAFT PSP　 /　 HW 01–20　 /　 4342b98</small>
<h1>Media Engine と<br>PSPLink の共存条件</h1>
<strong>NO-GO　実機投入不可</strong>
<p>PSP go / 6.61 LME-2.3 で停止後の最終参照と標準機能の復元を保証できない。安全に隔離したままでは毎回の自己解放を満たせない。</p>
<small>{notice}</small></div>
<div><img width="480" src="PPSSPP_ONLY-512-397-me.png" alt="滑空中のゲーム画面">
<small>PPSSPP ONLY　ME-41 固定版　512 m　フレーム 397</small></div></header>
<section><span class="cap">01　判定の根拠</span><h2>ME を使った後に、同じ環境へ戻れるか</h2>
<div class="split"><div><h3>確認できたこと</h3>
<p>別の CFW での Go 動作報告、他機種での PSPLink 併用報告がある。今回の CPU 専用 T00 は仮想環境で終了後の空きと最大連続空きを回復した。</p>
<a href="prior-art.html">先行事例を読む</a></div>
<div><h3>止めた理由</h3><p>画面取得と ME 領域の衝突が報告されている。待ち時間切れ、通信断、割り込み先の残存時にコードを解放できない。実機には一切接触していない。</p>
<a href="psplink-compatibility.html">常駐資源の監査</a></div></div>
<details><summary>18 項目の移行判定</summary>{status}</details>
<details><summary>12 案の採否</summary><p>A はオフライン実装可、B は実機確認が必要、C は追加判断、D は制約と不整合。</p>{matrix}</details>
<details><summary>先行事例 24 件</summary>{refs}</details></section>
<section id="results"><span class="cap">02　PPSSPP ONLY</span>
<h2>ME-41 ゲーム回帰</h2><p>13×13、seed 7、同一入力と視点。通常区間の ME は追加計算 3 ms でも 17 ms 超過が 0 件。切替等を含めると各 3 件。実機 FPS への換算はできない。</p>
{perf}<p class="caption">録画と計時は別実行。中心チャンクの存在は、周辺の描画差がないことを保証しない。<a href="test-results.html">条件と制限</a></p></section>
<section><span class="cap">03　独立試験</span><h2>受渡しと隔離を検査</h2>
<div class="split"><div><h3>PC　320 万ジョブ / 20 万回</h3><p>8 seed で全件回収。公開と GE 返却が各 1,792,184 件。16 種の障害注入では公開と再利用を拒否。別に ASan・LSan 付き 192,000 件を実行した。</p>
<p>基点のエンジン 74 件、ME のライブラリと統合試験 23 件も合格。PC の新形式と PPSSPP の既存回帰でそれぞれ 16,005 比較が一致し 117 件を取消。<a href="routes.csv">経路別 CSV</a></p></div>
<div><h3>仮想 ME　各 320 件</h3><p>固定長形式の整数、配列、遠景、近景を JIT とインタプリタで照合した。これはゲーム回帰とは別の専用プログラム。</p>
<p>独立整数 ELF は全 28 命令を検査。ゲームでは間接分岐 22 箇所とスタック上限が未解決。<a href="static-analysis.html">到達性の詳細</a></p></div></div>
{notes}<p><a href="candidates/manifest.json">候補 22 ファイルの SHA-256・セクション</a>　<a href="abi/manifest.json">解析専用 ELF</a></p></section>
<section><span class="cap">04　メモリ</span><h2>24 MiB 条件の 2048 m は予算超過</h2>{mem}
<p>費目別の設計値を使った見積り。連続割当、常駐領域、キャッシュ、実機での停止は未確認。</p>
<a href="offline/index.html">メモリ明細・75 判定・既存記録 4 群</a></section>
<section id="design"><span class="cap">05　設計図</span><h2>どの処理がどの領域を所有するか</h2>{diagrams()}</section>
<section id="docs"><span class="cap">06　資料と再現</span><h2>日本語資料 16 本</h2>
<div class="grid">{navigation}</div><details><summary>集計値・検証記録・ビルド台帳</summary><ul>{downloads}</ul></details>
<p class="caption">基点 {pin}。参照元・ソースは外部リンク。説明と計測値はオフラインで閲覧できる。実行物、FW、SDK、生ログは含まない。</p></section>'''
    put('index.html',page('実機移行の判定',body))


class Links(HTMLParser):
    def __init__(self, path):
        super().__init__()
        self.path = Path(path)
        self.ids, self.local = set(), []

    def handle_starttag(self, tag, attrs):
        a = dict(attrs)
        assert tag not in ('script','iframe','object','embed','form')
        if 'id' in a:
            assert a['id'] not in self.ids
            self.ids.add(a['id'])
        for key in ['src','href']:
            if key not in a:
                continue
            target = a[key]
            if tag == 'a' and target.startswith('https://'):
                continue
            path, _, anchor = target.partition('#')
            ref = str(self.path.parent/path) if path else str(self.path)
            assert ref in files, (self.path, ref)
            self.local.append((ref,anchor))


def package():
    html = {}
    for name,data in files.items():
        if name.endswith('.html'):
            parser = Links(name)
            parser.feed(data.decode())
            parser.close()
            html[name] = parser
    for parser in html.values():
        for ref, anchor in parser.local:
            if anchor:
                assert anchor in html[ref].ids, (ref,anchor)
    put('revision.txt', 'research/me-hardware\n'+ver+'\nME-41 '+pin+'\n'+notice+'\n')
    put('SHA256SUMS.txt',''.join(sha256(files[n]).hexdigest()+'  '+n+'\n' for n in sorted(files)))
    for n, data in files.items():
        p = dst/n
        p.parent.mkdir(parents=True, exist_ok=True)
        assert not p.is_symlink() and p.resolve().is_relative_to(dst.resolve())
        p.write_bytes(data)
    with ZipFile(archive,'w') as z:
        for n in sorted(files):
            z.writestr(ZipInfo(n),files[n],compress_type=ZIP_DEFLATED,compresslevel=9)
    with ZipFile(archive) as z:
        assert not z.testzip() and set(z.namelist()) == set(files)
        for n in files:
            assert z.read(n) == (dst/n).read_bytes()
    print('HTML',len(html),'local links',sum(len(p.local) for p in html.values()),
          'files',len(files),'ZIP',archive.stat().st_size,'SHA-256',digest(archive))


if __name__ == '__main__':
    if not __debug__:
        raise SystemExit('Assertions required')
    assert subprocess.check_output(['git','branch','--show-current'],cwd=root,text=True).strip() == 'research/me-hardware'
    evidence()
    homepage()
    package()
