// Run from the project directory with Node + Playwright and a local Edge browser.
// Mock the IPC boundary: no scan, registry changes, or shell calls in these tests.
const { chromium } = require('playwright');
const fs = require('node:fs');
const assert = require('node:assert/strict');
const read = file=>fs.readFileSync('ui/'+file,'utf8');
const html=read('index.html').replace('/* STYLE */',()=>read('style.css'))
  .replace('<!-- LOGO -->',()=>read('mark.svg')).replace('/* I18N */',()=>read('i18n.js'))
  .replace('/* APP */',()=>read('app.js'));
fs.mkdirSync('test-results',{recursive:true});

function installMock(platform){
  const win=platform==='windows';
  const home=win?null:platform==='macos'?'/Users/Test':'/home/test';
  window.calls=[];
  const gb=1024**3;
  const drives=['C','D'].map((l,i)=>({path:l+':\\',label:'',total:(i?992:476)*gb,free:(i?382:76)*gb,fs:'NTFS',system:!i}));
  if(win&&innerWidth===790)drives[0].binLimit=8*gb;
  if(!win)drives.splice(0,2,{path:'/',label:'Системный диск',fs:platform==='macos'?'APFS':'EXT4',free:55*gb,total:455*gb,system:true},{path:'/media/Длинное имя диска',label:'Длинное имя диска',fs:'EXT4',free:100*gb,total:350*gb});
  const types=['apps','video','archives','images','documents','audio','other'].map((key,i)=>({key,size:[126,90,52,48,32,14,38][i]*gb,count:100}));
  const stats={types,files:1675501,dirs:348608,bytes:400*gb,skipped:312,cleanCount:560,cleanBytes:3*gb,largeCount:320,largeBytes:54*gb,oldCount:1477,oldBytes:135*gb};
  let id=0;
  const table=new Map();
  function make(name,size,depth,path){
    const row={name,size:Math.round(size),dir:!!depth,id:++id,path:path+name,modified:1777000010,files:Math.round(size/146371),children:[]};
    table.set(row.id,row);
    const sub=[.5,.21,.13,.09,.04,.03];
    if(depth)row.children=sub.map((s,i)=>make('Длинное название подкаталога '+i,s*size,depth-1,row.path+'\\'));
    return row;
  }
  const names=['Users','Program Files','Windows','Games','Program Files (x86)','ProgramData','NVIDIA','Drivers','Downloads','pagefile.sys','install.log'];
  const root={name:'C:\\',path:'C:\\',id:0,size:400*gb,children:names.map((name,i)=>make(name,[132,84,66,43,33,19,10,6,4,2,1][i]*gb,i<9?2:0,'C:\\'))};
  table.set(0,root);
  if(!win){
    const labels=['Desktop','Documents','Music','Downloads','Library','Images','Projects','Games','Films','music.mp3','Readme.txt'];
    root.name=root.path=home;
    root.children.forEach((r,i)=>{r.name=labels[i];r.path=home+'/'+r.name});
  }
  const items=Array.from(table.values());
  const programs=names.map((name,i)=>({id:String(i),name:i===1?'Программа с очень длинным названием для проверки границ':name,publisher:'Издатель',version:'1.2.3',installed:'2026-03-16',size:1024**3,method:i%2?'exe':'settings',target:'C:\\Uninstall.exe'}));
  const menu=programs.map((p,i)=>({...p,canToggle:true,canRemove:true,scope:'Для файлов и папок',state:['broken','ok','unknown','disabled'][i%4],detail:'Файл не найден',registry:'HKCU\\Example',kind:'command'}));
  window.removeRegistration=id=>{
    const index=programs.findIndex(r=>r.id===id);
    if(index>=0)programs.splice(index,1);
  };
  window.ipc={postMessage:payload=>{
    const {seq,cmd,args}=JSON.parse(payload);
    window.calls.push({cmd,args});
    if(cmd==='uninstall'){
      // Simulate one silent uninstaller, others keep their entry until Windows changes it.
      if(args.id==='3')window.removeRegistration('3');
      setTimeout(()=>window.receive(seq,'Удаление запущено. Список обновится автоматически.'),4);
      return;
    }
    const parent=table.get(args.parent);
    const found=items.filter(t=>!t.dir&&t.name.toLowerCase().includes((args.query||'').toLowerCase())).map(t=>({...t,reason:'temp'}));
    const result={stats,generation:2,current:args.current,ms:126,remaining:0,error:''};
    const data={save:null,refresh:result,trash:result,deleteFiles:result,backups:[{...menu[0],id:'backup'}],toggleMenu:'Готово',removeMenu:'Готово',restoreMenu:'Готово',init:{platform,home,settings:{motion:false,auto:true},drives,version:'test'},scan:{generation:1,stats,ms:17530},drives,programs,menu,
      list:parent&&{ancestors:[root,...(parent.id?[parent]:[])],branches:parent.children,items:parent.children,total:parent.children.length},
      search:{total:found.length,items:found.slice(args.offset||0,(args.offset||0)+120)}};
    if(!(cmd in data)) throw new Error('Unexpected request '+cmd);
    if(cmd==='init' && window.savedLanguage)data.init.settings.language=window.savedLanguage;
    const reply=structuredClone(data[cmd]);
    setTimeout(()=>window.receive(seq,reply),cmd==='programs'&&window.delayInventory?350:4);
  }};
}

