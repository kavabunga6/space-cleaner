// A result set belongs to one scan, category and search. Only open branches
// and visible pages reach the WebView. The full selection stays in Rust.
let cleanView='files', cleanList=null, cleanToken=0;
const treeMode=()=>cleanView==='tree';

function closeCleanup(){
  const previous=cleanList;
  cleanList=null;
  if(previous)call('cleanupClose',{token:previous.token}).catch(fail);
}

function cleanArgs(ctx){
  return {token:ctx.token,generation:ctx.generation,revision:ctx.summary?.revision,mode:ctx.mode};
}

function cleanHeader(){
  const fileColumns=`<span class="reason">${tr('category')}</span><span class="modified">${tr('modified')}</span>`;
  const groupColumns=`<span class="group-count">${tr('files')}</span>`;
  return `<input type="checkbox" id="all" disabled aria-label="${tr('selectResults')}" title="${tr('selectResults')}"><span>${tr('name')}</span><span>${tr('size')} ${icon('arrow',14)}</span>${treeMode()?groupColumns:fileColumns}`;
}

async function renderClean() {
  $('#page').innerHTML=`<div class="suggestions">${Object.entries(categories).map(([k,[ico,title]])=>
    `<button data-act="category" data-key="${k}" aria-pressed="${category===k}" class="panel">
       <span>${icon(ico,20)}${title}</span><strong>${bytes(stats[k+'Bytes'])}</strong><small>${quantity(stats[k+'Count'],'files')}</small></button>`).join('')}</div>
    <div class="panel browser cleanup ${treeMode()?'by-folder':''}">
      <div class="toolbar">
        <div class="view-switch" role="group" aria-label="${tr('cleanView')}">
          ${['files','tree'].map(k=>`<button data-act="cleanView" data-key="${k}" aria-pressed="${cleanView===k}">${icon(k==='tree'?'tree':'file',16)}${tr(k==='tree'?'byFolder':'byFile')}</button>`).join('')}
        </div>
        <button data-act="selectResults" class="select-results" disabled></button>
        ${searchBox(tr('searchFiles'))}
      </div>
      <p class="clean-hint">${categories[category][2]}</p>
      <div class="tree-head cells">${cleanHeader()}</div>
      <div id="list"></div><div id="selection" hidden></div>
    </div>`;
  await loadCleanup();
}

async function loadCleanup(){
  if(!stats||page!=='clean')return;
  const ticket=++serial;
  entries.clear();
  if(cleanList && (!cleanList.summary||cleanList.generation!==generation||cleanList.mode!==category||cleanList.query!==query))closeCleanup();
  const open=!cleanList;
  const ctx=cleanList??={token:++cleanToken,generation,mode:category,query,queue:Promise.resolve()};
  if(ctx.root&&ctx.tree)ctx.paths=cleanupPaths(ctx);
  ctx.root=null;ctx.expanded=new Map();ctx.tree=treeMode();
  $('#list').innerHTML=`<div class="indent">${tr('loading')}</div>`;
  $('#selection').hidden=true;
  const select=$('[data-act=selectResults]');
  select.disabled=true;select.textContent=tr('selectResults');
  $('#all').disabled=true;
  try {
    await ctx.queue;
    if(ctx!==cleanList||ticket!==serial)return;
    const data=await call(open?'cleanupOpen':'cleanupPage',{...cleanArgs(ctx),query,parent:ctx.tree?0:null});
    if(ctx!==cleanList||ticket!==serial)return;
    ctx.root=data;ctx.summary=data.summary;
    if(ctx.tree&&ctx.paths?.size)await restoreCleanup(ctx,ctx.paths);
    if(ctx!==cleanList||ticket!==serial)return;
    drawCleanup(true);
  } catch(error) {
    if(ctx!==cleanList||ticket!==serial)return;
    closeCleanup();
    $('#list').innerHTML=empty(error.message);
  }
}

