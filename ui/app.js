'use strict';
const $ = s => document.querySelector(s);
const $$ = s => Array.from(document.querySelectorAll(s));
const paths = {
  analysis:'M10 3a9 9 0 1 0 11 11H10z M14 2v8h8a9 9 0 0 0-8-8Z',
  clean:'m15 10 6-7m-6 7-2-2-7 6a9 9 0 0 1-4 2c4 5 10 6 16 4l1-6-4-4Zm-6 2 9 7m-9 1 2-2M5 3v5M2.5 5.5h5',
  programs:'M4 3h5a1 1 0 0 1 1 1v5a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V4zM15 3h5l1 1v5l-1 1h-5l-1-1V4zM4 14h5l1 1v5l-1 1H4l-1-1v-5zM15 14h5l1 1v5l-1 1h-5l-1-1v-5z',
  menu:'M9 19H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v5M7 7h10M7 11h2m4 1 9 3-4 2-2 5z',
  settings:'m9 3 1-1h4l1 3 2 1 3-.5 2 4-2 2v2l2 2-2.5 4-3-.6-1.6 1-1 2.5H10l-1-2.5-2-1-2.6.6-2.3-4 2-2v-2l-2-2 2.3-4L7 6l2-1zM15.5 12a3.5 3.5 0 1 1-7 0 3.5 3.5 0 0 1 7 0Z',
  drive:'m3 13 3-8h12l3 8M3 13h18v6H3z M16 16h.1 M18.5 16h.1',
  folder:'M3 7V5a1 1 0 0 1 1-1h6l2 3h8a1 1 0 0 1 1 1v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM3 10h18',
  open:'M3 18V5h7l3 3h7v3M3 19l3-8h16l-3 8H3Z',
  file:'M6 3h8l5 5v13H5V3h1zm7 0v6h6M9 13h6m-6 4h5',
  scan:'M8 3H4L3 4v4m13-5h4l1 1v4M3 16v4l1 1h4m8 0h4l1-1v-4M2 12h20',
  refresh:'M20 6v5h-5m5 0a8 8 0 1 0-1.5 6',
  check:'m5 12 4 4L19 6',
  done:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0ZM7.5 12l3 3 6-6',
  search:'M18 10.5A7.5 7.5 0 1 1 3 10.5a7.5 7.5 0 0 1 15 0Zm-2 5.5 5 5',
  down:'m6 9 6 6 6-6',right:'m9 6 6 6-6 6',back:'M20 12H4m7-7-7 7 7 7',
  arrow:'M12 4v16m6-6-6 6-6-6',more:'M5 12h.2M12 12h.2M19 12h.2',
  x:'m6 6 12 12M6 18 18 6',stop:'M6 6h12v12H6z',
  info:'M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0ZM12 11v5m0-9v.4',
  trash:'M3 6h18M9 6V3h6v3m-10 0 1 15h12l1-15m-9 4v7m4-7v7',
  clock:'M12 7v5l3 2m7-2a10 10 0 1 1-20 0 10 10 0 1 1 20 0Z',
  external:'M13 4h7v7m0-7L10 14m-1-9H4v15h15v-5',
  tree:'M3 3h5v5H3zM15 8h6v5h-6zM15 16h6v5h-6zM5 8v11h10M5 11h10',
  filter:'M3 7h4m4 0h10M3 17h10m4 0h4M11 7a2 2 0 1 1-4 0 2 2 0 1 1 4 0zm6 10a2 2 0 1 1-4 0 2 2 0 1 1 4 0z',
  maximize:'M9 4H4v5m11-5h5v5M4 15v5h5m6 0h5v-5',
  shrink:'M4 9h5V4m6 0v5h5M4 15h5v5m6 0v-5h5',
  alert:'M12 3 2 21h20L12 3Zm0 6v5m0 3v.2',
  copy:'M9 9h12v12H9zM15 6V3H3v12h3',
};
function icon(key, size=18) {
  return `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-linecap="round" stroke-linejoin="round" stroke-width="${key==='more'?3.4:1.75}" aria-hidden="true"><path d="${paths[key]}"/></svg>`;
}
const esc = value => String(value??'').replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const text = s => `<span class="ellipsis" title="${esc(s)}">${esc(s)}</span>`;
const num = n=>Number(n).toLocaleString(locale);
const decimal = n=>n.toLocaleString(locale,{maximumFractionDigits:1});
function bytes(n) {
  const i=n>0?Math.min(5,Math.floor(Math.log(n)/Math.log(1024))):0;
  return decimal(n/1024**i)+'\u00a0'+(language==='ru'?['Б','КБ','МБ','ГБ','ТБ','ПБ']:['B','KB','MB','GB','TB','PB'])[i];
}
const pct = n => (n>0 && n<0.1?'<'+decimal(0.1):decimal(n))+'%';
const date = n => n? new Date(n*1000).toLocaleDateString(locale):'—';
let titles, types, categories, states, reasons;
const colors=['#4ce2b2','#8e8aff','#53a9ff','#ffb76a','#f07fa9','#46cadd','#b797ee','#6d798c'];
function setLabels() {
  titles={analysis:tr('analysis'),clean:tr('cleanup')};
  if(windows())setWindowsLabels();
  types={apps:tr(windows()?'programs':'apps'),video:tr('video'),archives:tr('archives'),
    images:tr('images'),documents:tr('documents'),audio:tr('audio'),other:tr('other')};
  categories={
    clean:['clean',tr('temporary'),tr(windows()?'tempWindows':'tempUnix')],
    large:['file',tr('large'),tr('largeHelp')],
    old:['clock',tr('old'),tr('oldHelp')]
  };
  reasons={cache:tr(windows()?'browserCache':'appCache'),temp:tr('temporaryFile'),large:tr('over100'),old:tr('overYear')};
  manager=windows()?tr('explorer'):platform==='macos'?'Finder':tr('fileManager');
  $('nav').setAttribute('aria-label',tr('sections'));
  $('.disk-label span').textContent=tr('disks');
  const reload=$('.disk-label button');
  reload.title=tr('refreshDrives');
  reload.setAttribute('aria-label',reload.title);
  $('.settings').title=tr('settings');
}
const pending=new Map();
let seq=0;
function call(cmd,args={}) {
  return new Promise((resolve,reject)=>{
    const id=++seq;
    const body=JSON.stringify({seq:id,cmd,args:{...args,lang:language}});
    // Match the native UTF-8 limit. Reject locally instead of leaving a job pending.
    if(body.length>65536 && new TextEncoder().encode(body).length>262144) {
      reject(new Error(tr('requestTooLong')));return;
    }
    pending.set(id,{resolve,reject});
    try {window.ipc.postMessage(body)}
    catch(error){pending.delete(id);reject(error)}
  });
}
window.receive=(seq,value,error)=>{
  const p=pending.get(seq);
  pending.delete(seq);
  if(p) error?p.reject(new Error(error)):p.resolve(value);
};
let toastTimer;
function notify(msg,error=false) {
  const el=$('#toast');
  el.className=error?'error':'';
  el.innerHTML=icon(error?'alert':'done')+`<span>${esc(msg)}</span>`+ib('dismiss','x',tr('close'));
  el.hidden=false;
  clearTimeout(toastTimer);
  toastTimer=setTimeout(()=>el.hidden=true,error?9500:5200);
}
function fail(e) { notify(e.message||String(e),true); }
window.addEventListener('unhandledrejection',e=>fail(e.reason));
const ib=(act,key,label,extra='')=>`<button class="icon" data-act="${act}" aria-label="${label}" title="${label}" ${extra}>${icon(key)}</button>`;
const btn=(act,key,label,style='',attrs='')=>`<button class="btn ${style}" data-act="${act}" ${attrs}>${icon(key)}<span>${label}</span></button>`;

