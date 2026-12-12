// Run from the repository root with Node.js, Playwright and Edge.
// The real application UI receives synthetic data, with no system integration.
const fs = require('node:fs');
const assert = require('node:assert/strict');
const { chromium } = require('playwright');
const read = file => fs.readFileSync('ui/' + file, 'utf8');
const html = read('index.html')
  .replace('/* STYLE */', () => read('style.css'))
  .replace('<!-- LOGO -->', () => read('mark.svg'))
  .replace('/* APP */', () => read('app.js'))
  .replace('/* SYSTEM */', () => read('windows.js'));

function demo() {
  const gb = n => Math.round(n * 1024 ** 3);
  const drives = [
    { path: 'C:\\', label: 'Система', total: gb(476), free: gb(120), fs: 'NTFS', system: true },
    { path: 'E:\\', label: 'Архив', total: gb(931), free: gb(573), fs: 'NTFS', system: false }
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
    ['Медиатека', 124, 18842, [
      ['Видеопроекты', 68, 1285, [['Исходники', 37], ['Монтаж', 21], ['Экспорт', 10]]],
      ['Фотографии', 32, 12342, [['2025', 14], ['2024', 9], ['2023', 6], ['Панорамы', 3]]],
      ['Музыка', 18, 4342, [['Альбомы', 12], ['Записи', 6]]],
      ['Графика', 6, 873, [['Текстуры', 4], ['Иконки', 2]]]
    ]],
    ['Program Files', 82, 283614, [
      ['FrameMill', 27, 24781, [['Assets', 18], ['Tools', 6], ['Fonts', 3]]],
      ['Orbit CAD', 19, 18324, [['Library', 11], ['Content', 8]]],
      ['Northwave', 14], ['Pine Office', 10], ['ArcLight', 7], ['Ink Studio', 5]
    ]],
    ['Проекты', 56, 117652, [
      ['Дизайн', 28, 41372, [['Макеты', 16], ['Шрифты', 7], ['Обложки', 5]]],
      ['Разработка', 15], ['Ресурсы', 9], ['Презентации', 4]
    ]],
    ['Windows', 39, 389516, [['WinSxS', 16], ['System32', 11], ['Installer', 8], ['Fonts', 4]]],
    ['Загрузки', 29, 2158, [['Образы', 17], ['Архивы', 8], ['Установщики', 4]]],
    ['Документы', 16, 27545, [['Книги', 9], ['Чертежи', 5], ['Отчёты', 2]]],
    ['ProgramData', 10, 147413, [['Package Cache', 7], ['Logs', 3]]]
  ]);
  const stats = {
    types, bytes: root.size, files: root.files, dirs: 84692, skipped: 37,
    cleanCount: 1238, cleanBytes: gb(6.7), largeCount: 146, largeBytes: gb(97.4),
    oldCount: 2846, oldBytes: gb(42.8)
  };
  const large = [
    ['Медиатека\\Видеопроекты\\Таймлапс_4K.mov', 12.8, '2025-08-19'],
    ['Загрузки\\Образы\\StudioPack.iso', 9.6, '2025-04-23'],
    ['Медиатека\\Фотографии\\Панорамы_2024.zip', 7.3, '2025-01-11'],
    ['Загрузки\\Архивы\\Textures_HD.7z', 5.2, '2025-07-14'],
    ['Медиатека\\Видеопроекты\\Фестиваль.mp4', 4.7, '2025-06-08'],
    ['Загрузки\\Установщики\\OrbitCAD_Setup.exe', 3.4, '2025-02-26'],
    ['Медиатека\\Музыка\\Записи\\Концерт.wav', 2.9, '2025-05-04'],
    ['Медиатека\\Графика\\Плакат.psd', 1.6, '2025-03-17']
  ].map(([relative, size, day]) => ({
    id: next++, name: relative.split('\\').pop(), size: gb(size), reason: 'large',
    path: 'C:\\' + relative, modified: Date.parse(day + 'T12:00:00Z') / 1000
  }));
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
  const menu = [
    ['Открыть в PixelPad', 'PixelPad\\editor.exe', 'Файлы', 'broken'],
    ['Сжать в QuickPack', 'QuickPack\\pack.exe', 'Файлы и папки', 'broken'],
    ['Синхронизация Bluepeak', 'Bluepeak\\sync.dll', 'Папки', 'disabled'],
    ['Просмотр в ArcLight', 'ArcLight\\preview.dll', 'Файлы', 'unknown'],
    ['Добавить в архив', 'VectorZip\\zip.dll', 'Файлы и папки', 'ok'],
    ['Открыть в Ink Studio', 'Ink Studio\\ink.exe', 'Файлы', 'ok'],
    ['Отправить в Quill Notes', 'Quill\\notes.exe', 'Файлы', 'ok'],
    ['Создать проект Orbit', 'Orbit CAD\\orbit.exe', 'Фон папки', 'ok']
  ].map(([name, path, scope, state], i) => ({
    id: String(i), name, target: 'C:\\Program Files\\' + path, scope, state,
    canToggle: true, canRemove: true
  }));

  window.ipc = { postMessage(payload) {
    const { seq, cmd, args } = JSON.parse(payload);
    const parent = args.parent === 0 ? root : root.children.find(r => r.id === args.parent);
    const values = {
      init: { platform: 'windows', drives, settings: { motion: false, auto: true } },
      scan: { stats, generation: 1, ms: 12640 }, drives, programs, menu, backups: [],
      list: parent && { ancestors: parent === root ? [root] : [root, parent],
        items: parent.children, branches: parent.children, total: parent.children.length },
      search: args.mode === 'large' ? { items: large, total: stats.largeCount } : { items: [], total: 0 }
    };
    if (!Object.hasOwn(values, cmd)) throw new Error('Unexpected request ' + cmd);
    queueMicrotask(() => window.receive(seq, values[cmd]));
  }};
}

async function capture() {
  const browser = await chromium.launch({ channel: process.env.BROWSER_CHANNEL || 'msedge' });
  try {
    fs.mkdirSync('docs/screenshots', { recursive: true });
    const page = await browser.newPage({
      viewport: { width: 1376, height: 900 }, deviceScaleFactor: 1.5,
      locale: 'ru-RU', timezoneId: 'UTC', reducedMotion: 'reduce', offline: true
    });
    const errors = [];
    page.on('pageerror', e => errors.push(e.message));
    await page.evaluate(demo);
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
      const issues = await page.evaluate(() => {
        const problems = [];
        for (const group of document.querySelectorAll('header .actions,.toolbar,.suggestions,#menu-selection,.entry-actions')) {
          const controls = [...group.querySelectorAll(':scope > button,:scope > .select,:scope > .search')]
            .map(el => el.getBoundingClientRect()).filter(r => r.width);
          if (controls.some(r => Math.abs(r.top - controls[0].top) > 1 || Math.abs(r.bottom - controls[0].bottom) > 1)) {
            problems.push(group.className);
          }
        }
        if (!document.querySelector('#toast').hidden) problems.push('unexpected notification');
        return problems;
      });
      assert.deepEqual([...errors, ...issues], []);
      await page.screenshot({path: 'docs/screenshots/' + name + '.png', animations: 'disabled'});
      console.log(name, page.viewportSize());
    }
    await page.locator('[data-act=expand]').first().click();
    await page.waitForSelector('.children .row');
    await shot('analysis', '.row');
    await page.click('nav [data-key=clean]');
    await page.click('[data-key=large]');
    await page.waitForSelector('.cleanup .row');
    for (const i of [1, 3, 5]) await page.locator('.row input').nth(i).check();
    await shot('cleanup', '.row');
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
