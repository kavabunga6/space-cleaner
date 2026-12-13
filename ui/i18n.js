'use strict';

// Each key has a Russian and an English value. Only application text belongs here.
// Format placeholders once, so file names and paths are never translated.
const messages = {
  sections: ["Разделы", "Sections"],
  disks: ["Диски", "Drives"],
  refreshDrives: ["Обновить список дисков", "Refresh drives"],
  settings: ["Настройки", "Settings"],
  language: ["Язык", "Language"],
  systemLanguage: ["Как в системе", "System default"],
  scanHome: ["Анализ домашней папки при запуске", "Scan home folder on startup"],
  scanDrive: ["Анализ системного диска при запуске", "Scan system drive on startup"],
  motion: ["Анимации", "Animations"],
  settingsHelp: ["Индекс хранится в памяти до следующего сканирования или закрытия окна. Для поиска по всему индексу нажмите {0} + F.", "The index stays in memory until the next scan or until you close the window. Press {0} + F to search the entire index."],
  analysis: ["Анализ диска", "Disk usage"],
  cleanup: ["Очистка", "Cleanup"],
  programs: ["Программы", "Programs"],
  apps: ["Приложения", "Apps"],
  video: ["Видео", "Video"],
  archives: ["Архивы", "Archives"],
  images: ["Изображения", "Images"],
  documents: ["Документы", "Documents"],
  audio: ["Аудио", "Audio"],
  other: ["Другое", "Other"],
  temporary: ["Временные файлы", "Temporary files"],
  tempWindows: ["Кэш браузеров, временные файлы и файлы .tmp без изменений более 7 дней. Закройте связанные приложения перед очисткой.", "Browser cache, temporary files and .tmp files unchanged for over 7 days. Close the related apps before cleanup."],
  tempUnix: ["Кэш и временные файлы текущего пользователя без изменений более 7 дней. Закройте связанные приложения перед очисткой.", "Your cache and temporary files unchanged for over 7 days. Close the related apps before cleanup."],
  large: ["Крупные файлы", "Large files"],
  largeHelp: ["Файлы от 100 МБ. Проверьте содержимое перед перемещением в Корзину.", "Files of 100 MB or more. Check the contents before moving them to the trash."],
  old: ["Старые файлы", "Old files"],
  oldHelp: ["Файлы без изменений более года. Дата изменения не показывает, когда файл открывали.", "Files unchanged for over a year. The modified date does not tell you when a file was last opened."],
  browserCache: ["Кэш браузера", "Browser cache"],
  appCache: ["Кэш приложений", "App cache"],
  temporaryFile: ["Временный файл", "Temporary file"],
  over100: ["От 100 МБ", "100 MB or larger"],
  overYear: ["Более года", "Over a year"],
  close: ["Закрыть", "Close"],
  localDisk: ["Локальный диск", "Local disk"],
  drive: ["Диск", "Drive"],
  home: ["Домашняя папка", "Home folder"],
  free: ["Свободно", "Free"],
  scanning: ["Сканирование…", "Scanning…"],
  updated: ["Обновлено в {0}", "Updated at {0}"],
  scanned: ["Анализ завершён за {0} с", "Scanned in {0} s"],
  skipped: ["Пропущено", "Skipped"],
  scanStopped: ["Сканирование остановлено", "Scan stopped"],
  pickFirst: ["Выберите диск или папку для анализа", "Choose a drive or folder to scan"],
  choose: ["Выбрать папку", "Choose folder"],
  stop: ["Остановить", "Stop"],
  scan: ["Сканировать", "Scan"],
  refreshFolder: ["Обновить папку", "Refresh folder"],
  refresh: ["Обновить", "Refresh"],
  requestTooLong: ["Слишком длинный запрос. Сократите путь или текст поиска.", "Request too long. Shorten the path or search text."],
  staleSelection: ["Результаты изменились. Выберите объекты заново.", "The results have changed. Select the items again."],
  searchFiles: ["Поиск файлов", "Search files"],
  filters: ["Фильтры", "Filters"],
  name: ["Имя", "Name"],
  size: ["Размер", "Size"],
  share: ["Доля", "Share"],
  files: ["Файлов", "Files"],
  folders: ["Папок", "Folders"],
  noDrives: ["Нет доступных дисков", "No drives available"],
  processed: ["Обработано {0}", "Scanned {0}"],
  seconds: ["{0} с", "{0} s"],
  estimates: ["Предварительные размеры", "Size estimates"],
  startHint: ["Посмотрите, какие файлы и папки занимают больше всего места.", "See which files and folders take up the most space."],
  start: ["Начать анализ", "Start scan"],
  newScan: ["Начать новый анализ?", "Start a new scan?"],
  clearWarning: ["Текущий выбор будет сброшен. Файлы останутся на месте.", "This will clear your selection and leave your files in place."],
  continue: ["Продолжить", "Continue"],
  of: ["из", "of"],
  stats: ["Подробности анализа", "Scan details"],
  distribution: ["Доли типов файлов в найденном объёме. Серый участок справа — свободное место", "Space used by file type. Gray on the right indicates free space."],
  backToFolders: ["К папкам", "Back to folders"],
  search: ["Поиск", "Search"],
  up: ["На уровень выше", "Up one level"],
  folderPath: ["Путь к папке", "Folder path"],
  tree: ["Структура {0}", "{0} contents"],
  protected: ["Объект защищён", "Protected item"],
  protectedHint: ["Этот путь защищён от очистки", "This path is protected from cleanup"],
  select: ["Выбрать {0}", "Select {0}"],
  loading: ["Загрузка…", "Loading…"],
  emptyFolder: ["Папка пуста", "Empty folder"],
  noResults: ["Ничего не найдено", "No results"],
  collapse: ["Свернуть", "Collapse"],
  expand: ["Развернуть", "Expand"],
  actions: ["Действия", "Actions"],
  more: ["Показать ещё", "Show more"],
  clear: ["Снять выделение", "Clear selection"],
  selected: ["Выбрано {0}", "Selected {0}"],
  cleanSelection: ["Очистить…", "Clean up…"],
  selectShown: ["Выбрать показанные файлы", "Select displayed files"],
  category: ["Категория", "Category"],
  modified: ["Изменён", "Modified"],
  others: ["Прочие объекты", "Other items"],
  map: ["Карта диска", "Disk map"],
  mapGuide: ["Как читать карту", "How to read the map"],
  shrink: ["Свернуть карту", "Shrink map"],
  zoom: ["Увеличить карту", "Enlarge map"],
  spaceByFolder: ["Распределение объёма по папкам", "Space used by folder"],
  openFolder: ["Открыть папку", "Open folder"],
  reveal: ["Показать в {0}", "Show in {0}"],
  explorer: ["Проводнике", "File Explorer"],
  fileManager: ["файловом менеджере", "file manager"],
  details: ["Сведения", "Details"],
  trash: ["В Корзину", "Move to trash"],
  permanent: ["Удалить навсегда", "Delete permanently"],
  cancel: ["Отмена", "Cancel"],
  statsTitle: ["Результаты анализа", "Scan results"],
  path: ["Путь", "Path"],
  filesSize: ["Размер файлов", "Total file size"],
  time: ["Время", "Time"],
  ms: ["{0} мс", "{0} ms"],
  statsNote: ["Пропущены ссылки, точки подключения и недоступные объекты. Размеры логические. Жёсткие ссылки учитываются по каждому имени. Сжатие, системный резерв и недоступные данные влияют на занятое место.", "Links, mount points and inaccessible items are skipped. The scan reports logical sizes and counts each hard link separately. Compression, reserved space and inaccessible data affect actual disk usage."],
  mapNote: ["Цветная полоса распределяет занятое место пропорционально найденным типам файлов. Размер на карте — сумма доступных файлов.", "The colored bar shows how much space each file type uses. The map adds up the sizes of accessible files."],
  partialFolder: ["В папке есть пропущенные объекты. Обновите папку и проверьте доступ.", "Some items were skipped. Refresh the folder and check your permissions."],
  permanentNote: ["Файлы будут удалены без Корзины. Отменить это действие нельзя.", "Files will be deleted permanently, bypassing the trash. This cannot be undone."],
  verifyFolder: ["Перед удалением проверим каждую папку. Если состав изменился, пропустим её.", "Each folder will be checked before deletion. Folders whose contents have changed will be skipped."],
  trashOff: ["На диске отключена Корзина. Для удаления без восстановления выберите «Навсегда».", "The Recycle Bin is disabled on this drive. Choose “Permanently” to delete without recovery."],
  overLimit: ["Размер объекта превышает заданный лимит Корзины ({0}). Уберите его из списка или выберите «Навсегда».", "An item exceeds the Recycle Bin limit ({0}). Remove it from the list or choose “Permanently”."],
  sumLimit: ["Сумма превышает лимит Корзины ({0}). Старые объекты в Корзине могут быть вытеснены.", "The total exceeds the Recycle Bin limit ({0}). Older items in the Recycle Bin may be deleted."],
  unknownLimit: ["Windows не сообщила лимит Корзины. Крупный объект может не поместиться. В этом случае он останется на месте.", "Windows did not report the Recycle Bin limit. Large items that do not fit will stay in place."],
  emptyTrash: ["Место освободится после очистки Корзины.", "Empty the trash to free up space."],
  limit: ["Лимит Корзины — {0}.", "The Recycle Bin limit is {0}."],
  moveEntire: ["Папки перемещаются целиком, со всем содержимым.", "Folders will be moved with all their contents."],
  forever: ["Навсегда", "Permanently"],
  unselect: ["Убрать из списка", "Remove from list"],
  itemsSelected: ["Выбрано объектов", "Selected items"],
  stopRefresh: ["Остановить обновление", "Stop refreshing"],
  refreshConfirm: ["Обновить папку?", "Refresh folder?"],
  refreshing: ["Обновляем {0}", "Refreshing {0}"],
  refreshStopped: ["Обновление остановлено. Предыдущие результаты сохранены.", "Refresh stopped. Previous results were kept."],
  refreshed: ["Папка обновлена за {0} мс", "Folder refreshed in {0} ms"],
  deleting: ["Удаление навсегда", "Deleting permanently"],
  trashing: ["Перемещение в Корзину", "Moving to trash"],
  updatingSizes: ["Обновляем размеры…", "Updating sizes…"],
  failedDelete: ["Не удалось удалить {0}. Проверьте права доступа.", "Could not delete {0}. Check your permissions."],
  deleted: ["Файлы удалены навсегда.", "Files deleted permanently."],
  trashed: ["Объекты перемещены в Корзину. Место освободится после её очистки.", "Items moved to the trash. Empty it to free up space."],
  mapRings: ["Внутреннее кольцо показывает объекты текущей папки. Следующие два кольца показывают, что находится внутри. Чем длиннее дуга, тем больше размер.", "The inner ring shows items in the current folder. The next two rings show their contents. Longer arcs represent larger items."],
  mapActions: ["Наведите курсор на сектор, чтобы увидеть размер. Нажмите на папку, чтобы перейти в неё, или на файл, чтобы показать его в {0}. Кнопка в центре возвращает на уровень выше.", "Hover over a segment to see its size. Click a folder to open it or a file to reveal it in {0}. Click the center to go up one level."],
  allFiles: ["Все файлы и папки", "All files and folders"],
  olderYear: ["Старше года", "Older than a year"],
  max500: ["Выберите не больше 500 объектов за один раз.", "Select up to 500 items at a time."],
};