let platform='',home='',manager='',commandKey='';
let drives=[], settings={}, version='', root='', generation=0, stats=null, elapsed=0;
let page='analysis', scanning=false, cancelled=false, busy=false, began=0, progress={};
let current=0, folder=null, mode='all', query='', category='clean', results=null;
let queuedPath=null,updatedAt='';
let view=0, serial=0, loadMore=false, zoom=false;
let entries=new Map(), expanded=new Map(), selected=new Map(), systemRows=null;
let sysFilter='all', sysSort='size', debounce;
const windows=()=>platform==='windows';
function driveFor(path){
  if(windows())return drives.find(d=>path.toLowerCase().startsWith(d.path.toLowerCase()));
  return drives.filter(d=>path===d.path||path.startsWith(d.path==='/'?'/':d.path+'/')).sort((a,b)=>b.path.length-a.path.length)[0];
}
function driveName(d){
  return windows()?`${d.label||tr('localDisk')} (${d.path.slice(0,2)})`:(d.label||d.path);
}
const rootName=()=>windows()&&root.length===3?root.slice(0,2):(root.split(windows()?'\\':'/').filter(Boolean).at(-1)||root);
function navButton(key,label){
  return `<button title="${label}" aria-label="${label}" data-act="page" data-key="${key}" ${page===key?'aria-current="page"':''}>${icon(key,20)}<span>${label}</span></button>`;
}
function renderSide() {
  $('nav').innerHTML=Object.entries(titles).map(([k,label])=>navButton(k,label)).join('')+
    (home?`<button data-act="home" class="home ${root===home?'on':''}" title="${tr('home')}" aria-label="${tr('home')}">${icon('folder',20)}<span>${tr('home')}</span></button>`:'');
  $('.disk-label button').innerHTML=icon('refresh',16);
  $('#drives').innerHTML=drives.map((d,i)=>`<button class="disk ${root!==home&&driveFor(root)===d?'active':''}" data-act="disk" data-index="${i}" title="${esc(driveName(d))} · ${tr('free')} ${bytes(d.free)}" ${scanning&&d.path===root?'disabled':''}>
      <strong>${icon('drive',18)}<span class="ellipsis">${windows()?tr('drive')+' '+esc(d.path.slice(0,2)):esc(driveName(d))}</span><b>${windows()?esc(d.path.slice(0,2)):esc(d.path==='/'?'/':driveName(d).slice(0,3))}</b></strong>
      <span class="track"><i style="width:${100*(1-d.free/d.total)}%"></i></span>
      <small>${tr('free')} ${bytes(d.free)}</small></button>`).join('');
  $('.settings').innerHTML=icon('settings',20)+`<span>${tr('settings')}</span>`;
}
function renderHeader() {
  let status='',actions='';
  if (page==='analysis'||page==='clean') {
    status=scanning?`<span class="spinner"></span> ${tr('scanning')}`:
      stats?`${icon('done',16)} ${updatedAt?tr('updated',updatedAt.toLocaleTimeString(locale)):tr('scanned',decimal(elapsed/1000))} <em></em> ${quantity(stats.files,'files')} ${stats.skipped?`<button class="skipped" data-act="stats">${tr('skipped')} ${num(stats.skipped)}</button>`:''}`:
      cancelled?tr('scanStopped'):tr('pickFirst');
    actions=btn('pick','open',tr('choose'))+
      (scanning?btn('cancel','stop',tr('stop'),'primary'):btn('scan','scan',tr('scan'),'primary',!root?'disabled':''));
  }else{
    ({status,actions}=systemHeader());
  }
  $('header').innerHTML=`<div><h1>${titles[page]}</h1><div class="status">${status}</div></div><div class="actions">${actions}</div>`;
}
async function render(keepSelection=false) {
  view++; serial++; loadMore=false;
  clearTimeout(debounce);
  closePopups();
  renderSide(); renderHeader();
  if (page==='programs'||page==='menu') return renderSystem(keepSelection);
  if (!stats) {renderStart();return}
  if(page==='clean') return renderClean()
  $('#page').innerHTML=summary()+`<section class="layout"><div class="panel browser">
      <div class="toolbar"><div id="crumbs"></div><button class="refresh-folder" title="${tr('refreshFolder')} (F5)" aria-label="${tr('refreshFolder')}" data-act="refreshFolder">${icon('refresh')}<span>${tr('refresh')}</span></button>${searchBox(tr('searchFiles')) }${ib('filter','filter',tr('filters'))}</div>
      <div class="tree-head cells"><span>${tr('name')}</span><span>${tr('size')} ${icon('arrow',14)}</span><span>${tr('share')}</span><span class="file-count">${tr('files')}</span></div>
      <div id="list"></div><div id="selection"></div>
    </div><div class="panel map"></div></section>`;
  renderChart();
  await updateList();
}
function renderStart() {
  const d=driveFor(root);
  $('#page').innerHTML=`<section class="panel start"><div class="radar ${scanning?'active':''}"><div>${icon(scanning?'scan':'drive',48)}</div></div>
    <h2>${esc(root===d?.path?driveName(d):root||tr('noDrives'))}</h2>
    <div id="progress"></div>${scanning?'<div id="preview"></div>':''}</section>`;
  updateProgress();
}
function updateProgress() {
  if(!$('#progress'))return;
  if(scanning){
    if(!$('#progress p'))$('#progress').innerHTML='<p></p><div class="sweep"></div><small></small>';
    $('#progress p').textContent=`${tr('processed',bytes(progress.bytes||0))} · ${quantity(progress.files||0,'files')} · ${quantity(progress.dirs||0,'folders')}`;
    $('#progress small').textContent=`${tr('seconds',decimal((Date.now()-began)/1000))} · ${tr('skipped')} ${num(progress.skipped||0)}`;
    const top=progress.top||[];
    $('#preview').innerHTML=top.length?`<small>${tr('estimates')}</small>`+top.map(([name,size],i)=>`<div>${text(name)}<div class="track"><i style="width:${100*size/top[0][1]}%;--color:${colors[i]}"></i></div><b>${bytes(size)}</b></div>`).join(''):'';
    return;
  }
  $('#progress').innerHTML=
    `<p>${tr('startHint')}</p>${root?btn('scan','scan',tr('start'),'primary'):btn('pick','folder',tr('choose'),'primary')}`;
}
async function scan(path) {
  if(!path||busy)return;
  if(scanning){
    queuedPath=path;
    await call('cancel');
    return;
  }
  if ((selected.size||cleanList?.summary?.count) && !await ask(tr('newScan'),tr('clearWarning'),tr('continue')))return;
  closeCleanup();
  root=path; scanning=true; cancelled=false; stats=null;progress={};began=Date.now();updatedAt='';
  selected.clear(); resetBrowse();
  render();
  const timer=setInterval(async()=>{
    const p=await call('progress');
    if(p&&scanning){progress=p;updateProgress()}
  },180);
  try{
    const r=await call('scan',{path});
    if(!r){cancelled=true;return}
    ({stats,generation,ms:elapsed}=r);
    folder=await call('list',{generation,parent:0,chart:true});
    drives=await call('drives');
  }catch(e){stats=null;fail(e)}
  finally{
    clearInterval(timer);scanning=false;
    if(queuedPath){const next=queuedPath;queuedPath=null;await scan(next)}
    else if(page==='analysis'||page==='clean')render();else renderSide();
  }
}
function resetBrowse() {
  current=0; folder=results=null; mode='all'; query=''; zoom=false;
  entries.clear(); expanded.clear(); category='clean';
}
function summary() {
  const d=driveFor(root),whole=root===d?.path;
  const total=whole?d.total:stats.bytes;
  const used=whole?d.total-d.free:stats.bytes;
  const parts=Object.keys(types).map(key=>stats.types.find(t=>t.key===key)).filter(t=>t&&t.size>0);
  const title=whole?driveName(d):root;
  const groups=parts.map(t=>({...t,color:colors[Object.keys(types).indexOf(t.key)]}));
  return `<section class="panel summary">
    <div class="summary-top"><div class="volume">${icon(whole?'drive':'folder',23)}<h2 class="ellipsis" title="${esc(title)}">${esc(title)}</h2>${d?.fs&&whole?`<small>${esc(d.fs)}</small>`:''}</div>
    <div class="capacity">${whole?`<strong>${bytes(used)}</strong> ${tr('of')} ${bytes(total)} <em></em> ${tr('free')} ${bytes(d.free)}`:`<strong>${bytes(used)}</strong><em></em> ${quantity(stats.dirs,'folders')}`}${ib('stats','info',tr('stats'))}</div></div>
    <div class="distribution" title="${tr('distribution')}">
      ${groups.map(t=>`<button data-act="type" data-key="${t.key}" title="${types[t.key]} · ${bytes(t.size)}" style="--color:${t.color};flex-grow:${t.size/stats.bytes*used}"></button>`).join('')}
      ${whole?`<i style="flex-grow:${d.free}" title="${tr('free')} ${bytes(d.free)}"></i>`:''}
    </div>
    <div class="legend">${groups.map(t=>`<button class="key" data-act="type" data-key="${t.key}" title="${types[t.key]} · ${bytes(t.size)}"><i style="--color:${t.color}"></i>${types[t.key]} <span>${bytes(t.size)}</span></button>`).join('')}</div>
    </section>`;
}