async function test(){
  const browser=await chromium.launch({channel:process.env.BROWSER_CHANNEL||'msedge',headless:true});
  try {
    // The stored preference must reach the native host before the first scan.
    for (const [locale,saved,expected] of [['fr-FR','system','en'],['en-US','ru','ru'],['ru-RU','en','en']]) {
      const p=await browser.newPage({locale});
      await p.evaluate(installMock,'linux');
      await p.evaluate(value=>window.savedLanguage=value,saved);
      await p.setContent(html.replace('/* SYSTEM */',''));
      await p.waitForSelector('.row',{timeout:4000});
      assert.equal(await p.locator('html').getAttribute('lang'),expected);
      assert.equal(await p.evaluate(()=>window.calls.find(c=>c.cmd==='scan').args.lang),expected);
      assert.equal(await p.evaluate(()=>tr('select','Отчёт {0}')),expected==='en'?'Select Отчёт {0}':'Выбрать Отчёт {0}');
      await p.close();
    }
    for(const lang of ['ru','en']) for(const [width,height,scale,platform='windows'] of [[1340,854,1],[790,520,1],[1072,680,1.25],[900,665,1],[630,455,1],[1340,854,1,'macos'],[790,520,1,'linux'],[1072,680,1.25,'linux']]) {
      const p=await browser.newPage({viewport:{width,height},locale:lang==='ru'?'ru-RU':'en-US'});
      p.setDefaultTimeout(4000);
      const errors=[];
      p.on('pageerror',e=>errors.push(String(e)));
      await p.evaluate(installMock,platform);
      await p.setContent(html.replace('/* SYSTEM */',()=>platform==='windows'?read('windows.js'):''));
      await p.waitForSelector('.row');
      await p.evaluate(scale=>{document.documentElement.style.fontSize=14*scale+'px';return document.fonts.ready},scale);
      const shot=async label=>{
        const metrics=await p.evaluate(()=>{
          const visible=el=>el.getBoundingClientRect().width>0;
          const problems=[];
          const rect=el=>el.getBoundingClientRect();
          for(const row of document.querySelectorAll('header .actions,.toolbar,.suggestions,dialog .actions,.entry-actions,#menu-selection,.remove-modes')){
            const controls=[...row.querySelectorAll(':scope > button,:scope > .search,:scope > .select')].filter(visible);
            for(const r of controls.map(rect)){
              const a=rect(controls[0]);
              if(Math.abs(r.y-a.y)>1||Math.abs(r.bottom-a.bottom)>1)problems.push('staggered: '+row.className);
            }
          }
          const setting=document.querySelector('dialog[open] .language select');
          if(setting){
            const style=getComputedStyle(setting);
            const svg=setting.nextElementSibling;
            if(rect(svg).right>rect(setting).right-9 || parseFloat(style.paddingRight)<rect(svg).width+18)
              problems.push('language arrow spacing');
            const switches=[...document.querySelectorAll('.toggle input')];
            if(switches.some(toggle=>Math.abs(rect(toggle).right-rect(setting).right)>1))
              problems.push('language control alignment');
          }
          const headers=[...document.querySelectorAll('.tree-head>span')];
          const cells=[...(document.querySelector('.row,.sys-row:not(.tree-head)')?.children||[])];
          if(headers.length&&cells.length){
            const offset=document.querySelector('.cleanup')?1:0;
            headers.slice(1).forEach((el,i)=>{
              const cell=cells[i+1+offset];
              if(visible(el)&&cell&&Math.abs(rect(el).x-rect(cell).x)>1)problems.push('column '+el.innerText+' '+rect(el).x+' vs '+rect(cell).x);
            });
          }
          for(const el of document.querySelectorAll('body,main,.toolbar,.summary,.system,.sys-row,.row,nav button,header .btn,.suggestions .panel,.tabs,.map,.layout,.tree-head,#selection, .status, aside, dialog,.toggle,.actions')) {
            if(visible(el)&&el.scrollWidth>el.clientWidth+1)problems.push('overflow '+el.className+' '+el.scrollWidth+' / '+el.clientWidth);
          }
          if(!document.querySelector('#toast').hidden&&document.querySelector('#toast').classList.contains('error')) problems.push('error toast: '+document.querySelector('#toast').innerText);
          return [...new Set(problems)];
        });
        if(metrics.length)errors.push([label,metrics]);
        if(label==='analysis'||[1340,790,1072].includes(width))await p.screenshot({path:'test-results/'+(lang==='en'?'en-':'')+platform+'-'+width+'-'+label+'.png'});
      };
      assert.equal(await p.locator('nav [data-act=page]').count(),platform==='windows'?4:2);
      if(platform!=='windows')assert.doesNotMatch(await p.locator('body').innerText(),/Windows|Проводник|Контекстное меню/);
      assert.equal(await p.locator('html').getAttribute('lang'),lang);
      assert.equal(await p.locator('h1').innerText(),lang==='en'?'Disk usage':'Анализ диска');
      await shot('analysis');
      await p.locator('.row input').first().check();
      await p.click('[data-act=settings]');
      await shot('settings');
      const select='[data-setting=language]';
      assert.equal(await p.locator(select).inputValue(),'system');
      await p.selectOption(select,lang==='ru'?'en':'ru');
      await p.waitForFunction(lang=>document.documentElement.lang!==lang,lang);
      assert.equal(await p.locator('dialog h2').innerText(),lang==='ru'?'Settings':'Настройки');
      assert.equal(await p.evaluate(()=>window.calls.find(r=>r.cmd==='save').args.language),lang==='ru'?'en':'ru');
      await p.selectOption(select,'system');
      await p.waitForFunction(lang=>document.documentElement.lang===lang,lang);
      await p.click('dialog [data-act=close]');
      await p.waitForSelector('.row');
      assert.equal(await p.locator('.row input').first().isChecked(),true);
      await p.click('[data-act=resetSelection]');
      await p.locator('[data-act=expand]').first().click();
      await p.waitForSelector('.children .row');
      await shot('nested');
      await p.locator('.children [data-act=enter]').first().click();
      await p.waitForSelector('#crumbs [data-act=back]');
      const before=await p.locator('#crumbs').innerText();
      await p.click('.toolbar [data-act=refreshFolder]');
      await p.waitForFunction(()=>window.calls.some(r=>r.cmd==='refresh')&&!document.body.classList.contains('working'));
      assert.equal(await p.locator('#crumbs').innerText(),before);
      assert.equal(await p.evaluate(()=>window.calls.find(r=>r.cmd==='refresh').args.id>0),true);
      await p.click('#crumbs [data-act=back]');
      await p.waitForSelector('#crumbs > svg:first-child');
      await p.fill('input[type=search]','несуществующее слово');
      await p.waitForSelector('#list .empty');
      await p.keyboard.press('Escape');
      await p.waitForSelector('.row');
      await p.click('nav [data-key=clean]');
      await p.waitForSelector('.cleanup .row');
      await p.locator('.row input').first().check();
      await shot('cleanup');
      const longPath='Каталог/'.repeat(28)+'📷'.repeat(116)+' & backup.tmp';
      await p.evaluate(path=>{review([{...selected.values().next().value,path,name:path.split('/').at(-1)}])},longPath);
      assert.match(await p.locator('.review strong').textContent(),/….*backup\.tmp$/u);
      assert.ok(await p.locator('.review div').evaluate(el=>{
        const [name,size,remove]=[...el.children].map(c=>c.getBoundingClientRect());
        const center=r=>(r.top+r.bottom)/2;
        return Math.abs(center(size)-center(remove))<=1&&Math.abs(center(name)-center(remove))<=1
          && remove.bottom<=el.parentElement.getBoundingClientRect().bottom+1;
      }));
      assert.equal(await p.locator('.review span').first().textContent(),longPath);
      assert.ok(await p.locator('.review').evaluate(el=>el.scrollWidth<=el.clientWidth+1));
      await shot('long-review');
      // While the confirmation is open, compacting the index can reuse its IDs.
      // Changing mode must not associate the old selection with a new scan.
      await p.evaluate(()=>{generation++});
      await p.click('dialog [data-act=directMode]');
      await p.click('dialog [data-act=commit]');
      assert.equal(await p.evaluate(()=>window.calls.some(r=>['deleteFiles','trash'].includes(r.cmd))),false);
      assert.equal(await p.locator('#toast span').textContent(),await p.evaluate(()=>tr('staleSelection')));
      await p.click('#toast [data-act=dismiss]');
      assert.ok(await p.evaluate(async()=>{
        const n=pending.size;
        try {await call('search',{query:'Ж'.repeat(140000)});return false}
        catch(e){return pending.size===n&&e.message===tr('requestTooLong')}
      }));
      await p.click('[data-act=review]');
      await shot('review');
      assert.equal(await p.locator('dialog [data-act=commit]').isDisabled(),platform==='windows'&&width===790);
      await p.click('dialog [data-act=directMode]');
      await shot('permanent');
      assert.match(await p.locator('.notice').innerText(),lang==='en'?/cannot be undone/:/Отменить это действие нельзя/);
      await p.click('dialog [data-act=commit]');
      await p.waitForFunction(()=>window.calls.some(r=>r.cmd==='deleteFiles')&&!document.body.classList.contains('working'));
      assert.equal(await p.evaluate(()=>window.calls.filter(r=>r.cmd==='scan').length),1);
      assert.equal(await p.evaluate(()=>window.calls.filter(r=>r.cmd==='trash').length),0);
      if(platform==='windows'){
      await p.click('nav [data-key=programs]');
      await p.waitForSelector('#sort');
      await p.selectOption('#sort','date');
      await shot('programs');
      const apps=p.locator('#sys-list .sys-row');
      const removeProgram=name=>apps.filter({hasText:name}).locator('[data-act=uninstall]').click();
      const countPrograms=n=>p.waitForFunction(n=>document.querySelector('#count')?.textContent===String(n),n);
      await p.fill('.programs input[type=search]','Издатель');
      await removeProgram('Games');
      await shot('uninstall');
      assert.match(await p.locator('dialog').innerText(),lang==='en'?/without any further prompts/:/без дополнительных окон/);
      const scroll=await p.locator('#sys-list').evaluate(el=>el.scrollTop);
      await p.click('dialog [data-act=agree]');
      await countPrograms(10);
      assert.equal(await apps.filter({hasText:'Games'}).count(),0);
      assert.equal(await p.locator('.programs input[type=search]').inputValue(),'Издатель');
      assert.equal(await p.locator('#sort').inputValue(),'date');
      assert.equal(await p.locator('#sys-list').evaluate(el=>el.scrollTop),scroll);
      if(width===1340){
        // A launcher returning successfully does not imply removal.
        await removeProgram('ProgramData');
        await p.click('dialog [data-act=agree]');
        await p.waitForFunction(()=>window.calls.filter(r=>r.cmd==='programs').length>=3);
        assert.equal(await apps.filter({hasText:'ProgramData'}).count(),1);
        // Simulate the later registry notification without a focus change.
        await p.evaluate(()=>{window.removeRegistration('5');window.programsChanged();window.programsChanged()});
        await countPrograms(9);
        assert.equal(await apps.filter({hasText:'ProgramData'}).count(),0);
        // Registry changes cannot retarget the action in an open dialog.
        await apps.filter({hasText:'Downloads'}).locator('.sys-label').click();
        await p.evaluate(()=>{window.removeRegistration('4');window.programsChanged()});
        await p.click('dialog [data-act=uninstall]');
        await p.waitForFunction(()=>window.calls.some(r=>r.cmd==='uninstall'&&r.args.id==='8'));
        await countPrograms(8);
        await p.evaluate(()=>{window.removeRegistration('8');window.dispatchEvent(new Event('focus'))});
        await countPrograms(7);
        // A late background response must not overwrite the next page.
        await p.evaluate(()=>{
          window.reads=window.calls.filter(r=>r.cmd==='programs').length;
          window.delayInventory=true;window.removeRegistration('0');window.programsChanged();
        });
        await p.waitForFunction(()=>window.calls.filter(r=>r.cmd==='programs').length>window.reads);
      }
      await p.click('nav [data-key=menu]');
      await p.waitForSelector('.tabs');
      await shot('menu');
      await p.click('.tabs [data-key=broken]');
      await p.click('.sys-label');
      await shot('details');
      await p.click('dialog [data-act=change]');
      await p.click('dialog [data-act=agree]');
      await p.waitForFunction(()=>window.calls.some(r=>r.cmd==='toggleMenu'&&r.args.disabled));
      await p.click('#selectMenu');
      await shot('selected');
      await p.click('[data-act=removeSelected]');
      await shot('remove');
      await p.click('dialog [data-act=close]');
      assert.equal(await p.evaluate(()=>window.calls.some(r=>r.cmd==='removeMenu')),false);
      await p.click('[data-act=removeSelected]');
      await p.click('dialog [data-act=agree]');
      await p.waitForFunction(()=>window.calls.filter(r=>r.cmd==='removeMenu').length===3);
      await p.click('.tabs [data-key=all]');
      await p.click('#selectMenu');
      await shot('all');
      await p.click('[data-act=enableSelected]');
      await p.click('dialog [data-act=agree]');
      await p.waitForFunction(()=>window.calls.filter(r=>r.cmd==='toggleMenu'&&!r.args.disabled).length===2);
      await p.click('#selectMenu');
      await p.click('[data-act=disableSelected]');
      await p.click('dialog [data-act=agree]');
      await p.waitForFunction(()=>window.calls.filter(r=>r.cmd==='toggleMenu'&&r.args.disabled).length===10);
      await p.click('.tabs [data-key=removed]');
      await p.click('[data-act=restoreMenu]');
      await p.click('dialog [data-act=agree]');
      await p.waitForFunction(()=>window.calls.some(r=>r.cmd==='restoreMenu'));
      }
      await p.close();
      console.log(lang,platform,width,JSON.stringify(errors));
      if(errors.length)process.exitCode=1;
    }
  }finally{await browser.close()}
}
test().catch(e=>{console.error(e);process.exitCode=1})
