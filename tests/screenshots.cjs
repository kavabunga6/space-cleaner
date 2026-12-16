// Run from the repository root with Node.js, Playwright and Edge.
// node tests/screenshots.cjs [--en] [--cleanup-only]
// The real application UI receives synthetic data, with no system integration.
const fs = require('node:fs');
const assert = require('node:assert/strict');
const { chromium } = require('playwright');
const read = file => fs.readFileSync('ui/' + file, 'utf8');
const html = read('index.html')
  .replace('/* STYLE */', () => read('style.css'))
  .replace('<!-- LOGO -->', () => read('mark.svg'))
  .replace('/* I18N */', () => read('i18n.js'))
  .replace('/* APP */', () => read('app.js'))
  .replace('/* CLEANUP */', () => read('cleanup.js'))
  .replace('/* SYSTEM */', () => read('windows.js'));

const english = process.argv.includes('--en');
const cleanupOnly = process.argv.includes('--cleanup-only');
const output = english ? 'docs/screenshots/en' : 'docs/screenshots';

function demo(english) {
  const label = (ru, en) => english ? en : ru;
  const gb = n => Math.round(n * 1024 ** 3);
  const drives = [
    { path: 'C:\\', label: label('Система', 'System'), total: gb(476), free: gb(120), fs: 'NTFS', system: true },
    { path: 'E:\\', label: label('Архив', 'Archive'), total: gb(931), free: gb(573), fs: 'NTFS', system: false }
  ];
  const types = Object.entries({
    apps: 108, video: 84, archives: 54, images: 38, documents: 27, audio: 18, other: 27
  }).map(([key, size]) => ({ key, size: gb(size) }));

  let next = 0;
  function branch(name, size, files, children = []) {
    return {
      id: next++, name, path: name, dir: true, size: gb(size), files,
      children: children.map(([child, n, count, more]) => branch(child, n, count, more))
    };
  }
  const root = branch('C:\\', 356, 986740, [
    [label('Медиатека', 'Media'), 124, 18842, [
      [label('Видеопроекты', 'Video projects'), 68, 1285, [
        [label('Исходники', 'Footage'), 37],
        [label('Монтаж', 'Edits'), 21],
        [label('Экспорт', 'Exports'), 10]
      ]],
      [label('Фотографии', 'Photos'), 32, 12342, [['2025', 14], ['2024', 9], ['2023', 6], [label('Панорамы', 'Panoramas'), 3]]],
      [label('Музыка', 'Music'), 18, 4342, [
        [label('Альбомы', 'Albums'), 12],
        [label('Записи', 'Recordings'), 6]
      ]],
      [label('Графика', 'Graphics'), 6, 873, [
        [label('Текстуры', 'Textures'), 4],
        [label('Иконки', 'Icons'), 2]
      ]]
    ]],
    ['Program Files', 82, 283614, [
      ['FrameMill', 27, 24781, [['Assets', 18], ['Tools', 6], ['Fonts', 3]]],
      ['Orbit CAD', 19, 18324, [['Library', 11], ['Content', 8]]],
      ['Northwave', 14], ['Pine Office', 10], ['ArcLight', 7], ['Ink Studio', 5]
    ]],
    [label('Проекты', 'Projects'), 56, 117652, [
      [label('Дизайн', 'Design'), 28, 41372, [
        [label('Макеты', 'Layouts'), 16],
        [label('Шрифты', 'Fonts'), 7],
        [label('Обложки', 'Covers'), 5]
      ]],
      [label('Разработка', 'Development'), 15], [label('Ресурсы', 'Assets'), 9], [label('Презентации', 'Presentations'), 4]
    ]],
    ['Windows', 39, 389516, [['WinSxS', 16], ['System32', 11], ['Installer', 8], ['Fonts', 4]]],
    [label('Загрузки', 'Downloads'), 29, 2158, [
      [label('Образы', 'Disk images'), 17],
      [label('Архивы', 'Archives'), 8],
      [label('Установщики', 'Installers'), 4]
    ]],
    [label('Документы', 'Documents'), 16, 27545, [
      [label('Книги', 'Books'), 9],
      [label('Чертежи', 'Drawings'), 5],
      [label('Отчёты', 'Reports'), 2]
    ]],
    ['ProgramData', 10, 147413, [['Package Cache', 7], ['Logs', 3]]]
  ]);
  const downloads = label('Загрузки', 'Downloads');
  const images = downloads + label('\\Образы', '\\Disk images');
  const series = (path, count, size) => Array.from({length: count}, (_, i) =>
    [path + (i + 1) + '.mov', size / count, '2025-08-03']);
  const large = [
    [label('Медиатека\\Видеопроекты\\Таймлапс_4K.mov', 'Media\\Video projects\\TimeLapse_4K.mov'), 12.8, '2025-08-19'],
    [images + '\\StudioPack.iso', 9.6, '2025-04-23'],
    [label('Медиатека\\Фотографии\\Панорамы_2024.zip', 'Media\\Photos\\Panoramas_2024.zip'), 7.3, '2025-01-11'],
    [label('Загрузки\\Архивы\\Textures_HD.7z', 'Downloads\\Archives\\Textures_HD.7z'), 5.2, '2025-07-14'],
    [label('Медиатека\\Видеопроекты\\Фестиваль.mp4', 'Media\\Video projects\\Festival.mp4'), 4.7, '2025-06-08'],
    [label('Загрузки\\Установщики\\OrbitCAD_Setup.exe', 'Downloads\\Installers\\OrbitCAD_Setup.exe'), 3.4, '2025-02-26'],
    [label('Медиатека\\Музыка\\Записи\\Концерт.wav', 'Media\\Music\\Recordings\\LiveShow.wav'), 2.9, '2025-05-04'],
    [label('Медиатека\\Графика\\Плакат.psd', 'Media\\Graphics\\Poster.psd'), 1.6, '2025-03-17'],
    [images + '\\SoundLibrary.iso', 1.4, '2025-05-07'],
    [images + '\\CreativeTools.iso', 1.2, '2025-02-24'],
    ...series(label('Медиатека\\Видеопроекты\\Исходники\\Сцена_', 'Media\\Video projects\\Footage\\Scene_'), 76, 29.1),
    ...series(label('Проекты\\Дизайн\\Макеты\\Демо_', 'Projects\\Design\\Layouts\\Demo_'), 48, 12.2),
    ...series(label('Проекты\\Ресурсы\\Фрагмент_', 'Projects\\Assets\\Clip_'), 12, 6)
  ].map(([relative, size, day]) => ({
    id: next++, name: relative.split('\\').pop(), size: gb(size), reason: 'large',
    path: 'C:\\' + relative, modified: Date.parse(day + 'T12:00:00Z') / 1000
  })).sort((a, b) => b.size - a.size);
  const sum = rows => rows.reduce((total, row) => total + row.size, 0);
  const stats = {
    types, bytes: root.size, files: root.files, dirs: 84692, skipped: 37,
    cleanCount: 1238, cleanBytes: gb(6.7), largeCount: large.length, largeBytes: sum(large),
    oldCount: 2846, oldBytes: gb(42.8)
  };
  // Both views, folder totals and the selection bar use the same synthetic files.
  const folders = new Map(), children = new Map([[0, []]]), chosen = new Set();
  for (const file of large) {
    let parent = 0, path = 'C:';
    for (const name of file.path.split('\\').slice(1, -1)) {
      path += '\\' + name;
      if (!folders.has(path)) {
        const folder = {id: next++, name, path, dir: true, files: 0, size: 0};
        folders.set(path, folder);
        children.get(parent).push(folder);
        children.set(folder.id, []);
      }
      const folder = folders.get(path);
      folder.files++;
      folder.size += file.size;
      parent = folder.id;
    }
    children.get(parent).push(file);
  }
  function cleanup(cmd, args) {
    if (cmd === 'cleanupOpen') chosen.clear();
    const matches = args.mode === 'large' ? large : [];
    if (cmd === 'cleanupSelect') {
      const toggle = id => children.has(id) ? children.get(id).forEach(row => toggle(row.id)) :
        args.checked ? chosen.add(id) : chosen.delete(id);
      toggle(args.id);
    }
    const count = id => children.has(id) ? children.get(id).reduce((n, row) => n + count(row.id), 0) : Number(chosen.has(id));
    const total = stats[args.mode + 'Count'];
    const summary = {count: chosen.size, size: sum(matches.filter(row => chosen.has(row.id))),
      available: total, total, bytes: stats[args.mode + 'Bytes'], revision: 0};
    if (cmd === 'cleanupSelect') return {summary, parents: [...children.keys()].map(id => ({id, chosen: count(id)}))};
    const rows = args.parent == null ? matches : children.get(args.parent).sort((a,b) => b.size - a.size);
    return {summary, total: rows.length, items: rows.slice(0, 120).map(row =>
      ({...row, available: row.files || 1, chosen: count(row.id)}))};
  }
  const programs = [
    ['FrameMill Studio', 'FrameMill Labs', '5.4.2', '2025-05-16', 27],
    ['Orbit CAD', 'Orbit Design', '12.3.0', '2025-02-26', 19],
    ['Northwave Audio', 'Northwave Tools', '8.1.4', '2025-04-02', 14, 'settings'],
    ['Pine Office', 'Pine Systems', '4.2.0', '2025-08-20', 10],
    ['ArcLight Render', 'ArcLight Graphics', '2.7.1', '2025-03-14', 7],
    ['Ink Studio', 'Ink Creative', '6.5.0', '2025-07-24', 5],
    ['Bluepeak Sync', 'Bluepeak Software', '3.2.6', '2025-05-05', 1.8, 'settings'],
    ['Quill Notes', 'Quill Works', '1.8.2', '2025-06-29', 0.62],
    ['VectorZip', 'Vector Utilities', '9.0.3', '2025-08-03', 0.31]
  ].map(([name, publisher, version, installed, size, method = 'exe'], i) =>
    ({ id: String(i), name, publisher, version, installed, size: gb(size), method }));
  const files = label('Файлы', 'Files');
  const both = label('Файлы и папки', 'Files and folders');
  const menu = [
    [label('Открыть в PixelPad', 'Open with PixelPad'), 'PixelPad\\editor.exe', files, 'broken'],
    [label('Сжать в QuickPack', 'Compress with QuickPack'), 'QuickPack\\pack.exe', both, 'broken'],
    [label('Синхронизация Bluepeak', 'Sync with Bluepeak'), 'Bluepeak\\sync.dll', label('Папки', 'Folders'), 'disabled'],
    [label('Просмотр в ArcLight', 'Preview in ArcLight'), 'ArcLight\\preview.dll', files, 'unknown'],
    [label('Добавить в архив', 'Add to archive'), 'VectorZip\\zip.dll', both, 'ok'],
    [label('Открыть в Ink Studio', 'Open with Ink Studio'), 'Ink Studio\\ink.exe', files, 'ok'],
    [label('Отправить в Quill Notes', 'Send to Quill Notes'), 'Quill\\notes.exe', files, 'ok'],
    [label('Создать проект Orbit', 'New Orbit project'), 'Orbit CAD\\orbit.exe', label('Фон папки', 'Folder background'), 'ok']
  ].map(([name, path, scope, state], i) => ({
    id: String(i), name, target: 'C:\\Program Files\\' + path, scope, state,
    canToggle: true, canRemove: true
  }));

  window.ipc = { postMessage(payload) {
    const { seq, cmd, args } = JSON.parse(payload);
    if (['cleanupOpen', 'cleanupPage', 'cleanupSelect'].includes(cmd)) {
      queueMicrotask(() => window.receive(seq, cleanup(cmd, args)));
      return;
    }
    const parent = args.parent === 0 ? root : root.children.find(r => r.id === args.parent);
    const values = {
      init: { platform: 'windows', drives, settings: { motion: false, auto: true } },
      scan: { stats, generation: 1, ms: 12640 }, drives, programs, menu, backups: [],
      list: parent && { ancestors: parent === root ? [root] : [root, parent],
        items: parent.children, branches: parent.children, total: parent.children.length },
      cleanupClose: null,
      search: args.mode === 'large' ? { items: large, total: stats.largeCount } : { items: [], total: 0 }
    };
    if (!Object.hasOwn(values, cmd)) throw new Error('Unexpected request ' + cmd);
    queueMicrotask(() => window.receive(seq, values[cmd]));
  }};
}