function searchBox(placeholder) {
  return `<label class="search">${icon('search',17)}<input type="search" autocomplete="off" spellcheck="false" maxlength="512" placeholder="${placeholder}" aria-label="${placeholder}" value="${esc(query)}"><kbd>${commandKey} F</kbd></label>`;
}
const isSearch=()=>!!query.trim()||mode!=='all';
function crumbs() {
  const box=$('#crumbs');
  if(!box)return;
  const parents=folder.ancestors;
  const last=parents[parents.length-1];
  box.innerHTML=isSearch()?ib('reset','back',tr('backToFolders'))+text((types[mode]||categories[mode]?.[1]||tr('search'))+(results?' · '+num(results.total):'')):
    `${last.id?ib('back','back',tr('up')):icon('tree',20)}
       ${last.id?`<button data-act="enter" data-id="0">${esc(rootName())}</button>${icon('right',14)}`:''}
       ${parents.length>2?`<button data-act="ancestors" title="${tr('folderPath')}">…</button>${icon('right',14)}`:''}
       ${text(last.id?last.name:tr('tree',rootName()))}`;
  $('.toolbar [data-act="filter"]')?.classList.toggle('on',mode!=='all');
}
async function enter(id) {
  const ticket=++serial;
  const next=await call('list',{generation,parent:id,chart:true});
  if(ticket!==serial||!next.ancestors.length)return;
  current=id; folder=next; expanded.clear(); mode='all'; query=''; results=null;
  page='analysis';render();
}
async function updateList() {
  if(page==='clean')return loadCleanup();
  const ticket=++serial;
  loadMore=false; results=null;
  crumbs();
  if(isSearch()) {
    const data=await call('search',{generation,mode,query});
    if(ticket!==serial)return;
    results=data; crumbs();
  }
  drawRows(true);
}
async function expand(id) {
  const ticket=serial;
  if(expanded.has(id)) expanded.delete(id);
  else {
    expanded.set(id,null);
    drawRows();
    const res=await call('list',{generation,parent:id});
    if(ticket!==serial||!expanded.has(id))return;
    expanded.set(id,res);
  }
  drawRows();
}
async function moreRows(parent) {
  if(loadMore)return;
  const ticket=serial;
  const list=isSearch()?results:parent===current?folder:expanded.get(parent);
  if(!list)return;
  const args={generation,parent,offset:list.items.length};
  loadMore=true;
  try {
    const data=isSearch()?await call('search',{...args,mode,query}):await call('list',args);
    if(ticket!==serial)return;
    list.items.push(...data.items); drawRows();
  }finally{loadMore=false}
}
const folderIcon=open=>`<svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path opacity=".74" d="M1.5 6q0-2 2-2H9l2.5 2.5h9q2 0 2 2V18h-21Z"/><path d="${open?'M1.5 18 4 9.5h20L21 19q-.4 1-2 1H3z':'M1.5 9h21v9q0 2-2 2h-17q-2 0-2-2Z'}"/></svg>`;
function checkbox(item,checked=selected.has(item.id)) {
  if(item.blocked)return `<input type="checkbox" disabled aria-label="${tr('protected')}" title="${tr('protectedHint')}">`;
  return `<input type="checkbox" data-id="${item.id}" aria-label="${tr('select',esc(item.name))}" ${checked?'checked':''}>`;
}
function drawRows(reset=false) {
  const box=$('#list');
  if(!box)return;
  const pos=reset?0:box.scrollTop;
  entries.clear();
  const search=isSearch();
  const total=folder.ancestors.at(-1).size;
  const rows=(data,parent,depth=0,baseColor)=>{
    if(!data)return `<div class="indent">${tr('loading')}</div>`;
    if(!data.items.length)return depth?`<div class="indent">${tr('emptyFolder')}</div>`:empty(search?tr('noResults'):tr('emptyFolder'));
    let html=data.items.map((row,i)=>{
      const {id,name,size,dir,path,files}=row;
      entries.set(id,row);
      const color=baseColor||colors[Math.min(i,colors.length-1)];
      const pc=100*size/((search?stats.bytes:total)||1);
      const opened=!search&&expanded.has(id);
      const expandBtn=!search&&dir?ib('expand','right',opened?tr('collapse'):tr('expand'),`aria-expanded="${opened}"`):'<span class="spacer"></span>';
      const label=`<button class="filename" data-act="${dir?'enter':'details'}" title="${esc(path)}">${dir?folderIcon(opened):icon('file',19)}
        <span><b>${esc(name)}</b>${search?`<small>${esc(path)}</small>`:''}</span></button>`;
      const amount=`<span class="amount">${bytes(size)}</span>`;
      const body=`<div class="treecell">${checkbox(row)}${expandBtn}${label}</div>${amount}
        <span class="percent"><span class="track"><i style="width:${pc}%"></i></span>${pct(pc)}</span><span class="file-count">${dir?num(files):'—'}</span>`;
      return `<div class="row cells ${selected.has(id)?'chosen':''}" data-id="${id}" style="--indent:${Math.min(depth,6)};--color:${color}">${body}${ib('item','more',tr('actions'))}</div>`+
        (opened?`<div class="children">${rows(expanded.get(id),id,depth+1,color)}</div>`:'');
    }).join('');
    if(data.items.length<data.total)html+=`<button class="more" data-act="more" data-id="${parent}">${tr('more')} · ${num(data.total-data.items.length)}</button>`;
    return html;
  };
  box.innerHTML=rows(search?results:folder,current);
  box.scrollTop=pos;
  updateSelection();
}
function updateSelection() {
  const bar=$('#selection');
  if(!bar)return;
  bar.hidden=!selected.size;
  if(!selected.size)return;
  const sum=Array.from(selected.values()).reduce((a,b)=>a+b.size,0);
  bar.innerHTML=`${ib('resetSelection','x',tr('clear'))}<span>${tr('selected',num(selected.size))} · ${bytes(sum)}</span>
    ${btn('review','trash',tr('cleanSelection'),'primary')}`;
}
/* CLEANUP */
function empty(message) {return `<div class="empty">${icon('search',25)}${esc(message)}</div>`}
/* SYSTEM */
// Three concentric rings correspond to actual subdirectories and files.
// The unexpanded tail is grouped to keep hit targets and drawing time bounded.
function renderChart() {
  const box=$('.map');
  if(!box||!folder)return;
  const parent=folder.ancestors.at(-1), total=parent.size;
  const tau=Math.PI*2;
  const point=(r,a)=>[160+Math.sin(a)*r,160-Math.cos(a)*r].map(n=>n.toFixed(3)).join(' ');
  function arc(r,R,a,b) {
    const gap=Math.min((b-a)*0.16,1.35/((r+R)/2));
    a+=gap;b-=gap;
    const large=b-a>Math.PI?1:0;
    return `M${point(r,a)} L${point(R,a)} A${R} ${R} 0 ${large} 1 ${point(R,b)} L${point(r,b)} A${r} ${r} 0 ${large} 0 ${point(r,a)}Z`;
  }
  let paths='';
  function draw(rows,depth,from,end,size,group) {
    let a=from;
    const radii=[[70,99],[102,127],[130,153]];
    if(!size||depth===3)return;
    const [r,R]=radii[depth];
    for(const [i,t] of rows.entries()) {
      const b=Math.min(end,a+(end-from)*t.size/size);
      if(b-a<.014)break;
      const ix=depth?group:i;
      const col=colors[Math.min(ix,colors.length-1)];
      const opacity=depth===0?1:depth===1?[.85,.68,.94][i%3]:[.67,.51,.82,.59][i%4];
      const hint=`${t.name}\n${bytes(t.size)} · ${pct(100*t.size/total)}`;
      paths+=`<path d="${arc(r,R,a,b)}" fill="${col}" fill-opacity="${opacity}" data-tip="${esc(hint)}" data-group="${ix}" data-act="${t.dir?'enter':'reveal'}" data-id="${t.id}"/>`;
      if(t.dir&&t.children.length)draw(t.children,depth+1,a,b,t.size,ix);
      a=b;
    }
    if(end-a>.01) {
      const remaining=size*(end-a)/(end-from);
      const col=depth?colors[Math.min(group,colors.length-1)]:'#69758b';
      paths+=`<path d="${arc(r,R,a,end)}" fill="${col}" fill-opacity="0.4" data-tip="${tr('others')} · ${bytes(remaining)}"/>`;
    }
  }
  draw(folder.branches,0,0,tau,total,0);
  const title=parent.id?parent.name:rootName();
  box.classList.toggle('zoom',zoom);
  box.innerHTML=`<div class="map-head"><h2>${tr('map')}</h2>${ib('chartInfo','info',tr('mapGuide'))}${ib('zoom',zoom?'shrink':'maximize',zoom?tr('shrink'):tr('zoom'))}</div>
    <div class="chart-body"><div class="pie">
      <svg viewBox="0 0 320 320" role="img" aria-label="${tr('spaceByFolder')}">
      ${[[84.5,29],[114.5,25],[141.5,23]].map(([r,width])=>`<circle cx="160" cy="160" r="${r}" fill="none" stroke="#262c36" stroke-width="${width}"/>`).join('')}
      ${paths}</svg>
      <button class="center" data-act="${current?'back':'stats'}" title="${current?tr('up'):tr('stats')}">
      ${icon(current?'back':driveFor(root)?.path===root?'drive':'folder',20)}${text(title)}<strong>${bytes(total)}</strong></button>
    </div>
    <div class="chart-legend">${folder.branches.slice(0,zoom?9:5).map((t,i)=>`<button data-act="${t.dir?'enter':'reveal'}" data-id="${t.id}" data-group="${i}" class="key"><i style="--color:${colors[Math.min(i,colors.length-1)]}"></i>${text(t.name)}<b>${bytes(t.size)}</b></button>`).join('')}</div>
    </div>
    <button class="recommend" data-act="page" data-key="clean">${icon('clean',20)}<span>${tr('cleanup')}</span><strong>${bytes(stats.cleanBytes)}</strong>${icon('right',17)}</button>`;
}
function closePopups(){
  $('#menu').hidden=true;$('#tip').hidden=true;
}
function popup(target,html,x,y) {
  const menu=$('#menu');
  menu.innerHTML=html;menu.hidden=false;
  const rect=target.getBoundingClientRect();
  const left=x??rect.right-menu.offsetWidth;
  menu.style.left=Math.max(8,Math.min(innerWidth-menu.offsetWidth-8,left))+'px';
  const top=y??rect.bottom+6;
  menu.style.top=Math.max(8,top+menu.offsetHeight+8>innerHeight?(y??rect.top)-menu.offsetHeight-6:top)+'px';
  menu.querySelector('button')?.focus({preventScroll:true});
}
function itemMenu(el,row,x,y){
  popup(el,`<div data-id="${row.id}">${row.dir?btn('enter','open',tr('openFolder'))+btn('refreshFolder','refresh',tr('refreshFolder')):''}${btn('reveal','external',tr('reveal',manager))}${btn('details','info',tr('details'))}${row.blocked?'':btn('trash','trash',tr('trash'))+btn('permanentOne','alert',tr('permanent'),'red')}</div>`,x,y);
}
function modal(title,body,actions='') {
  const dialog=$('dialog');
  dialog.innerHTML=`<div class="modal-head"><h2>${esc(title)}</h2>${ib('close','x',tr('close'))}</div><article>${body}</article>${actions?`<div class="actions">${actions}</div>`:''}`;
  if(!dialog.open)dialog.showModal();
}
function ask(title,body,label,danger=false) {
  return new Promise(resolve=>{
    const d=$('dialog');
    modal(title,`<p class="question">${esc(body)}</p>`,btn('close','x',tr('cancel'))+btn('agree',danger?'trash':'check',label,danger?'danger':'primary'));
    d.returnValue='';
    // A close event from the previous details dialog can still be queued.
    d.addEventListener('close',function onClose(){
      if(d.open)return;
      d.removeEventListener('close',onClose);
      resolve(d.returnValue==='ok');
    });
  });
}
function details(pairs) {
  return `<dl>${pairs.map(([label,val])=>`<dt>${label}</dt><dd>${esc(val||'—')}</dd>`).join('')}</dl>`;
}
function showStats() {
  modal(tr('statsTitle'),details([[tr('path'),root],[tr('filesSize'),bytes(stats.bytes)],[tr('files'),num(stats.files)],[tr('folders'),num(stats.dirs)],[tr('skipped'),num(stats.skipped)],[tr('time'),tr('ms',num(elapsed))]])+
    `<p>${tr('statsNote')}</p><p>${tr('mapNote')}</p>`);
}
function showSettings() {
  const toggle=(key,name)=>`<label class="toggle">${name}<input type="checkbox" data-setting="${key}" ${settings[key]?'checked':''}></label>`;
  const options={system:tr('systemLanguage'),en:'English',ru:'Русский'};
  const choice=settings.language||'system';
  const selector=`<label class="toggle language">${tr('language')}
    <span class="select"><select data-setting="language">
      ${Object.entries(options).map(([key,title])=>`<option value="${key}" ${key===choice?'selected':''}>${title}</option>`).join('')}
    </select>${icon('down',16)}</span></label>`;
  modal(tr('settings'),selector+toggle('auto',tr(home?'scanHome':'scanDrive'))+toggle('motion',tr('motion'))+
    `<p>${tr('settingsHelp',commandKey)}</p><p>Space Cleaner · ${esc(version)}</p>`);
}

