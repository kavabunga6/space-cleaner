// Compiled into Windows builds only.
Object.assign(messages, {
  uninstallShort: ["Удалить", "Uninstall"],
  menuTitle: ["Контекстное меню", "Context menu"],
  broken: ["Проблема", "Issue"],
  unknown: ["Не проверено", "Unverified"],
  ok: ["Доступен", "Available"],
  disabled: ["Отключён", "Disabled"],
  removed: ["Удалён", "Removed"],
  programsRefreshFailed: ["Не удалось обновить список программ.", "Could not refresh the program list."],
  installedApps: ["Установленные приложения Windows", "Installed Windows apps"],
  commands: ["Команды и расширения Проводника", "File Explorer commands and extensions"],
  windowsSettings: ["Параметры Windows", "Windows Settings"],
  check: ["Проверить", "Check"],
  noPublisher: ["Издатель неизвестен", "Unknown publisher"],
  noBackups: ["Здесь появятся резервные копии удалённых пунктов", "Backups of removed menu items will appear here"],
  noEntries: ["Нет подходящих записей", "No matching entries"],
  inWindows: ["В Windows", "Settings"],
  uninstall: ["Удалить программу", "Uninstall"],
  restore: ["Вернуть", "Restore"],
  enable: ["Включить", "Enable"],
  disable: ["Отключить", "Disable"],
  learn: ["Подробнее", "Details"],
  removeItem: ["Удалить пункт", "Remove item"],
  locked: ["Удаление защищено", "Protected from removal"],
  remove: ["Удалить", "Remove"],
  registryLoading: ["Читаем реестр…", "Reading registry…"],
  sort: ["Сортировка", "Sort by"],
  bySize: ["По размеру", "By size"],
  byName: ["По имени", "By name"],
  byInstallDate: ["По дате установки", "By install date"],
  all: ["Все", "All"],
  issues: ["Проблемы", "Issues"],
  disabledTab: ["Отключённые", "Disabled"],
  unknownTab: ["Не проверены", "Unverified"],
  removedTab: ["Удалённые", "Removed"],
  nameOrPublisher: ["Название или издатель", "Name or publisher"],
  nameOrPath: ["Название или путь", "Name or path"],
  selectAvailable: ["Выбрать все доступные пункты", "Select all available items"],
  itemName: ["Название", "Name"],
  version: ["Версия", "Version"],
  installed: ["Установлено", "Installed"],
  location: ["Расположение", "Location"],
  status: ["Статус", "Status"],
  programsNote: ["Размер указан установщиком. Для части приложений удаление доступно через параметры Windows.", "The installer reports the size. Some apps can only be uninstalled in Windows Settings."],
  menuNote: ["Нажмите на название, чтобы проверить путь. Копии удалённых пунктов доступны во вкладке «Удалённые».", "Click a name to check its path. Find backups of removed items in the Removed tab."],
  publisher: ["Издатель", "Publisher"],
  installation: ["Установка", "Installed"],
  uninstaller: ["Удаление", "Uninstaller"],
  state: ["Состояние", "State"],
  menu: ["Меню", "Menu"],
  verification: ["Проверка", "Check"],
  target: ["Цель", "Target"],
  registry: ["Реестр", "Registry"],
  done: ["Готово", "Done"],
  restoreFull: ["Восстановить", "Restore"],
  uninstallPrompt: ["Удалить «{0}»? Программа может удалиться без дополнительных окон.", "Uninstall “{0}”? The app may be removed without any further prompts."],
  removePrompt: ["Пункты исчезнут из меню Проводника. Перед удалением сохраним резервные копии. Файлы программ останутся на диске.", "These items will disappear from File Explorer menus. Space Cleaner will back them up first. Program files will stay on disk."],
  restorePrompt: ["Будут восстановлены исходные записи и их состояние. Существующие записи не заменяются.", "The original entries and their states will be restored. Existing entries will be kept."],
  togglePrompt: ["Изменится видимость выбранных пунктов в Проводнике.", "This changes which items appear in File Explorer."],
  toggleExtension: ["Переключение расширения затронет все связанные с ним меню пользователя.", "Toggling an extension affects every menu that uses it for this user."],
  editExtension: ["Для расширений будут изменены все перечисленные расположения.", "Changes to extensions apply to all listed locations."],
  adminNote: ["Системные записи влияют на всех пользователей и могут потребовать прав администратора.", "System entries affect all users and may require administrator privileges."],
  progress: ["Обработано {0} из {1}", "Processed {0} of {1}"],
  changeFailed: ["Не удалось изменить следующие пункты", "Could not change the following items"],
  processedMenu: ["Обработано пунктов — {0}. Может потребоваться перезапуск Проводника.", "Processed {0}. You may need to restart File Explorer."],
});
function setWindowsLabels() {
  Object.assign(titles,{programs:tr('programs'),menu:tr('menuTitle')});
  states=Object.fromEntries(['broken','unknown','ok','disabled','removed'].map(k=>[k,tr(k)]));
}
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
    if(ticket===view)notify(tr('programsRefreshFailed')+' '+e.message,true);
  }finally{
    programsReading=false;
    scheduleProgramRead();
  }
}
function systemHeader(){
  const apps=page==='programs';
  const status=apps?tr('installedApps'):tr('commands');
  return {status,actions:(apps?btn('appsSettings','external',tr('windowsSettings')):'')+btn('reload','refresh',apps?tr('refresh'):tr('check'),'primary')};
}
function installedDate(value) {
  if(!value)return '—';
  const date=new Date(value+'T00:00:00');
  return Number.isNaN(date.getTime()) ? esc(value) : date.toLocaleDateString(locale);
}
function searchSystem(){
  if(!systemRows)return;
  const needle=query.trim().toLowerCase();
  const programs=page==='programs';
  const rows=systemRows.map((r,i)=>({...r,i})).filter(row=>
    (sysFilter==='all'?row.state!=='removed':row.state===sysFilter)&&
    [row.name,row.publisher,row.version,row.scope,row.target,row.registry].some(v=>v?.toLowerCase().includes(needle)));
  if(programs)rows.sort((a,b)=>sysSort==='size'?b.size-a.size:sysSort==='date'?b.installed.localeCompare(a.installed):a.name.localeCompare(b.name,locale));
  $('#count').textContent=num(rows.length);
  $('#sys-list').innerHTML=rows.map(r=>{
    const col=colors[(r.name.charCodeAt(0)||0)%colors.length];
    const label=`<button class="sys-label" data-act="systemDetail"><i style="--color:${col}">${programs?esc(r.name.charAt(0).toUpperCase()):icon('menu')}</i>
      <span>${text(r.name)}<small>${text(programs?r.publisher||tr('noPublisher'):r.target||r.registry)}</small></span></button>`;
    if(programs)return `<div class="sys-row" data-index="${r.i}">${label}${text(r.version||'—')}<span class="installed">${installedDate(r.installed)}</span><span>${r.size?bytes(r.size):'—'}</span>${programAction(r)}</div>`;
    const check=`<input type="checkbox" aria-label="${tr('select',esc(r.name))}" data-menu-id="${esc(r.id)}" ${selectable(r)?'':'disabled'}>`;
    return `<div class="sys-row" data-index="${r.i}"><div class="entry-name">${check}${label}</div>${text(r.scope)}<span class="badge ${r.state}" title="${esc(r.detail)}">${states[r.state]}</span>${menuAction(r)}</div>`;
  }).join('')||empty(sysFilter==='removed'?tr('noBackups'):tr('noEntries'));
  if(!programs){visibleMenu=rows.filter(selectable);updateMenuSelection()}
}
const programAction=r=>r.method==='settings'?btn('uninstall','external',tr('inWindows'),'small'):btn('uninstall','trash',tr('uninstallShort'),'small');
const selectable=r=>r.canToggle||r.canRemove||r.state==='removed';
function menuAction(r){
  if(r.state==='removed')return btn('restoreMenu','refresh',tr('restore'),'small');
  const toggle=r.canToggle?(r.state==='disabled'?btn('change','check',tr('enable'),'small'):btn('change','x',tr('disable'),'small')):btn('systemDetail','info',tr('learn'),'small');
  return `<div class="entry-actions">${toggle}${ib('removeMenu','trash',r.canRemove?tr('removeItem'):tr('locked'),r.canRemove?'':'disabled')}</div>`;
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
  const actions=sysFilter==='removed'?btn('restoreSelected','refresh',tr('restore'),'small'):[
    selectedRows.some(r=>r.canToggle&&r.state!=='disabled')?btn('disableSelected','x',tr('disable'),'small'):'',
    selectedRows.some(r=>r.canToggle&&r.state==='disabled')?btn('enableSelected','check',tr('enable'),'small'):'',
    selectedRows.some(r=>r.canRemove)?btn('removeSelected','trash',tr('remove'),'red small'):''
  ].join('');
  bar.innerHTML=`<span>${tr('selected',num(selectedRows.length))}</span>${actions}`;
}
async function renderSystem(keepSelection=false){
  const ticket=view;
  clearTimeout(programTimer);programTimer=null;programsDirty=false;
  systemRows=null;
  if(!keepSelection)menuSelection.clear();
  const programs=page==='programs';
  $('#page').innerHTML=`<div class="panel empty"><span class="spinner"></span>${tr('registryLoading')}</div>`;
  try{
    const [list,saved]=await Promise.all([call(page),programs?[]:call('backups')]);
    if(ticket!==view)return;
    systemRows=[...list,...saved.map(r=>({...r,state:'removed'}))];
  }catch(e){if(ticket===view)$('#page').innerHTML=empty(e.message);return}
  const controls=programs?`<label class="select"><select aria-label="${tr('sort')}" id="sort">
      ${Object.entries({size:tr('bySize'),name:tr('byName'),date:tr('byInstallDate')}).map(([k,v])=>`<option value="${k}" ${sysSort===k?'selected':''}>${v}</option>`).join('')}
    </select>${icon('down',16)}</label>`:`<div class="tabs">${Object.entries({all:tr('all'),broken:tr('issues'),disabled:tr('disabledTab'),unknown:tr('unknownTab'),removed:tr('removedTab')}).map(([k,v])=>`<button data-act="sysFilter" data-key="${k}" aria-pressed="${sysFilter===k}">${v} ${systemRows.filter(r=>k==='all'?r.state!=='removed':r.state===k).length}</button>`).join('')}</div>`;
  $('#page').innerHTML=`<section class="panel browser system ${page}"><div class="toolbar">${searchBox(programs?tr('nameOrPublisher'):tr('nameOrPath'))}${controls}</div>
    <div class="sys-row tree-head"><span>${programs?'':`<input id="selectMenu" type="checkbox" aria-label="${tr('selectAvailable')}" title="${tr('selectAvailable')}">`}${tr('itemName')} <b id="count"></b></span>${programs?`<span>${tr('version')}</span><span class="installed">${tr('installed')}</span><span>${tr('size')}</span>`:`<span>${tr('location')}</span><span>${tr('status')}</span>`}</div>
    <div id="sys-list"></div><div id="menu-selection" hidden></div>
    <footer>${icon('info',16)}${programs?tr('programsNote'):tr('menuNote')}</footer>
  </section>`;
  searchSystem();
  scheduleProgramRead();
}
async function systemAction(act,idx){
  const row=systemRows[idx];
  if(act==='systemDetail'){
    const program=page==='programs';
    const body=program?details([[tr('publisher'),row.publisher],[tr('version'),row.version],[tr('size'),row.size?bytes(row.size):''],[tr('installation'),row.installed?installedDate(row.installed):''],[tr('uninstaller'),row.target]]):
      details([[tr('state'),states[row.state]],[tr('menu'),row.scope],[tr('verification'),row.detail],[tr('target'),row.target],[tr('registry'),row.registry]]);
    modal(row.name,body,`<div data-index="${idx}">${program?programAction(row):selectable(row)?menuAction(row):btn('close','check',tr('done'))}</div>`);
    return;
  }
  $('dialog').close();
  if(busy)return;
  const list=row?[row]:visibleMenu.filter(r=>menuSelection.has(r.id));
  const disable=act==='disableSelected'||(act==='change'&&row.state!=='disabled');
  const cmd=act==='uninstall'?'uninstall':act.startsWith('remove')?'removeMenu':act.startsWith('restore')?'restoreMenu':'toggleMenu';
  const items=list.filter(r=>cmd==='removeMenu'?r.canRemove:cmd==='toggleMenu'?r.canToggle&&(r.state==='disabled')!==disable:true);
  if(!items.length)return;
  const label={removeMenu:tr('remove'),restoreMenu:tr('restoreFull'),toggleMenu:disable?tr('disable'):tr('enable'),uninstall:tr('uninstall')}[cmd];
  let info;
  if(cmd==='uninstall')info=tr('uninstallPrompt',row.name)+'\n\n'+row.target;
  else {
    info=cmd==='removeMenu'?tr('removePrompt'):
      cmd==='restoreMenu'?tr('restorePrompt'):
      tr('togglePrompt');
    if(items.some(r=>r.kind==='com'))info+=cmd==='toggleMenu'?' '+tr('toggleExtension'):' '+tr('editExtension');
    if(items.some(r=>r.machine&&(r.kind!=='com'||cmd!=='toggleMenu')))info+=' '+tr('adminNote');
    info+='\n\n'+items.map(r=>r.name+' · '+r.scope).join('\n');
  }
  if(!(cmd==='uninstall'&&row.method==='settings')&&!await ask(label+(cmd==='uninstall'?'':' · '+items.length),info,label,cmd==='removeMenu'||cmd==='uninstall'))return;
  busy=true;
  const ticket=view;
  const errors=[];
  let msg='';
  try{
    for(const [i,r] of items.entries()){
      job(`${label} · ${i+1} ${tr('of')} ${items.length}`);
      try{msg=await call(cmd,{id:r.id,disabled:disable,confirmed:cmd})}
      catch(e){errors.push(r.name+' — '+e.message)}
    }
    if(ticket===view&&cmd!=='uninstall'){
      const scroll=$('#sys-list').scrollTop;
      await renderSystem();
      if($('#sys-list'))$('#sys-list').scrollTop=scroll;
    }
    if(errors.length&&items.length>1)modal(tr('progress',items.length-errors.length,items.length),`<p>${tr('changeFailed')}</p><p class="question">${esc(errors.join('\n'))}</p>`,btn('close','check',tr('done')));
    else if(errors.length)notify(errors[0],true);
    else notify(items.length===1?msg:tr('processedMenu',items.length));
  }finally{
    finishJob();
    // Also cover a silent uninstall completing before the launch reply.
    if(cmd==='uninstall'&&!errors.length)window.programsChanged();
    else scheduleProgramRead();
  }
}
