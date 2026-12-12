// Compiled into Windows builds only.
Object.assign(titles,{programs:'Программы',menu:'Контекстное меню'});
states.removed='Удалён';
const menuSelection=new Set();
let visibleMenu=[];

// Coalesce registry events, including changes while a read is in flight.
// Never replace indexed rows underneath an open details/confirmation dialog.
let programsDirty=false, programsReading=false, programTimer;
function canUpdatePrograms(){
  return page==='programs'&&systemRows&&!busy&&!document.hidden&&!$('dialog').open;
}
function scheduleProgramRead(){
  if(programsDirty&&!programsReading&&!programTimer&&canUpdatePrograms())
    programTimer=setTimeout(refreshPrograms,180);
}
window.programsChanged=()=>{
  if(page!=='programs')return;
  programsDirty=true;
  scheduleProgramRead();
};
window.addEventListener('focus',window.programsChanged);
document.addEventListener('visibilitychange',()=>{if(!document.hidden)window.programsChanged()});
$('dialog').addEventListener('close',scheduleProgramRead);
async function refreshPrograms(){
  programTimer=null;
  if(!programsDirty||!canUpdatePrograms())return;
  const ticket=view;
  programsDirty=false;
  programsReading=true;
  try{
    const list=await call('programs');
    if(ticket!==view)return;
    if(!canUpdatePrograms()){programsDirty=true;return}
    // Rust IDs include the registration, display fields and validated action.
    if(list.length===systemRows.length&&list.every((r,i)=>r.id===systemRows[i].id))return;
    const box=$('#sys-list'),scroll=box.scrollTop;
    const focused=document.activeElement, action=focused.dataset.act;
    const id=systemRows[focused.closest('.sys-row')?.dataset.index]?.id;
    systemRows=list;
    searchSystem();
    box.scrollTop=scroll;
    if(id&&action){
      const index=list.findIndex(r=>r.id===id);
      box.querySelector(`[data-index="${index}"] [data-act="${action}"]`)?.focus({preventScroll:true});
    }
  }catch(e){
    if(ticket===view)notify('Не удалось обновить список программ. '+e.message,true);
  }finally{
    programsReading=false;
    scheduleProgramRead();
  }
}
function systemHeader(){
  const apps=page==='programs';
  const status=apps?'Установленные приложения Windows':'Команды и расширения Проводника';
  return {status,actions:(apps?btn('appsSettings','external','Параметры Windows'):'')+btn('reload','refresh',apps?'Обновить':'Проверить','primary')};
}
function searchSystem(){
  if(!systemRows)return;
  const needle=query.trim().toLowerCase();
  const programs=page==='programs';
  const rows=systemRows.map((r,i)=>({...r,i})).filter(row=>
    (sysFilter==='all'?row.state!=='removed':row.state===sysFilter)&&
    [row.name,row.publisher,row.version,row.scope,row.target,row.registry].some(v=>v?.toLowerCase().includes(needle)));
  if(programs)rows.sort((a,b)=>sysSort==='size'?b.size-a.size:sysSort==='date'?b.installed.localeCompare(a.installed):a.name.localeCompare(b.name,'ru'));
  $('#count').textContent=num(rows.length);
  $('#sys-list').innerHTML=rows.map(r=>{
    const col=colors[(r.name.charCodeAt(0)||0)%colors.length];
    const label=`<button class="sys-label" data-act="systemDetail"><i style="--color:${col}">${programs?esc(r.name.charAt(0).toUpperCase()):icon('menu')}</i>
      <span>${text(r.name)}<small>${text(programs?r.publisher||'Издатель неизвестен':r.target||r.registry)}</small></span></button>`;
    if(programs)return `<div class="sys-row" data-index="${r.i}">${label}${text(r.version||'—')}<span class="installed">${r.installed?r.installed.split('-').reverse().join('.'):'—'}</span><span>${r.size?bytes(r.size):'—'}</span>${programAction(r)}</div>`;
    const check=`<input type="checkbox" aria-label="Выбрать ${esc(r.name)}" data-menu-id="${esc(r.id)}" ${selectable(r)?'':'disabled'}>`;
    return `<div class="sys-row" data-index="${r.i}"><div class="entry-name">${check}${label}</div>${text(r.scope)}<span class="badge ${r.state}" title="${esc(r.detail)}">${states[r.state]}</span>${menuAction(r)}</div>`;
  }).join('')||empty(sysFilter==='removed'?'Здесь появятся резервные копии удалённых пунктов':'Нет подходящих записей');
  if(!programs){visibleMenu=rows.filter(selectable);updateMenuSelection()}
}
const programAction=r=>r.method==='settings'?btn('uninstall','external','В Windows','small'):btn('uninstall','trash','Удалить','small');
const selectable=r=>r.canToggle||r.canRemove||r.state==='removed';
function menuAction(r){
  if(r.state==='removed')return btn('restoreMenu','refresh','Вернуть','small');
  const toggle=r.canToggle?(r.state==='disabled'?btn('change','check','Включить','small'):btn('change','x','Отключить','small')):btn('systemDetail','info','Подробнее','small');
  return `<div class="entry-actions">${toggle}${ib('removeMenu','trash',r.canRemove?'Удалить пункт':'Удаление защищено',r.canRemove?'':'disabled')}</div>`;
}
function toggleMenuSelection(el){
  const ids=el.id==='selectMenu'?visibleMenu.map(r=>r.id):[el.dataset.menuId];
  for(const id of ids)el.checked?menuSelection.add(id):menuSelection.delete(id);
  updateMenuSelection();
}
function updateMenuSelection(){
  const selectedRows=visibleMenu.filter(r=>menuSelection.has(r.id));
  const all=$('#selectMenu');
  all.checked=!!selectedRows.length&&selectedRows.length===visibleMenu.length;
  all.indeterminate=!!selectedRows.length&&!all.checked;
  all.disabled=!visibleMenu.length;
  for(const check of $$('[data-menu-id]'))check.checked=menuSelection.has(check.dataset.menuId);
  const bar=$('#menu-selection');
  bar.hidden=!selectedRows.length;
  const actions=sysFilter==='removed'?btn('restoreSelected','refresh','Вернуть','small'):[
    selectedRows.some(r=>r.canToggle&&r.state!=='disabled')?btn('disableSelected','x','Отключить','small'):'',
    selectedRows.some(r=>r.canToggle&&r.state==='disabled')?btn('enableSelected','check','Включить','small'):'',
    selectedRows.some(r=>r.canRemove)?btn('removeSelected','trash','Удалить','red small'):''
  ].join('');
  bar.innerHTML=`<span>Выбрано ${selectedRows.length}</span>${actions}`;
}
async function renderSystem(){
  const ticket=view;
  clearTimeout(programTimer);programTimer=null;programsDirty=false;
  systemRows=null;menuSelection.clear();
  const programs=page==='programs';
  $('#page').innerHTML='<div class="panel empty"><span class="spinner"></span>Читаем реестр…</div>';
  try{
    const [list,saved]=await Promise.all([call(page),programs?[]:call('backups')]);
    if(ticket!==view)return;
    systemRows=[...list,...saved.map(r=>({...r,state:'removed'}))];
  }catch(e){if(ticket===view)$('#page').innerHTML=empty(e.message);return}
  const controls=programs?`<label class="select"><select aria-label="Сортировка" id="sort">
      ${Object.entries({size:'По размеру',name:'По имени',date:'По дате установки'}).map(([k,v])=>`<option value="${k}" ${sysSort===k?'selected':''}>${v}</option>`).join('')}
    </select>${icon('down',16)}</label>`:`<div class="tabs">${Object.entries({all:'Все',broken:'Проблемы',disabled:'Отключённые',unknown:'Не проверены',removed:'Удалённые'}).map(([k,v])=>`<button data-act="sysFilter" data-key="${k}" aria-pressed="${sysFilter===k}">${v} ${systemRows.filter(r=>k==='all'?r.state!=='removed':r.state===k).length}</button>`).join('')}</div>`;
  $('#page').innerHTML=`<section class="panel browser system ${page}"><div class="toolbar">${searchBox(programs?'Название или издатель':'Название или путь')}${controls}</div>
    <div class="sys-row tree-head"><span>${programs?'':'<input id="selectMenu" type="checkbox" aria-label="Выбрать все доступные пункты" title="Выбрать все доступные пункты">'}Название <b id="count"></b></span>${programs?'<span>Версия</span><span class="installed">Установлено</span><span>Размер</span>':'<span>Расположение</span><span>Статус</span>'}</div>
    <div id="sys-list"></div><div id="menu-selection" hidden></div>
    <footer>${icon('info',16)}${programs?'Размер указан установщиком. Для части приложений удаление доступно через параметры Windows.':'Нажмите на название, чтобы проверить путь. Копии удалённых пунктов доступны во вкладке «Удалённые».'}</footer>
  </section>`;
  searchSystem();
  scheduleProgramRead();
}
async function systemAction(act,idx){
  const row=systemRows[idx];
  if(act==='systemDetail'){
    const program=page==='programs';
    const body=program?details([['Издатель',row.publisher],['Версия',row.version],['Размер',row.size?bytes(row.size):''],['Установка',row.installed],['Удаление',row.target]]):
      details([['Состояние',states[row.state]],['Меню',row.scope],['Проверка',row.detail],['Цель',row.target],['Реестр',row.registry]]);
    modal(row.name,body,`<div data-index="${idx}">${program?programAction(row):selectable(row)?menuAction(row):btn('close','check','Готово')}</div>`);
    return;
  }
  $('dialog').close();
  if(busy)return;
  const list=row?[row]:visibleMenu.filter(r=>menuSelection.has(r.id));
  const disable=act==='disableSelected'||(act==='change'&&row.state!=='disabled');
  const cmd=act==='uninstall'?'uninstall':act.startsWith('remove')?'removeMenu':act.startsWith('restore')?'restoreMenu':'toggleMenu';
  const items=list.filter(r=>cmd==='removeMenu'?r.canRemove:cmd==='toggleMenu'?r.canToggle&&(r.state==='disabled')!==disable:true);
  if(!items.length)return;
  const label={removeMenu:'Удалить',restoreMenu:'Восстановить',toggleMenu:disable?'Отключить':'Включить',uninstall:'Удалить программу'}[cmd];
  let info;
  if(cmd==='uninstall')info=`Удалить «${row.name}»? Программа может удалиться без дополнительных окон.\n\n${row.target}`;
  else {
    info=cmd==='removeMenu'?'Пункты исчезнут из меню Проводника. Перед удалением сохраним резервные копии. Файлы программ останутся на диске.':
      cmd==='restoreMenu'?'Будут восстановлены исходные записи и их состояние. Существующие записи не заменяются.':
      'Изменится видимость выбранных пунктов в Проводнике.';
    if(items.some(r=>r.kind==='com'))info+=cmd==='toggleMenu'?' Переключение расширения затронет все связанные с ним меню пользователя.':' Для расширений будут изменены все перечисленные расположения.';
    if(items.some(r=>r.machine&&(r.kind!=='com'||cmd!=='toggleMenu')))info+=' Системные записи влияют на всех пользователей и могут потребовать прав администратора.';
    info+='\n\n'+items.map(r=>r.name+' · '+r.scope).join('\n');
  }
  if(!(cmd==='uninstall'&&row.method==='settings')&&!await ask(label+(cmd==='uninstall'?'':' · '+items.length),info,label,cmd==='removeMenu'||cmd==='uninstall'))return;
  busy=true;
  const ticket=view;
  const errors=[];
  let msg='';
  try{
    for(const [i,r] of items.entries()){
      job(`${label} · ${i+1} из ${items.length}`);
      try{msg=await call(cmd,{id:r.id,disabled:disable,confirmed:cmd})}
      catch(e){errors.push(r.name+' — '+e.message)}
    }
    if(ticket===view&&cmd!=='uninstall'){
      const scroll=$('#sys-list').scrollTop;
      await renderSystem();
      if($('#sys-list'))$('#sys-list').scrollTop=scroll;
    }
    if(errors.length&&items.length>1)modal(`Обработано ${items.length-errors.length} из ${items.length}`,`<p>Не удалось изменить следующие пункты</p><p class="question">${esc(errors.join('\n'))}</p>`,btn('close','check','Готово'));
    else if(errors.length)notify(errors[0],true);
    else notify(items.length===1?msg:`Обработано пунктов — ${items.length}. Может потребоваться перезапуск Проводника.`);
  }finally{
    finishJob();
    // Also cover a silent uninstall completing before the launch reply.
    if(cmd==='uninstall'&&!errors.length)window.programsChanged();
    else scheduleProgramRead();
  }
}