async function changeLanguage(selector) {
  const choice=selector.value;
  selector.disabled=true;
  try {
    await call('save',{...settings,language:choice});
  } catch(error) {
    selector.value=settings.language||'system';
    selector.disabled=false;
    fail(error);
    return;
  }
  settings.language=choice;
  useLanguage(choice);
  setLabels();
  $('#toast').hidden=true;
  if(selector.isConnected && $('dialog').open){
    showSettings();
    $('[data-setting=language]').focus();
  }
  const oldScroll=$('#list, #sys-list')?.scrollTop;
  const ticket=view+1;
  await render(true);
  if(view===ticket && oldScroll && $('#list, #sys-list'))$('#list, #sys-list').scrollTop=oldScroll;
  // System volume labels are generated by the host. Refresh them without rescanning.
  const next=await call('drives');
  if(settings.language===choice){drives=next;renderSide();if($('#progress'))renderStart()}
}
let reviewItems=[],reviewPermanent=false,reviewGeneration=0,reviewBatch=null;
function review(list=[...selected.values()],permanent=false,snapshot=generation,batch=null){
  if(!list.length){$('dialog').close();return}
  reviewGeneration=snapshot;
  reviewBatch=batch;
  reviewItems=list;
  reviewPermanent=permanent;
  const folders=list.some(r=>r.dir), count=batch?.count??list.length;
  const total=batch?.summary.size??list.reduce((a,r)=>a+r.size,0);
  const limit=driveFor(root)?.binLimit;
  const oversized=limit!=null&&(batch?batch.largest>limit:list.some(r=>r.size>limit));
  const unsupported=limit===0||oversized;
  const incomplete=list.some(r=>r.skipped>0);
  const large=total>=1024**3;
  const label=permanent?tr('permanent'):tr('trash');
  let note;
  if(permanent){
    note=incomplete?tr('partialFolder'):
      tr('permanentNote')+(folders?' '+tr('verifyFolder'):'');
  }else if(limit===0)note=tr('trashOff');
  else if(oversized)note=tr('overLimit',bytes(limit));
  else if(limit&&total>limit)note=tr('sumLimit',bytes(limit));
  else if(large&&windows()&&limit==null)note=tr('unknownLimit');
  else note=tr('emptyTrash')+(limit?' '+tr('limit',bytes(limit)):'');
  if(folders&&!permanent)note+=' '+tr('moveEntire');
  const modes=`<div class="remove-modes"><button data-act="binMode" aria-pressed="${!permanent}">${icon('trash')}${tr('trash')}</button><button data-act="directMode" aria-pressed="${permanent}">${icon('alert')}${tr('forever')}</button></div>`;
  const rows=list.map(r=>{
    // Keep the extension visible even when the path spans multiple screens.
    // The full unmodified path below remains selectable.
    const chars=Array.from(r.name);
    const label=chars.length>48?chars.slice(0,22).join('')+'…'+chars.slice(-24).join(''):r.name;
    return `<div data-id="${r.id}"><strong>${esc(label)}</strong><b class="${!permanent&&limit!=null&&r.size>limit?'red':''}">${bytes(r.size)}</b>${ib('unselect','x',tr('unselect'))}<span>${esc(r.path)}</span></div>`;
  }).join('');
  const blocked=permanent?incomplete:unsupported;
  const range=batch&&count>list.length?`<div class="review-pages">
    ${ib('reviewPrev','back',tr('previous'),batch.offset?'':'disabled')}
    <span>${num(batch.offset+1)}–${num(batch.offset+list.length)} ${tr('of')} ${num(count)}</span>
    ${ib('reviewNext','right',tr('next'),batch.offset+list.length<count?'':'disabled')}</div>`:'';
  const scope=batch?`<div class="review-scope">${categories[batch.mode][1]} · ${quantity(count,'files')}${query.trim()?' · «'+esc(query)+'»':''}</div>`:`<small>${tr('itemsSelected')} · ${num(count)}</small>`;
  modal(`${tr('cleanup')} · ${bytes(total)}`,modes+`<p class="notice ${permanent||blocked?'warn':''}">${esc(note)}</p>${scope}${range}<div class="review">${rows}</div>`,
    btn('close','x',tr('cancel'))+btn('commit',permanent?'alert':'trash',label,permanent?'danger':'primary',blocked?'disabled':''));
}


