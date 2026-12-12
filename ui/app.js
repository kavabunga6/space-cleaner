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
const num = n=>Number(n).toLocaleString('ru-RU');
const decimal = n=>n.toLocaleString('ru-RU',{maximumFractionDigits:1});
function bytes(n) {
  const i=n>0?Math.min(5,Math.floor(Math.log(n)/Math.log(1024))):0;
  return decimal(n/1024**i)+'\u00a0'+['Б','КБ','МБ','ГБ','ТБ','ПБ'][i];
}
const pct = n => (n>0 && n<0.1?'<0,1':decimal(n))+'%';
const date = n => n? new Date(n*1000).toLocaleDateString('ru-RU'):'—';
const titles={analysis:'Анализ диска',clean:'Очистка'};
const colors=['#4ce2b2','#8e8aff','#53a9ff','#ffb76a','#f07fa9','#46cadd','#b797ee','#6d798c'];
const types={apps:'Программы',video:'Видео',archives:'Архивы',images:'Изображения',documents:'Документы',audio:'Аудио',other:'Другое'};
const categories={clean:['clean','Временные файлы','Кэш браузеров, временные файлы и файлы .tmp без изменений более 7 дней. Закройте связанные приложения перед очисткой.'],
  large:['file','Крупные файлы','Файлы от 100 МБ. Проверьте содержимое перед перемещением в Корзину.'],
  old:['clock','Старые файлы','Файлы без изменений более года. Дата изменения не показывает, когда файл открывали.']};