function resolveLanguage(preference) {
  if (preference === 'ru' || preference === 'en') return preference;
  return /^ru(?:-|$)/i.test(navigator.language) ? 'ru' : 'en';
}

let language = resolveLanguage('system');
let locale = language === 'ru' ? 'ru-RU' : 'en-US';
function useLanguage(preference) {
  language = resolveLanguage(preference);
  locale = language === 'ru' ? 'ru-RU' : 'en-US';
  document.documentElement.lang = language;
}

function tr(key, ...values) {
  const pattern = messages[key][language === 'ru' ? 0 : 1];
  return values.length ? pattern.replace(/\{(\d+)\}/g, (_, i) => values[i]) : pattern;
}

const quantities = {
  items: ['объект', 'объекта', 'объектов', 'item', 'items'],
  files: ['файл', 'файла', 'файлов', 'file', 'files'],
  folders: ['папка', 'папки', 'папок', 'folder', 'folders']
};

function quantity(count, unit) {
  const forms = quantities[unit];
  const n = count % 100;
  const last = count % 10;
  const form = language === 'en' ? (count === 1 ? 3 : 4) :
    n >= 11 && n <= 14 ? 2 : last === 1 ? 0 : last >= 2 && last <= 4 ? 1 : 2;
  return count.toLocaleString(locale) + ' ' + forms[form];
}