async function applyUpdate(data){
  const cleanPaths=page==='clean'&&treeMode()?cleanupPaths():null;
  closeCleanup();
  const scroll=$('#list')?.scrollTop||0;
  const reopened=new Set(page==='analysis'?[...expanded.keys()].map(id=>entries.get(id)?.path).filter(Boolean):[]);
  ++serial;
  generation=data.generation; stats=data.stats; current=data.current;
  updatedAt=new Date();
  selected.clear(); expanded.clear(); entries.clear();results=null;
  try {
    folder=await call('list',{generation,parent:current,chart:true});
  } catch(error) {
    // Never leave old rows actionable with the new generation.
    stats=null;resetBrowse();await render();throw error;
  }
  // IDs change when the index is compacted. Restore visible expansions by path.
  const queue=[folder];
  try {
    while(queue.length&&reopened.size){
      const listing=queue.shift();
      for(const row of listing.items){
        if(row.dir&&reopened.delete(row.path)){
          const children=await call('list',{generation,parent:row.id});
          expanded.set(row.id,children);queue.push(children);
        }
      }
    }
    drives=await call('drives');
  } finally {
    await render();
    if(cleanPaths?.size&&cleanList?.root){
      await restoreCleanup(cleanList,cleanPaths);
      drawCleanup();
    }
    if($('#list'))$('#list').scrollTop=scroll;
  }
}
function job(status,cancellable=false){
  $('#page').inert=true;
  const box=$('#job');
  box.hidden=false;
  box.innerHTML=`<span class="spinner"></span><span role="status">${esc(status)}</span>${cancellable?ib('stopRefresh','stop',tr('stopRefresh')):''}`;
}
function finishJob(timer){
  clearInterval(timer);$('#job').hidden=true;busy=false;
  $('#page').inert=false;
  document.body.classList.remove('working');
}
async function refreshFolder(id=current){
  if(busy||scanning||!stats)return;
  if(selected.size&&!await ask(tr('refreshConfirm'),tr('clearWarning'),tr('refresh')))return;
  busy=true;
  document.body.classList.add('working');
  const label=id===current?folder.ancestors.at(-1).name:entries.get(id)?.name;
  job(tr('refreshing',label),true);
  const progress=$('#job [role=status]');
  let polling=false;
  const timer=setInterval(async()=>{
    if(polling)return;
    polling=true;
    const p=await call('progress');
    polling=false;
    if(p&&progress.isConnected&&busy)progress.textContent=`${tr('refreshing',label)} · ${quantity(p.files,'files')}`;
  },240);
  try{
    const data=await call('refresh',{generation,id,current});
    if(!data){notify(tr('refreshStopped'));return}
    await applyUpdate(data);
    notify(tr('refreshed',num(data.ms)));
  }finally{finishJob(timer)}
}
async function removeItems(ids,permanent,snapshot,batch=null){
  if(busy)return;
  if(scanning||snapshot!==generation||batch&&(batch.token!==cleanList?.token||batch.revision!==cleanList.summary.revision)){
    notify(tr('staleSelection'),true);return;
  }
  const count=batch?.count??ids.length;
  busy=true;document.body.classList.add('working');
  const action=permanent?tr('deleting'):tr('trashing');
  job(`${action} · 0 ${tr('of')} ${num(count)}`);
  if(batch)$('#job').insertAdjacentHTML('beforeend',`<button data-act="stopCleanup">${icon('stop',15)}${tr('stop')}</button>`);
  const progress=$('#job [role=status]');
  let polling=false;
  const timer=setInterval(async()=>{
    if(polling)return;
    polling=true;
    const n=await call('cleanupProgress');
    polling=false;
    if(progress.isConnected&&busy&&!$('#job [data-act="stopCleanup"]:disabled'))progress.textContent=n===count?tr('updatingSizes'):`${action} · ${num(n)} ${tr('of')} ${num(count)}`;
  },200);
  try{
    const cmd=permanent?'deleteFiles':'trash';
    const selection=batch?{token:batch.token,revision:batch.revision,mode:batch.mode,count}:{ids};
    const data=await call(cmd,{generation:snapshot,...selection,current,confirmed:cmd});
    if(!data)return;
    clearInterval(timer);
    if(batch)job(tr('updatingSizes'));
    await applyUpdate(data);
    if(batch){
      const summary=tr(permanent?'bulkDeleted':'bulkTrashed',num(data.removed),num(count));
      const extra=[data.cancelled?tr('cleanupStopped',num(count-data.processed)):'',data.skipped?tr('bulkSkipped',num(data.skipped)):'',data.error].filter(Boolean);
      notify([summary,...extra].join('\n'),!!extra.length);
    }else if(data.error||data.remaining){
      notify(data.error||tr('failedDelete',quantity(data.remaining,'items')),true);
    }else{
      notify(permanent?tr('deleted'):tr('trashed'));
    }
  }finally{finishJob(timer)}
}