const states={broken:'Проблема',unknown:'Не проверено',ok:'Доступен',disabled:'Отключён'};
const reasons={cache:'Кэш браузера',temp:'Временный файл',large:'От 100 МБ',old:'Более года'};
const pending=new Map();
let seq=0;
function call(cmd,args={}) {
  return new Promise((resolve,reject)=>{
    const id=++seq;
    pending.set(id,{resolve,reject});
    window.ipc.postMessage(JSON.stringify({seq:id,cmd,args}));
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
  el.innerHTML=icon(error?'alert':'done')+`<span>${esc(msg)}</span>`+ib('dismiss','x','Закрыть');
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
  return windows()?`${d.label||'Локальный диск'} (${d.path.slice(0,2)})`:(d.label||d.path);
}
const rootName=()=>windows()&&root.length===3?root.slice(0,2):(root.split(windows()?'\\':'/').filter(Boolean).at(-1)||root);
function navButton(key,label){
  return `<button title="${label}" aria-label="${label}" data-act="page" data-key="${key}" ${page===key?'aria-current="page"':''}>${icon(key,20)}<span>${label}</span></button>`;
}
function renderSide() {
  $('nav').innerHTML=Object.entries(titles).map(([k,label])=>navButton(k,label)).join('')+
    (home?`<button data-act="home" class="home ${root===home?'on':''}" title="Домашняя папка" aria-label="Домашняя папка">${icon('folder',20)}<span>Домашняя папка</span></button>`:'');
  $('.disk-label button').innerHTML=icon('refresh',16);
  $('#drives').innerHTML=drives.map((d,i)=>`<button class="disk ${root!==home&&driveFor(root)===d?'active':''}" data-act="disk" data-index="${i}" title="${esc(driveName(d))} · свободно ${bytes(d.free)}" ${scanning&&d.path===root?'disabled':''}>
      <strong>${icon('drive',18)}<span class="ellipsis">${windows()?'Диск '+esc(d.path.slice(0,2)):esc(driveName(d))}</span><b>${windows()?esc(d.path.slice(0,2)):esc(d.path==='/'?'/':driveName(d).slice(0,3))}</b></strong>
      <span class="track"><i style="width:${100*(1-d.free/d.total)}%"></i></span>
      <small>Свободно ${bytes(d.free)}</small></button>`).join('');
  $('.settings').innerHTML=icon('settings',20)+'<span>Настройки</span>';
}
function renderHeader() {
  let status='',actions='';
  if (page==='analysis'||page==='clean') {
    status=scanning?`<span class="spinner"></span> Сканирование…`:
      stats?`${icon('done',16)} ${updatedAt?'Обновлено в '+updatedAt:'Анализ завершён за '+decimal(elapsed/1000)+' с'} <em></em> ${num(stats.files)} файлов ${stats.skipped?`<button class="skipped" data-act="stats">Пропущено ${num(stats.skipped)}</button>`:''}`:
      cancelled?'Сканирование остановлено':'Выберите диск или папку для анализа';
    actions=btn('pick','open','Выбрать папку')+
      (scanning?btn('cancel','stop','Остановить','primary'):btn('scan','scan','Сканировать','primary',!root?'disabled':''));
  }else{
    ({status,actions}=systemHeader());
  }
  $('header').innerHTML=`<div><h1>${titles[page]}</h1><div class="status">${status}</div></div><div class="actions">${actions}</div>`;
}
async function render() {
  view++; serial++; loadMore=false;
  clearTimeout(debounce);
  closePopups();
  renderSide(); renderHeader();
  if (page==='programs'||page==='menu') { renderSystem(); return }
  if (!stats) {renderStart();return}
  if(page==='clean') return renderClean()
  $('#page').innerHTML=summary()+`<section class="layout"><div class="panel browser">
      <div class="toolbar"><div id="crumbs"></div><button class="refresh-folder" title="Обновить папку (F5)" aria-label="Обновить папку" data-act="refreshFolder">${icon('refresh')}<span>Обновить</span></button>${searchBox('Поиск файлов') }${ib('filter','filter','Фильтры')}</div>
      <div class="tree-head cells"><span>Имя</span><span>Размер ${icon('arrow',14)}</span><span>Доля</span><span class="file-count">Файлов</span></div>
      <div id="list"></div><div id="selection"></div>
    </div><div class="panel map"></div></section>`;
  renderChart();
  await updateList();
}
function renderStart() {
  const d=driveFor(root);
  $('#page').innerHTML=`<section class="panel start"><div class="radar ${scanning?'active':''}"><div>${icon(scanning?'scan':'drive',48)}</div></div>
    <h2>${esc(root===d?.path?driveName(d):root||'Нет доступных дисков')}</h2>
    <div id="progress"></div>${scanning?'<div id="preview"></div>':''}</section>`;
  updateProgress();
}
function updateProgress() {
  if(!$('#progress'))return;
  if(scanning){
    if(!$('#progress p'))$('#progress').innerHTML='<p></p><div class="sweep"></div><small></small>';
    $('#progress p').textContent=`Обработано ${bytes(progress.bytes||0)} · ${num(progress.files||0)} файлов · ${num(progress.dirs||0)} папок`;
    $('#progress small').textContent=`${decimal((Date.now()-began)/1000)} с · Пропущено ${num(progress.skipped||0)}`;
    const top=progress.top||[];
    $('#preview').innerHTML=top.length?'<small>Предварительные размеры</small>'+top.map(([name,size],i)=>`<div>${text(name)}<div class="track"><i style="width:${100*size/top[0][1]}%;--color:${colors[i]}"></i></div><b>${bytes(size)}</b></div>`).join(''):'';
    return;
  }
  $('#progress').innerHTML=
    `<p>Посмотрите, какие файлы и папки занимают больше всего места.</p>${root?btn('scan','scan','Начать анализ','primary'):btn('pick','folder','Выбрать папку','primary')}`;
}
async function scan(path) {
  if(!path)return;
  if(scanning){
    queuedPath=path;
    await call('cancel');
    return;
  }
  if (selected.size && !await ask('Начать новый анализ?','Текущий выбор будет сброшен. Файлы останутся на месте.','Продолжить'))return;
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
    <div class="capacity">${whole?`<strong>${bytes(used)}</strong> из ${bytes(total)} <em></em> Свободно ${bytes(d.free)}`:`<strong>${bytes(used)}</strong><em></em> ${num(stats.dirs)} папок`}${ib('stats','info','Подробности анализа')}</div></div>
    <div class="distribution" title="Доли типов файлов в найденном объёме. Серый участок справа — свободное место">
      ${groups.map(t=>`<button data-act="type" data-key="${t.key}" title="${types[t.key]} · ${bytes(t.size)}" style="--color:${t.color};flex-grow:${t.size/stats.bytes*used}"></button>`).join('')}
      ${whole?`<i style="flex-grow:${d.free}" title="Свободно ${bytes(d.free)}"></i>`:''}
    </div>
    <div class="legend">${groups.map(t=>`<button class="key" data-act="type" data-key="${t.key}" title="${types[t.key]} · ${bytes(t.size)}"><i style="--color:${t.color}"></i>${types[t.key]} <span>${bytes(t.size)}</span></button>`).join('')}</div>
    </section>`;
}

function searchBox(placeholder) {
  return `<label class="search">${icon('search',17)}<input type="search" autocomplete="off" spellcheck="false" maxlength="512" placeholder="${placeholder}" aria-label="${placeholder}" value="${esc(query)}"><kbd>${commandKey} F</kbd></label>`;
}
const isSearch=()=>page==='clean'||!!query.trim()||mode!=='all';
function crumbs() {
  const box=$('#crumbs');
  if(!box)return;
  const parents=folder.ancestors;
  const last=parents[parents.length-1];
  box.innerHTML=isSearch()?ib('reset','back','К папкам')+text((types[mode]||categories[mode]?.[1]||'Поиск')+(results?' · '+num(results.total):'')):
    `${last.id?ib('back','back','На уровень выше'):icon('tree',20)}
       ${last.id?`<button data-act="enter" data-id="0">${esc(rootName())}</button>${icon('right',14)}`:''}
       ${parents.length>2?`<button data-act="ancestors" title="Путь к папке">…</button>${icon('right',14)}`:''}
       ${text(last.id?last.name:'Структура '+rootName())}`;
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
  const ticket=++serial;
  loadMore=false; results=null;
  crumbs();
  if(isSearch()) {
    const data=await call('search',{generation,mode:page==='clean'?category:mode,query});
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
    const data=isSearch()?await call('search',{...args,mode:page==='clean'?category:mode,query}):await call('list',args);
    if(ticket!==serial)return;
    list.items.push(...data.items); drawRows();
  }finally{loadMore=false}
}
const folderIcon=open=>`<svg width="20" height="20" viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path opacity=".74" d="M1.5 6q0-2 2-2H9l2.5 2.5h9q2 0 2 2V18h-21Z"/><path d="${open?'M1.5 18 4 9.5h20L21 19q-.4 1-2 1H3z':'M1.5 9h21v9q0 2-2 2h-17q-2 0-2-2Z'}"/></svg>`;
function checkbox(item) {
  if(item.blocked)return '<input type="checkbox" disabled aria-label="Объект защищён" title="Этот путь защищён от очистки">';
  return `<input type="checkbox" data-id="${item.id}" aria-label="Выбрать ${esc(item.name)}" ${selected.has(item.id)?'checked':''}>`;
}
function drawRows(reset=false) {
  const box=$('#list');
  if(!box)return;
  const pos=reset?0:box.scrollTop;
  entries.clear();
  const search=isSearch();
  const total=folder.ancestors.at(-1).size;
  const rows=(data,parent,depth=0,baseColor)=>{
    if(!data)return `<div class="indent">Загрузка…</div>`;
    if(!data.items.length)return depth?`<div class="indent">Папка пуста</div>`:empty(search?'Ничего не найдено':'Папка пуста');
    let html=data.items.map((row,i)=>{
      const {id,name,size,dir,path,files}=row;
      entries.set(id,row);
      const color=baseColor||colors[Math.min(i,colors.length-1)];
      const pc=100*size/((search?stats.bytes:total)||1);
      const opened=!search&&expanded.has(id);
      const expandBtn=!search&&dir?ib('expand','right',opened?'Свернуть':'Развернуть',`aria-expanded="${opened}"`):'<span class="spacer"></span>';
      const label=`<button class="filename" data-act="${dir?'enter':'details'}" title="${esc(path)}">${dir?folderIcon(opened):icon('file',19)}
        <span><b>${esc(name)}</b>${search?`<small>${esc(path)}</small>`:''}</span></button>`;
      const amount=`<span class="amount">${bytes(size)}</span>`;
      const body=page==='clean'?`${checkbox(row)}${label}${amount}<span class="reason">${reasons[row.reason]}</span><span class="modified">${date(row.modified)}</span>`:
        `<div class="treecell">${checkbox(row)}${expandBtn}${label}</div>${amount}
        <span class="percent"><span class="track"><i style="width:${pc}%"></i></span>${pct(pc)}</span><span class="file-count">${dir?num(files):'—'}</span>`;
      return `<div class="row cells ${selected.has(id)?'chosen':''}" data-id="${id}" style="--indent:${Math.min(depth,6)};--color:${color}">${body}${ib('item','more','Действия')}</div>`+
        (opened?`<div class="children">${rows(expanded.get(id),id,depth+1,color)}</div>`:'');
    }).join('');
    if(data.items.length<data.total)html+=`<button class="more" data-act="more" data-id="${parent}">Показать ещё · ${num(data.total-data.items.length)}</button>`;
    return html;
  };
  box.innerHTML=rows(search?results:folder,current);
  box.scrollTop=pos;
  updateSelection();
}
function updateSelection() {
  const bar=$('#selection');
  if(!bar)return;
  const clean=page==='clean';
  const checks=$$('#list input:not(:disabled)');
  const all=$('#all');
  if(all) {
    const chosen=checks.filter(c=>c.checked).length;
    all.disabled=!checks.length;
    all.checked=chosen>0&&chosen===checks.length;
    all.indeterminate=chosen>0&&chosen<checks.length;
  }
  bar.hidden=!selected.size;
  if(!selected.size)return;
  const sum=Array.from(selected.values()).reduce((a,b)=>a+b.size,0);
  bar.innerHTML=`${ib('resetSelection','x','Снять выделение')}<span>Выбрано ${selected.size} · ${bytes(sum)}</span>
    ${btn('review','trash','Очистить…','primary')}`;
}
async function renderClean() {
  $('#page').innerHTML=`<div class="suggestions">${Object.entries(categories).map(([k,[ico,title]])=>
    `<button data-act="category" data-key="${k}" aria-pressed="${category===k}" class="panel">
       <span>${icon(ico,20)}${title}</span><strong>${bytes(stats[k+'Bytes'])}</strong><small>${num(stats[k+'Count'])} файлов</small></button>`).join('')}</div>
    <div class="panel browser cleanup"><div class="toolbar"><p>${categories[category][2]}</p>${searchBox('Поиск файлов')}</div>
      <div class="tree-head cells"><input type="checkbox" id="all" aria-label="Выбрать показанные файлы" title="Выбрать показанные файлы"><span>Имя</span><span>Размер ${icon('arrow',14)}</span><span class="reason">Категория</span><span class="modified">Изменён</span></div>
      <div id="list"></div><div id="selection"></div>
    </div>`;
  await updateList();
}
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
      paths+=`<path d="${arc(r,R,a,end)}" fill="${col}" fill-opacity="0.4" data-tip="Прочие объекты · ${bytes(remaining)}"/>`;
    }
  }
  draw(folder.branches,0,0,tau,total,0);
  const title=parent.id?parent.name:rootName();
  box.classList.toggle('zoom',zoom);
  box.innerHTML=`<div class="map-head"><h2>Карта диска</h2>${ib('chartInfo','info','Как читать карту')}${ib('zoom',zoom?'shrink':'maximize',zoom?'Свернуть карту':'Увеличить карту')}</div>
    <div class="chart-body"><div class="pie">
      <svg viewBox="0 0 320 320" role="img" aria-label="Распределение объёма по папкам">
      ${[[84.5,29],[114.5,25],[141.5,23]].map(([r,width])=>`<circle cx="160" cy="160" r="${r}" fill="none" stroke="#262c36" stroke-width="${width}"/>`).join('')}
      ${paths}</svg>
      <button class="center" data-act="${current?'back':'stats'}" title="${current?'На уровень выше':'Подробности анализа'}">
      ${icon(current?'back':driveFor(root)?.path===root?'drive':'folder',20)}${text(title)}<strong>${bytes(total)}</strong></button>
    </div>
    <div class="chart-legend">${folder.branches.slice(0,zoom?9:5).map((t,i)=>`<button data-act="${t.dir?'enter':'reveal'}" data-id="${t.id}" data-group="${i}" class="key"><i style="--color:${colors[Math.min(i,colors.length-1)]}"></i>${text(t.name)}<b>${bytes(t.size)}</b></button>`).join('')}</div>
    </div>
    <button class="recommend" data-act="page" data-key="clean">${icon('clean',20)}<span>Очистка</span><strong>${bytes(stats.cleanBytes)}</strong>${icon('right',17)}</button>`;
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
  popup(el,`<div data-id="${row.id}">${row.dir?btn('enter','open','Открыть папку')+btn('refreshFolder','refresh','Обновить папку'):''}${btn('reveal','external','Показать в '+manager)}${btn('details','info','Сведения')}${row.blocked?'':btn('trash','trash','В Корзину')+btn('permanentOne','alert','Удалить навсегда','red')}</div>`,x,y);
}
function modal(title,body,actions='') {
  const dialog=$('dialog');
  dialog.innerHTML=`<div class="modal-head"><h2>${esc(title)}</h2>${ib('close','x','Закрыть')}</div><article>${body}</article>${actions?`<div class="actions">${actions}</div>`:''}`;
  if(!dialog.open)dialog.showModal();
}
function ask(title,body,label,danger=false) {
  return new Promise(resolve=>{
    const d=$('dialog');
    modal(title,`<p class="question">${esc(body)}</p>`,btn('close','x','Отмена')+btn('agree',danger?'trash':'check',label,danger?'danger':'primary'));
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
  modal('Результаты анализа',details([['Путь',root],['Размер файлов',bytes(stats.bytes)],['Файлов',num(stats.files)],['Папок',num(stats.dirs)],['Пропущено',num(stats.skipped)],['Время',num(elapsed)+' мс']])+
    '<p>Пропущены ссылки, точки подключения и недоступные объекты. Размеры логические. Жёсткие ссылки учитываются по каждому имени. Сжатие, системный резерв и недоступные данные влияют на занятое место.</p><p>Цветная полоса распределяет занятое место пропорционально найденным типам файлов. Размер на карте — сумма доступных файлов.</p>');
}
function showSettings() {
  const toggle=(key,name)=>`<label class="toggle">${name}<input type="checkbox" data-setting="${key}" ${settings[key]?'checked':''}></label>`;
  modal('Настройки',toggle('auto',home?'Анализ домашней папки при запуске':'Анализ системного диска при запуске')+toggle('motion','Анимации')+
   `<p>Индекс хранится в памяти до следующего сканирования или закрытия окна. Для поиска по всему индексу нажмите ${commandKey} + F.</p><p>Space Cleaner · ${esc(version)}</p>`);
}
let reviewItems=[],reviewPermanent=false;
function review(list=[...selected.values()],permanent=false){
  if(!list.length){$('dialog').close();return}
  reviewItems=list;
  reviewPermanent=permanent;
  const folders=list.some(r=>r.dir), count=list.length;
  const total=list.reduce((a,r)=>a+r.size,0);
  const limit=driveFor(root)?.binLimit;
  const oversized=limit!=null&&list.some(r=>r.size>limit);
  const unsupported=limit===0||oversized;
  const incomplete=list.some(r=>r.skipped>0);
  const large=total>=1024**3;
  const label=permanent?'Удалить навсегда':'В Корзину';
  let note;
  if(permanent){
    note=incomplete?'В папке есть пропущенные объекты. Обновите папку и проверьте доступ.':
      'Файлы будут удалены без Корзины. Отменить это действие нельзя.'+(folders?' Перед удалением проверим каждую папку. Если состав изменился, пропустим её.':'');
  }else if(limit===0)note='На диске отключена Корзина. Для удаления без восстановления выберите «Навсегда».';
  else if(oversized)note=`Размер объекта превышает заданный лимит Корзины (${bytes(limit)}). Уберите его из списка или выберите «Навсегда».`;
  else if(limit&&total>limit)note=`Сумма превышает лимит Корзины (${bytes(limit)}). Старые объекты в Корзине могут быть вытеснены.`;
  else if(large&&windows()&&limit==null)note='Windows не сообщила лимит Корзины. Крупный объект может не поместиться. В этом случае он останется на месте.';
  else note='Место освободится после очистки Корзины.'+(limit?` Лимит Корзины — ${bytes(limit)}.`:'');
  if(folders&&!permanent)note+=' Папки перемещаются целиком, со всем содержимым.';
  const modes=`<div class="remove-modes"><button data-act="binMode" aria-pressed="${!permanent}">${icon('trash')}В Корзину</button><button data-act="directMode" aria-pressed="${permanent}">${icon('alert')}Навсегда</button></div>`;
  const rows=list.map(r=>`<div data-id="${r.id}"><span>${esc(r.path)}</span><b class="${!permanent&&limit!=null&&r.size>limit?'red':''}">${bytes(r.size)}</b>${ib('unselect','x','Убрать из списка')}</div>`).join('');
  const blocked=permanent?incomplete:unsupported;
  modal(`Очистка · ${bytes(total)}`,modes+`<p class="notice ${permanent||blocked?'warn':''}">${esc(note)}</p><small>Выбрано объектов · ${count}</small><div class="review">${rows}</div>`,
    btn('close','x','Отмена')+btn('commit',permanent?'alert':'trash',label,permanent?'danger':'primary',blocked?'disabled':''));
}


async function applyUpdate(data){
  const scroll=$('#list')?.scrollTop||0;
  const reopened=new Set([...expanded.keys()].map(id=>entries.get(id)?.path).filter(Boolean));
  ++serial;
  generation=data.generation; stats=data.stats; current=data.current;
  updatedAt=new Date().toLocaleTimeString('ru-RU');
  selected.clear(); expanded.clear(); entries.clear();results=null;
  folder=await call('list',{generation,parent:current,chart:true});
  // IDs change when the index is compacted. Restore visible expansions by path.
  const queue=[folder];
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
  await render();
  if($('#list'))$('#list').scrollTop=scroll;
}
function job(status,cancellable=false){
  const box=$('#job');
  box.hidden=false;
  box.innerHTML=`<span class="spinner"></span><span role="status">${esc(status)}</span>${cancellable?ib('stopRefresh','stop','Остановить обновление'):''}`;
}
function finishJob(timer){
  clearInterval(timer);$('#job').hidden=true;busy=false;
  document.body.classList.remove('working');
}
async function refreshFolder(id=current){
  if(busy||scanning||!stats)return;
  if(selected.size&&!await ask('Обновить папку?','Текущий выбор будет сброшен. Файлы останутся на месте.','Обновить'))return;
  busy=true;
  document.body.classList.add('working');
  const label=id===current?folder.ancestors.at(-1).name:entries.get(id)?.name;
  job('Обновляем '+label,true);
  let polling=false;
  const timer=setInterval(async()=>{
    if(polling)return;
    polling=true;
    const p=await call('progress');
    polling=false;
    const progress=$('#job [role=status]');
    if(p&&progress&&busy)progress.textContent=`Обновляем ${label} · ${num(p.files)} файлов`;
  },240);
  try{
    const data=await call('refresh',{generation,id,current});
    if(!data){notify('Обновление остановлено. Предыдущие результаты сохранены.');return}
    await applyUpdate(data);
    notify(`Папка обновлена за ${num(data.ms)} мс`);
  }finally{finishJob(timer)}
}
async function removeItems(ids,permanent=false){
  if(busy)return;
  busy=true;document.body.classList.add('working');
  const action=permanent?'Удаление навсегда':'Перемещение в Корзину';
  job(`${action} · 0 из ${ids.length}`);
  let polling=false;
  const timer=setInterval(async()=>{
    if(polling)return;
    polling=true;
    const n=await call('cleanupProgress');
    polling=false;
    const progress=$('#job [role=status]');
    if(progress&&busy)progress.textContent=n===ids.length?'Обновляем размеры…':`${action} · ${n} из ${ids.length}`;
  },200);
  try{
    const cmd=permanent?'deleteFiles':'trash';
    const data=await call(cmd,{generation,ids,current,confirmed:cmd});
    if(!data)return;
    await applyUpdate(data);
    if(data.error||data.remaining){
      notify(data.error||`Не удалось удалить объектов — ${data.remaining}. Проверьте права доступа.`,true);
    }else{
      notify(permanent?'Файлы удалены навсегда.':'Объекты перемещены в Корзину. Место освободится после её очистки.');
    }
  }finally{finishJob(timer)}
}

function switchPage(key) {
  if(!Object.hasOwn(titles,key))return;
  $('#toast').hidden=true;
  page=key;query='';mode='all';sysFilter='all';results=null;zoom=false;
  render();
}
async function action(el) {
  const {act,key}=el.dataset;
  if(busy&&!['stopRefresh','dismiss','close','stats','chartInfo','zoom','details'].includes(act))return;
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
    case 'disk':
      if(page!=='analysis')switchPage('analysis');
      if(root!==drives[idx].path||!stats)await scan(drives[idx].path);
      else await enter(0);break;
    case 'drives':drives=await call('drives');renderSide();break;
    case 'pick':{const path=await call('pick');if(path)await scan(path);break}
    case 'scan':await scan(root);break;
    case 'cancel':queuedPath=null;el.disabled=true;await call('cancel');break;
    case 'zoom':zoom=!zoom;renderChart();break;
    case 'chartInfo':modal('Как читать карту','<p>Внутреннее кольцо показывает объекты текущей папки. Следующие два кольца показывают, что находится внутри. Чем длиннее дуга, тем больше размер.</p><p>Наведите курсор на сектор, чтобы увидеть размер. Нажмите на папку, чтобы перейти в неё, или на файл, чтобы показать его в '+manager+'. Кнопка в центре возвращает на уровень выше.</p>');break;
    case 'type':mode=key;query='';render();break;
    case 'filter':
      popup(el,Object.entries({all:'Все файлы и папки',large:'От 100 МБ',old:'Старше года',...types}).map(([k,v])=>btn('type',k===mode?'check':k==='all'?'folder':'file',v,k===mode?'on':'',`data-key="${k}"`)).join(''));break;
    case 'ancestors':popup(el,folder.ancestors.map(p=>btn('enter','folder',esc(p.name),'',`data-id="${p.id}"`)).join(''));break;
    case 'reset':mode='all';query='';render();break;
    case 'enter':await enter(id);break;
    case 'back':if(current)await enter(folder.ancestors.at(-2).id);break;
    case 'expand':await expand(id);break;
    case 'more':await moreRows(id);break;
    case 'item':itemMenu(el,row);break;
    case 'details':
      modal(row.name,details([['Путь',row.path],['Размер',bytes(row.size)],['Изменён',date(row.modified)],...(row.dir?[['Файлов',num(row.files)]]:[])]),btn('reveal','external','Показать в '+manager,'',`data-id="${row.id}"`));break;
    case 'reveal':$('dialog').close();await call('reveal',{generation,id});break;
    case 'review':review();break;
    case 'unselect':
      selected.delete(id);drawRows();
      review(reviewItems.filter(row=>row.id!==id),reviewPermanent);break;
    case 'resetSelection':selected.clear();drawRows();break;
    case 'binMode':case 'directMode':review(reviewItems,act==='directMode');break;
    case 'commit':
      $('dialog').close();await removeItems(reviewItems.map(r=>r.id),reviewPermanent);break;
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
  if(row&&!busy)itemMenu(row,entries.get(+row.dataset.id),event.clientX,event.clientY);
});
document.addEventListener('input',event=>{
  if(event.target.type!=='search')return;
  query=event.target.value; clearTimeout(debounce);
  if(page==='programs'||page==='menu'){menuSelection.clear();return searchSystem()}
  serial++;debounce=setTimeout(updateList,70);
});
document.addEventListener('change',async event=>{
  const el=event.target;
  if(el.type==='checkbox'&&!$('#toast').classList.contains('error'))$('#toast').hidden=true;
  if(el.matches('[data-menu-id],#selectMenu'))return toggleMenuSelection(el);
  const prop=el.dataset.setting;
  if(prop){
    settings[prop]=el.checked;
    document.body.classList.toggle('still',!settings.motion);
    await call('save',settings);
  }else if(el.id==='sort'){sysSort=el.value;searchSystem()}
  else if(el.id==='all'){
    const available=[...entries.values()].filter(r=>!r.blocked);
    if(el.checked && new Set([...available.map(r=>r.id),...selected.keys()]).size>500){
      updateSelection();notify('Выберите не больше 500 объектов за один раз.',true);return;
    }
    for(const row of available)el.checked?selected.set(row.id,row):selected.delete(row.id);
    drawRows();
  }else if(el.type==='checkbox'){
    const id=+el.dataset.id;
    if(el.checked&&selected.size>=500){el.checked=false;notify('Выберите не больше 500 объектов за один раз.',true);return}
    if(el.checked)selected.set(id,entries.get(id));else selected.delete(id);
    el.closest('.row').classList.toggle('chosen',el.checked);
    updateSelection();
  }
});
document.addEventListener('keydown',e=>{
  if($('dialog').open)return;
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
  if(!windows()){
    delete titles.programs;delete titles.menu;
    types.apps='Приложения';
    reasons.cache='Кэш приложений';
    categories.clean[2]='Кэш и временные файлы текущего пользователя без изменений более 7 дней. Закройте связанные приложения перед очисткой.';
  }
  manager=windows()?'Проводнике':platform==='macos'?'Finder':'файловом менеджере';
  commandKey=platform==='macos'?'⌘':'Ctrl';
  document.body.classList.toggle('still',!settings.motion);
  root=home||(drives.find(d=>d.system)||drives[0])?.path||'';
  if(settings.auto&&root)await scan(root);
  else render();
}
init().catch(fail);