async function capture() {
  const browser = await chromium.launch({ channel: process.env.BROWSER_CHANNEL || 'msedge' });
  try {
    fs.mkdirSync(output, { recursive: true });
    const page = await browser.newPage({
      viewport: { width: 1376, height: 900 }, deviceScaleFactor: 1.5,
      locale: english ? 'en-US' : 'ru-RU', timezoneId: 'UTC', reducedMotion: 'reduce', offline: true
    });
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    await page.evaluate(demo, english);
    await page.setContent(html);
    await page.evaluate(() => document.fonts.ready);

    async function shot(name, row) {
      await page.mouse.move(0, 0);
      // Fit the visible rows without cropping or modifying the application UI.
      const height = await page.locator(row).last().evaluate(el => {
        const panel = el.closest('#list,#sys-list');
        return Math.ceil(innerHeight + el.getBoundingClientRect().bottom - panel.getBoundingClientRect().bottom);
      });
      await page.setViewportSize({ width: 1376, height });
      const issues = await page.evaluate(english => {
        const problems = [];
        if (document.documentElement.lang !== (english ? 'en' : 'ru')) problems.push('unexpected locale');
        if (english && /\p{Script=Cyrillic}/u.test(document.body.innerText)) problems.push('untranslated text');
        for (const group of document.querySelectorAll('header .actions,.toolbar,.view-switch,.suggestions,#menu-selection,.entry-actions')) {
          const controls = [...group.querySelectorAll(':scope > button,:scope > .select,:scope > .search,:scope > .view-switch')]
            .map(el => el.getBoundingClientRect()).filter(r => r.width);
          if (controls.some(r => Math.abs(r.top - controls[0].top) > 1 || Math.abs(r.bottom - controls[0].bottom) > 1)) {
            problems.push(group.className);
          }
        }
        if (!document.querySelector('#toast').hidden) problems.push('unexpected notification');
        return problems;
      }, english);
      assert.deepEqual([...errors, ...issues], []);
      await page.screenshot({path: `${output}/${name}.png`, animations: 'disabled'});
      console.log(name, page.viewportSize());
    }
    if (!cleanupOnly) {
      await page.locator('[data-act=expand]').first().click();
      await page.waitForSelector('.children .row');
      await shot('analysis', '.row');
    }
    await page.click('nav [data-key=clean]');
    await page.click('[data-key=large]');
    await page.waitForSelector('.cleanup .row');
    for (const i of [1, 3, 5]) await page.locator('.row input').nth(i).check();
    await shot('cleanup', '.row:nth-child(-n+8)');
    await page.click('[data-act=cleanView][data-key=tree]');
    const downloads = page.locator('.by-folder .row').filter({ hasText: english ? 'Downloads' : 'Загрузки' });
    await downloads.locator('.filename').click();
    await page.locator('.children .row .filename').first().click();
    await page.waitForSelector('.children .children .row');
    await downloads.locator('input').check();
    await page.waitForSelector('.children .children .row input:checked');
    assert.equal(await page.locator('.children .children .row input:checked').count(), 3);
    await shot('cleanup-tree', '.row');
    if (cleanupOnly) return;
    await page.click('nav [data-key=programs]');
    await shot('programs', '#sys-list .sys-row');
    await page.click('nav [data-key=menu]');
    for (const i of [0, 1]) await page.locator('[data-menu-id]').nth(i).check();
    await shot('menu', '#sys-list .sys-row');
  } finally {
    await browser.close();
  }
}
capture().catch(error => { console.error(error); process.exitCode = 1; });