function switchPage(key) {
  if(!Object.hasOwn(titles,key))return;
  if(key!=='clean')closeCleanup();
  $('#toast').hidden=true;
  page=key;query='';mode='all';sysFilter='all';results=null;zoom=false;
  render();
}
async function action(el) {
  const {act,key}=el.dataset;
  if(busy&&!['stopRefresh','stopCleanup','dismiss','close'].includes(act))return;
  const idx=Number(el.closest('[data-index]')?.dataset.index);
  const id=Number(el.closest('[data-id]')?.dataset.id),row=entries.get(id);
  if(windows()&&['systemDetail','uninstall','change','removeMenu','restoreMenu','enableSelected','disableSelected','removeSelected','restoreSelected'].includes(act))return systemAction(act,idx);
  switch(act){
    case 'page':switchPage(key);break;
    case 'settings':showSettings();break;
    case 'stats':showStats();break;
    case 'home':
      if(page!=='analysis')switchPage('analysis');
      if(root!==home||!stats)await scan(home);else await enter(0);break;
    case 'refreshFolder':await refreshFolder(Number.isInteger(id)?id:current);break;
    case 'stopRefresh':el.disabled=true;await call('cancel');break;
    case 'stopCleanup':
      el.disabled=true;$('#job [role=status]').textContent=tr('stopping');
      await call('cleanupStop',{token:reviewBatch.token});break;
    case 'disk':
      if(page!=='analysis')switchPage('analysis');
      if(root!==drives[idx].path||!stats)await scan(drives[idx].path);
      else await enter(0);break;
    case 'drives':drives=await call('drives');renderSide();break;
    case 'pick':{const path=await call('pick');if(path)await scan(path);break}
    case 'scan':await scan(root);break;
    case 'cancel':queuedPath=null;el.disabled=true;await call('cancel');break;
    case 'zoom':zoom=!zoom;renderChart();break;
    case 'chartInfo':modal(tr('mapGuide'),`<p>${tr('mapRings')}</p><p>${tr('mapActions',manager)}</p>`);break;
    case 'type':mode=key;query='';render();break;
    case 'filter':
      popup(el,Object.entries({all:tr('allFiles'),large:tr('over100'),old:tr('olderYear'),...types}).map(([k,v])=>btn('type',k===mode?'check':k==='all'?'folder':'file',v,k===mode?'on':'',`data-key="${k}"`)).join(''));break;
    case 'ancestors':popup(el,folder.ancestors.map(p=>btn('enter','folder',esc(p.name),'',`data-id="${p.id}"`)).join(''));break;
    case 'reset':mode='all';query='';render();break;
    case 'enter':await enter(id);break;
    case 'back':if(current)await enter(folder.ancestors.at(-2).id);break;
    case 'expand':await expand(id);break;
    case 'more':await moreRows(id);break;
    case 'item':itemMenu(el,row);break;
    case 'details':
      modal(row.name,details([[tr('path'),row.path],[tr('size'),bytes(row.size)],[tr('modified'),date(row.modified)],...(row.dir?[[tr('files'),num(row.files)]]:[])]),btn('reveal','external',tr('reveal',manager),'',`data-id="${row.id}"`));break;
    case 'reveal':$('dialog').close();await call('reveal',{generation,id});break;
    case 'review':review();break;
    case 'cleanView':
      if(cleanView===key)return;
      cleanView=key;await render();break;
    case 'cleanExpand':case 'cleanMore':return cleanTask(ctx=>loadBranch(ctx,id,act==='cleanMore'));
    case 'selectResults':case 'clearClean':{
      // Capture what the button offered at the moment of the click.
      const checked=act==='selectResults'&&!$('#all').checked;
      return cleanTask(ctx=>editCleanup(ctx,0,checked));
    }
    case 'reviewClean':{
      const task=cleanTask(ctx=>reviewCleanup(ctx,false,0,null,task));
      return task;
    }
    case 'reviewPrev':case 'reviewNext':
      return changeReview(el,act==='reviewPrev'?reviewBatch.offset-1:reviewBatch.offset+reviewItems.length);
    case 'unselect':
      if(reviewBatch)return changeReview(el,reviewBatch.offset,id);
      if(page==='clean'){$('dialog').close();return}
      selected.delete(id);drawRows();
      review(reviewItems.filter(row=>row.id!==id),reviewPermanent,reviewGeneration);break;
    case 'resetSelection':selected.clear();drawRows();break;
    case 'binMode':case 'directMode':review(reviewItems,act==='directMode',reviewGeneration,reviewBatch);break;
    case 'commit':
      $('dialog').close();await removeItems(reviewItems.map(r=>r.id),reviewPermanent,reviewGeneration,reviewBatch);break;
    case 'trash':case 'permanentOne':review([row],act==='permanentOne');break;
    case 'category':category=key;query='';render();break;
    case 'reload':render();break;
    case 'appsSettings':await call('appsSettings');break;
    case 'sysFilter':menuSelection.clear();sysFilter=key;$$('.tabs button').forEach(b=>b.setAttribute('aria-pressed',String(b===el)));searchSystem();break;
    case 'dismiss':$('#toast').hidden=true;break;
    case 'agree':$('dialog').close('ok');break;
    case 'close':$('dialog').close();break;
  }
}

