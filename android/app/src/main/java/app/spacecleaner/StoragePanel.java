package app.spacecleaner;

import static app.spacecleaner.Ui.*;

import android.app.Dialog;
import android.content.Intent;
import android.net.Uri;
import android.os.CancellationSignal;
import android.provider.Settings;
import android.text.TextUtils;
import android.widget.LinearLayout;
import android.widget.TextView;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Home screen entry into local volumes. The system document picker is a separate option. */
final class StoragePanel implements AutoCloseable {
    private final MainActivity host;
    private final Ui ui;
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private LinearLayout container;
    private CancellationSignal active;
    private boolean enabled;
    private boolean needsScan = true;
    private List<Drive> drives = new ArrayList<>();
    private boolean unavailable;

    private static final class Drive {
        final LocalStorage.Volume volume;
        LocalStorage.Entry total;
        List<LocalStorage.Entry> pinned = new ArrayList<>();
        boolean failed;

        Drive(LocalStorage.Volume volume) {
            this.volume = volume;
        }
    }

    StoragePanel(MainActivity host) {
        this.host = host;
        ui = host.ui;
        enabled = LocalStorage.allowed();
    }

    void attach(LinearLayout view) {
        container = view;
        if (enabled != LocalStorage.allowed()) {
            refresh(false);
            return;
        }
        draw();
        if (needsScan && enabled) refresh(true);
    }

    void detach() {
        container = null;
    }

    void invalidate() {
        needsScan = true;
        stop();
        LocalStorage.invalidate();
    }

    private void stop() {
        if (active != null) active.cancel();
        active = null;
    }

    @Override
    public void close() {
        stop();
        detach();
        worker.shutdownNow();
    }

    void refresh(boolean force) {
        boolean granted = LocalStorage.allowed();
        if (!granted) {
            if (enabled) invalidate();
            enabled = false;
            drives.clear();
            draw();
            return;
        }
        enabled = true;
        if (active != null && !force) return;
        stop();
        boolean rebuild = force || needsScan;
        needsScan = false;
        unavailable = false;
        CancellationSignal signal = active = new CancellationSignal();
        draw();
        worker.execute(
                () -> {
                    List<Drive> results = new ArrayList<>();
                    try {
                        for (LocalStorage.Volume volume : LocalStorage.volumes(host))
                            results.add(new Drive(volume));
                    } catch (IOException | RuntimeException ignored) {
                        // Storage may have been unmounted or access revoked in Settings.
                    }
                    host.runOnUiThread(
                            () -> {
                                if (active == signal) {
                                    drives = results;
                                    draw();
                                }
                            });
                    for (Drive drive : results) {
                        if (signal.isCanceled()) return;
                        String root = drive.volume.root;
                        try {
                            LocalStorage.Listing listing =
                                    LocalStorage.list(host, root, root, rebuild, signal, null);
                            List<LocalStorage.Entry> shortcuts =
                                    LocalStorage.shortcuts(host, drive.volume);
                            host.runOnUiThread(
                                    () -> {
                                        if (active != signal) return;
                                        drive.total = listing.parent;
                                        drive.pinned = shortcuts;
                                        draw();
                                    });
                        } catch (IOException | RuntimeException failure) {
                            host.runOnUiThread(
                                    () -> {
                                        if (active != signal) return;
                                        drive.failed = true;
                                        draw();
                                    });
                        }
                    }
                    host.runOnUiThread(
                            () -> {
                                if (active != signal) return;
                                active = null;
                                unavailable = results.isEmpty();
                                if (!LocalStorage.allowed()) refresh(false);
                                else draw();
                            });
                });
    }

    private void draw() {
        if (container == null) return;
        container.removeAllViews();
        ui.gap(container, 12);
        if (!enabled) {
            LinearLayout offer = ui.put(container, ui.row());
            ui.tap(offer, 0xff19312f, 16, this::explain);
            ui.pad(offer, 15, 14);
            ui.add(offer, ui.icon(R.drawable.ic_album, MINT), 24, 24);
            ui.gap(offer, 12);
            LinearLayout copy = ui.add(offer, ui.col(), 0, WRAP, 1);
            ui.put(copy, ui.text("Открыть доступ к папкам", 16, MINT, true));
            ui.gap(copy, 4);
            ui.put(copy, ui.text("Загрузки, документы и вся общая память", 13, WHITE, false));
            ui.gap(offer, 6);
            ui.add(offer, ui.icon(R.drawable.ic_arrow, MINT), 18, 18);
            return;
        }
        LinearLayout title = ui.put(container, ui.row());
        ui.add(title, ui.fitted("Общая память", 14, 19, WHITE, true), 0, 40, 1);
        ui.gap(title, 8);
        TextView settings = ui.add(title, ui.single("Доступ", 13, MINT, true), WRAP, 40);
        ui.tap(settings, 0, 8, this::settings);
        if (drives.isEmpty()) {
            if (unavailable)
                ui.put(
                        container,
                        ui.button("Проверить накопители", SOFT, MINT, () -> refresh(true)));
            else ui.put(container, ui.text("Ищем накопители…", 14, MUTED, false));
            return;
        }
        for (Drive drive : drives) {
            LocalStorage.Entry total = drive.total;
            String detail =
                    drive.failed
                            ? "Не удалось прочитать. Повторить"
                            : total == null
                                    ? "Считаем размеры…"
                                    : "Файлов "
                                            + count(total.files)
                                            + "  ·  Папок "
                                            + count(total.folders);
            row(
                    R.drawable.ic_disk,
                    drive.volume.name,
                    detail,
                    total,
                    () -> {
                        if (drive.failed) refresh(true);
                        else browse(drive.volume.root, drive.volume.root);
                    });
            for (LocalStorage.Entry entry : drive.pinned) {
                String relative = entry.path.substring(drive.volume.root.length() + 1);
                boolean missing = entry.skipped > 0 && entry.files == 0 && entry.folders == 0;
                row(
                        R.drawable.ic_pin,
                        relative,
                        missing ? "Недоступна · Открепить" : "Файлов " + count(entry.files),
                        missing ? null : entry,
                        () -> {
                            if (missing) {
                                LocalStorage.togglePin(host, drive.volume.root, entry.path);
                                refresh(false);
                            } else browse(drive.volume.root, entry.path);
                        });
            }
        }
        ui.gap(container, 8);
        ui.put(
                container,
                ui.text(
                        "Откройте накопитель и закрепите нужную папку значком булавки.",
                        12,
                        MUTED,
                        false));
    }

