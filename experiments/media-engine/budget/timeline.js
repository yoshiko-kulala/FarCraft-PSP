const move=document.querySelector('#step')
const fmt=n=>(n/1000).toFixed(3)
const phases=['ロジック','描画準備','可視判定','リスト','次回準備・追加負荷','GE待ち','HUD','VBlank','交換']
const palette=['#9da6ff','#ffac79','#efe994','#70bcff','#65edcd','#55778f','#c5a5e7','#304454','#a1bccb']
document.querySelector('#keys').innerHTML=phases.map((k,i)=>`<span><i style="background:${palette[i]}"></i>${k}</span>`).join('')
const show=()=>{
  const n=Number(move.value), scope=document.querySelector('#scope').value
  const entries=Object.entries(rails).filter(([name])=>groups[scope].includes(name))
  const limit=Math.max(34000,...entries.map(([name,r])=>r[n][9]))
  document.querySelector('#pos').textContent=String(n).padStart(3,'0')
  document.querySelector('#lanes').innerHTML=entries.map(([name,r])=>{
    const a=r[n]
    const blocks=phases.map((k,i)=>`<span title="${k} ${fmt(a[i])} ms" style="width:${100*a[i]/limit}%;background:${palette[i]}"></span>`).join('')
    return `<div class="lane"><strong style="color:${a[9]>17000?'#ff9098':'#65edcd'}">${fmt(a[9])} ms</strong>${labels[name]}<div class="track" style="--cut:${100*16683/limit}%">${blocks}</div>
       <small>準備 ${fmt(a[1])}（反映 ${fmt(a[10])}${name=='base'?'':'、境界 '+fmt(a[11])}）　GE待ち ${fmt(a[5])}　VBlank前 ${fmt(a[12])}　VBlank待ち ${fmt(a[7])} ms　ME 発行 ${a[13]} ／ 回収 ${a[14]}　${a[15]} tris</small></div>`
  }).join('')
  document.querySelector('#scale').textContent='左端 0 ms　右端 '+fmt(limit)+' ms　白線 16.683 ms'
}
move.oninput=show
document.querySelector('#scope').onchange=show
document.querySelectorAll('button[data-i]').forEach(b=>b.onclick=()=>{move.value=b.dataset.i;show()})
show()