function cleanupPaths(ctx=cleanList){
  if(!ctx?.tree||!ctx.root)return ctx?.paths;
  const paths=new Map();
  for(const list of [ctx.root,...ctx.expanded.values()]){
    for(const row of list.items){
      const branch=ctx.expanded.get(row.id);
      if(branch)paths.set(row.path,branch.items.length);
    }
  }
  if(paths.size)paths.set('',ctx.root.items.length);
  return paths;
}

// Compaction gives surviving files new IDs. Reopen only paths the user had
// expanded, including children beyond the first visible page.
async function restoreCleanup(ctx,paths){
  const root=ctx.root,queue=[{id:0,path:'',list:root}];
  for(let i=0;i<queue.length;i++){
    let {id,path,list}=queue[i];
    while(!list||list.items.length<Math.min(list.total,paths.get(path))){
      const next=await call('cleanupPage',{...cleanArgs(ctx),parent:id,offset:list?.items.length||0});
      if(ctx!==cleanList||ctx.root!==root)return;
      if(list)list.items.push(...next.items);
      else {list=next;ctx.expanded.set(id,list)}
      if(!next.items.length)break;
    }
    for(const row of list.items)if(row.dir&&paths.has(row.path))queue.push(row);
  }
}

// Serialize page fetches and edits to avoid applying checkbox events out of order.
function cleanTask(action){
  const ctx=cleanList;
  if(!ctx?.root||busy)return;
  ctx.queue=ctx.queue.then(()=>ctx===cleanList&&page==='clean'?action(ctx):undefined).catch(error=>{
    if(ctx===cleanList){
      fail(error);
      if(ctx.root)drawCleanup();
    }
  });
  return ctx.queue;
}

function drawCleanup(reset=false){
  const ctx=cleanList, box=$('#list');
  if(!ctx?.root||!box||page!=='clean')return;
  const scroll=reset?0:box.scrollTop;
  entries.clear();
  const rows=(list,parent,depth)=>{
    if(!list.items.length)return empty(tr('noResults'));
    let html=list.items.map(row=>{
      const {id,dir,name,path,available,chosen}=row;
      entries.set(id,row);
      const open=ctx.expanded.has(id);
      const expand=dir?ib('cleanExpand','right',open?tr('collapse'):tr('expand'),`aria-expanded="${open}"`):'<span class="spacer"></span>';
      const label=`<button class="filename" data-act="${dir?'cleanExpand':'details'}" title="${esc(path)}">${dir?folderIcon(open):icon('file',19)}
        <span><b>${esc(name)}</b>${treeMode()?'':`<small>${esc(path)}</small>`}</span></button>`;
      const nameCell=treeMode()?`<div class="treecell">${expand}${label}</div>`:label;
      const check=checkbox(row,available>0&&chosen===available);
      const tail=treeMode()?`<span class="group-count">${dir?num(row.files):'—'}</span>`:
        `<span class="reason">${reasons[row.reason]}</span><span class="modified">${date(row.modified)}</span>`;
      const action=dir?ib('reveal','external',tr('reveal',manager)):ib('item','more',tr('actions'));
      return `<div class="row cells ${chosen?'chosen':''}" data-id="${id}" style="--indent:${Math.min(depth,10)};--color:${dir?'var(--accent)':'#99a3b4'}">
        ${check}${nameCell}<span class="amount">${bytes(row.size)}</span>${tail}${action}</div>`+
        (open?`<div class="children">${rows(ctx.expanded.get(id),id,depth+1)}</div>`:'');
    }).join('');
    if(list.items.length<list.total)html+=`<button class="more" data-act="cleanMore" data-id="${parent}">${tr('more')} · ${num(list.total-list.items.length)}</button>`;
    return html;
  };
  box.innerHTML=rows(ctx.root,0,0);
  box.scrollTop=scroll;
  updateCleanupChecks();
}