    private void row(
            int icon, String name, String description, LocalStorage.Entry entry, Runnable click) {
        ui.gap(container, 6);
        LinearLayout row = ui.put(container, ui.row());
        ui.tap(row, PANEL, 16, click);
        ui.pad(row, 13, 12);
        ui.add(row, ui.icon(icon, MINT), 22, 22);
        ui.gap(row, 10);
        LinearLayout text = ui.add(row, ui.col(), 0, WRAP, 1);
        LinearLayout line = ui.put(text, ui.row());
        TextView title = ui.add(line, ui.fitted(name, 11, 15, WHITE, true), 0, 22, 1);
        title.setEllipsize(TextUtils.TruncateAt.MIDDLE);
        if (entry != null) {
            ui.gap(line, 8);
            ui.add(line, ui.single(bytes(entry.bytes), 14, MINT, true), WRAP, 22);
        }
        ui.gap(text, 2);
        ui.put(text, ui.text(description, 12, MUTED, false));
        ui.gap(row, 6);
        ui.add(row, ui.icon(R.drawable.ic_arrow, MUTED), 17, 17);
    }

    private void browse(String root, String folder) {
        if (!LocalStorage.allowed()) {
            refresh(false);
            return;
        }
        host.startActivity(
                new Intent(host, FolderActivity.class)
                        .putExtra("volume", root)
                        .putExtra("folder", folder));
    }

    void chooseFolder() {
        if (!LocalStorage.allowed()) {
            explain();
            return;
        }
        LinearLayout panel = ui.col();
        Dialog dialog = host.panel(panel);
        ui.put(panel, ui.text("Добавить папку", 21, WHITE, true));
        ui.gap(panel, 12);
        ui.put(
                panel,
                ui.text(
                        "Откройте накопитель, перейдите в нужную папку и нажмите на булавку вверху, чтобы закрепить её на обзоре.",
                        15,
                        WHITE,
                        false));
        for (Drive drive : drives) {
            ui.gap(panel, 12);
            ui.put(
                    panel,
                    ui.button(
                            drive.volume.name,
                            MINT,
                            BG,
                            () -> {
                                dialog.dismiss();
                                browse(drive.volume.root, drive.volume.root);
                            }));
        }
        ui.gap(panel, 16);
        ui.put(
                panel,
                ui.text(
                        "Для других источников доступен системный выбор. В нём Android блокирует корень и «Загрузки».",
                        14,
                        MUTED,
                        false));
        ui.gap(panel, 10);
        ui.put(
                panel,
                ui.button(
                        "Системный выбор",
                        SOFT,
                        WHITE,
                        () -> {
                            dialog.dismiss();
                            picker();
                        }));
        ui.gap(panel, 6);
        ui.put(panel, ui.button("Отмена", 0, MUTED, dialog::dismiss));
        dialog.show();
    }

    private void picker() {
        host.startActivity(new Intent(host, FolderActivity.class));
    }

    private void explain() {
        LinearLayout panel = ui.col();
        Dialog dialog = host.panel(panel);
        ui.put(panel, ui.text("Доступ к папкам", 21, WHITE, true));
        ui.gap(panel, 12);
        ui.put(
                panel,
                ui.text(
                        "Чтобы открыть «Загрузки» и корень накопителя, включите для Space Cleaner «Доступ ко всем файлам» в настройках Android.",
                        15,
                        WHITE,
                        false));
        ui.gap(panel, 10);
        ui.put(
                panel,
                ui.text(
                        "Разрешение даёт чтение и запись в общей памяти. Анализ выполняется на устройстве. Удаление требует подтверждения.",
                        14,
                        MUTED,
                        false));
        ui.gap(panel, 10);
        ui.put(
                panel,
                ui.text(
                        "Без разрешения можно выбрать отдельную папку. Закрытые данные других приложений останутся недоступны в обоих режимах.",
                        14,
                        MUTED,
                        false));
        ui.gap(panel, 18);
        ui.put(
                panel,
                ui.button(
                        "Открыть настройки",
                        MINT,
                        BG,
                        () -> {
                            dialog.dismiss();
                            settings();
                        }));
        ui.gap(panel, 8);
        ui.put(
                panel,
                ui.button(
                        "Выбрать одну папку",
                        SOFT,
                        WHITE,
                        () -> {
                            dialog.dismiss();
                            picker();
                        }));
        ui.gap(panel, 6);
        ui.put(panel, ui.button("Отмена", 0, MUTED, dialog::dismiss));
        dialog.show();
    }

    private void settings() {
        try {
            host.startActivity(
                    new Intent(
                            Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                            Uri.fromParts("package", host.getPackageName(), null)));
        } catch (RuntimeException noAppScreen) {
            try {
                host.startActivity(new Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION));
                host.report("Выберите Space Cleaner в списке приложений");
            } catch (RuntimeException unavailable) {
                host.report(
                        "В настройках Android найдите «Доступ ко всем файлам» и выберите Space Cleaner");
            }
        }
    }
}