document.addEventListener('click',event=>{
  const el=event.target.closest('[data-act]');
  closePopups();
  if(el)action(el).catch(fail);
  else if(event.target.matches('dialog'))event.target.close();
});
document.addEventListener('contextmenu',event=>{
  event.preventDefault();
  const row=event.target.closest('.row');
  const item=row&&entries.get(+row.dataset.id);
  if(item&&!busy&&!(page==='clean'&&item.dir))itemMenu(row,item,event.clientX,event.clientY);
});
document.addEventListener('input',event=>{
  if(event.target.type!=='search')return;
  query=event.target.value; clearTimeout(debounce);
  if(page==='programs'||page==='menu'){menuSelection.clear();return searchSystem()}
  if(page==='clean'){
    closeCleanup();$('#list').innerHTML='';$('#all').disabled=true;
    $('#selection').hidden=true;$('[data-act=selectResults]').disabled=true;
  }
  serial++;debounce=setTimeout(updateList,70);
});
document.addEventListener('change',async event=>{
  const el=event.target;
  if(el.type==='checkbox'&&!$('#toast').classList.contains('error'))$('#toast').hidden=true;
  if(el.matches('[data-menu-id],#selectMenu'))return toggleMenuSelection(el);
  const prop=el.dataset.setting;
  if(prop==='language')return changeLanguage(el);
  if(prop){
    settings[prop]=el.checked;
    document.body.classList.toggle('still',!settings.motion);
    await call('save',settings);
  }else if(el.id==='sort'){sysSort=el.value;searchSystem()}
  else if(el.type==='checkbox'&&page==='clean'){
    const id=el.id==='all'?0:+el.dataset.id,checked=el.checked;
    return cleanTask(ctx=>editCleanup(ctx,id,checked));
  }else if(el.type==='checkbox'){
    const id=+el.dataset.id;
    if(el.checked&&selected.size>=500){el.checked=false;notify(tr('max500'),true);return}
    if(el.checked)selected.set(id,entries.get(id));else selected.delete(id);
    el.closest('.row').classList.toggle('chosen',el.checked);
    updateSelection();
  }
});
document.addEventListener('keydown',e=>{
  if($('dialog').open||busy)return;
  if(e.key==='F5'||((e.ctrlKey||e.metaKey)&&e.code==='KeyR')){
    e.preventDefault();
    if(!busy&&!scanning){
      if(page==='analysis')refreshFolder().catch(fail);
      if(page==='programs'||page==='menu')render();
    }
    return;
  }
  if((e.ctrlKey||e.metaKey)&&e.code==='KeyF'){e.preventDefault();$('.search input')?.select()}
  if(e.key==='Escape'){
    if(!$('#menu').hidden)closePopups();
    else if(zoom){zoom=false;renderChart()}
    else if(mode!=='all'||query){query='';mode='all';render()}
    else if(page==='clean')cleanTask(ctx=>editCleanup(ctx,0,false));
    else if(selected.size){selected.clear();drawRows()}
  }
});
document.addEventListener('pointermove',e=>{
  const t=e.target.closest('[data-tip]'), tip=$('#tip');
  if(!t){tip.hidden=true;return}
  tip.textContent=t.dataset.tip;tip.hidden=false;
  tip.style.left=Math.min(e.clientX+12,innerWidth-tip.offsetWidth-8)+'px';
  tip.style.top=Math.min(e.clientY+16,innerHeight-tip.offsetHeight-8)+'px';
});
window.addEventListener('resize',closePopups);
async function init(){
  ({drives,settings,version,platform,home}=await call('init'));
  useLanguage(settings.language);
  setLabels();
  commandKey=platform==='macos'?'⌘':'Ctrl';
  document.body.classList.toggle('still',!settings.motion);
  root=home||(drives.find(d=>d.system)||drives[0])?.path||'';
  if(settings.auto&&root)await scan(root);
  else render();
}
init().catch(fail);