function updateCleanupChecks(){
  const ctx=cleanList;
  if(!ctx?.summary||page!=='clean')return;
  const {count,size,available,protected:blocked}=ctx.summary;
  for(const input of $$('#list input[data-id]')){
    const row=entries.get(+input.dataset.id);
    input.checked=row.chosen>0&&row.chosen===row.available;
    input.indeterminate=row.chosen>0&&!input.checked;
    input.closest('.row').classList.toggle('chosen',!!row.chosen);
  }
  const all=$('#all');
  all.disabled=!available; all.checked=count>0&&count===available;
  all.indeterminate=count>0&&!all.checked;
  const select=$('[data-act=selectResults]');
  select.disabled=!available;
  select.textContent=tr(all.checked?'clear':'selectResults')+(available?' · '+num(available):'');
  select.title=tr('matched',quantity(ctx.summary.total,'files'),bytes(ctx.summary.bytes));
  $('.clean-hint').textContent=(treeMode()?tr('treeHint'):categories[category][2])+
    (blocked?' '+tr('blockedFiles',num(blocked)):'');
  const bar=$('#selection');
  bar.hidden=!count;
  bar.innerHTML=count?`${ib('clearClean','x',tr('clear'))}<span>${tr('selected',num(count))} · ${bytes(size)}</span>
    ${btn('reviewClean','trash',tr('cleanSelection'),'primary')}`:'';
}

async function editCleanup(ctx,id,checked){
  const data=await call('cleanupSelect',{...cleanArgs(ctx),id,checked});
  if(cleanList!==ctx)return;
  ctx.summary=data.summary;
  if(!ctx.root)return;
  const mark=row=>{
    row.chosen=checked?row.available:0;
    ctx.expanded.get(row.id)?.items.forEach(mark);
  };
  if(id===0)ctx.root.items.forEach(mark);
  else if(entries.has(id))mark(entries.get(id));
  for(const parent of data.parents){
    const row=entries.get(parent.id);
    if(row)row.chosen=parent.chosen;
  }
  updateCleanupChecks();
}

async function loadBranch(ctx,id,more){
  if(!ctx.root)return;
  if(!more&&ctx.expanded.has(id)){
    const collapse=parent=>{
      ctx.expanded.get(parent)?.items.forEach(row=>{if(row.dir)collapse(row.id)});
      ctx.expanded.delete(parent);
    };
    collapse(id);drawCleanup();return;
  }
  const list=id?ctx.expanded.get(id):ctx.root;
  const data=await call('cleanupPage',{...cleanArgs(ctx),parent:treeMode()?id:null,offset:more?list.items.length:0});
  if(cleanList!==ctx||!ctx.root)return;
  if(more)list.items.push(...data.items);else ctx.expanded.set(id,data);
  drawCleanup();
}

async function reviewCleanup(ctx,permanent,offset,source,task){
  if(!ctx.root||ctx!==cleanList||source&&(!source.isConnected||!$('dialog').open))return;
  if(!ctx.summary.count){$('dialog').close();return}
  const data=await call('cleanupReview',{...cleanArgs(ctx),offset});
  // An edit queued during review makes the incoming preview obsolete even
  // before the server sees the edit and increments the selection revision.
  if(ctx!==cleanList||!ctx.root||ctx.queue!==task)return;
  if(source?!source.isConnected||!$('dialog').open:$('dialog').open)return;
  review(data.items,permanent,ctx.generation,{...cleanArgs(ctx),...data,count:data.summary.count});
}

function changeReview(source,offset,exclude){
  // Disable confirmation synchronously. An exclusion may still be travelling
  // to the host when a second click lands on the old confirmation button.
  for(const control of $$('dialog button:not([data-act=close])'))control.disabled=true;
  const permanent=reviewPermanent;
  const task=cleanTask(async ctx=>{
    if(exclude!==undefined)await editCleanup(ctx,exclude,false);
    await reviewCleanup(ctx,permanent,offset,source,task);
  });
  return task;
}
