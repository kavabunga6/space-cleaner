package app.spacecleaner;

import static app.spacecleaner.Ui.*;

import android.app.Dialog;
import android.content.ContentResolver;
import android.content.Intent;
import android.content.UriPermission;
import android.os.CancellationSignal;
import android.provider.DocumentsContract;
import android.widget.LinearLayout;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Each SAF tree is independent. Trees may overlap each other and MediaStore. */
final class StartupFolders implements AutoCloseable {
    private final MainActivity host;
    private final Ui ui;
    private final ContentResolver resolver;
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private List<Row> rows = new ArrayList<>();
    private LinearLayout container;
    private CancellationSignal active;
    private boolean closed;

    private static final class Row {
        final UriPermission grant;
        FolderActivity.Summary summary;
        boolean done;

        Row(UriPermission grant) {
            this.grant = grant;
        }

        String title() {
            if (summary != null && summary.name != null && !summary.name.isEmpty())
                return summary.name;
            String id = DocumentsContract.getTreeDocumentId(grant.getUri());
            return id.substring(Math.max(id.lastIndexOf(':'), id.lastIndexOf('/')) + 1);
        }
    }

    StartupFolders(MainActivity host) {
        this.host = host;
        ui = host.ui;
        resolver = host.getContentResolver();
    }

    void attach(LinearLayout view) {
        container = view;
        draw();
    }

    void detach() {
        container = null;
    }

    void refresh() {
        if (closed) return;
        if (active != null) active.cancel();
        CancellationSignal signal = active = new CancellationSignal();
        worker.execute(
                () -> {
                    List<Row> current = new ArrayList<>();
                    try {
                        for (UriPermission grant : resolver.getPersistedUriPermissions()) {
                            if (grant.isReadPermission()
                                    && DocumentsContract.isTreeUri(grant.getUri())) {
                                current.add(new Row(grant));
                            }
                        }
                    } catch (RuntimeException unavailable) {
                        host.runOnUiThread(
                                () -> {
                                    if (active != signal) return;
                                    rows.clear();
                                    draw();
                                    host.report("Не удалось проверить доступ к папкам");
                                });
                        return;
                    }
                    host.runOnUiThread(
                            () -> {
                                if (active != signal) return;
                                rows = current;
                                draw();
                            });
                    for (Row row : current) {
                        if (signal.isCanceled()) return;
                        FolderActivity.Summary result;
                        try {
                            result =
                                    FolderActivity.summarize(
                                            host.getApplicationContext(),
                                            row.grant.getUri(),
                                            signal);
                        } catch (IOException | RuntimeException unavailable) {
                            result = null;
                        }
                        FolderActivity.Summary value = result;
                        host.runOnUiThread(
                                () -> {
                                    if (active != signal) return;
                                    row.summary = value;
                                    row.done = true;
                                    draw();
                                });
                    }
                });
    }

    private void draw() {
        if (container == null) return;
        container.removeAllViews();
        if (rows.isEmpty()) return;
        ui.gap(container, 18);
        ui.put(container, ui.text("Мои папки", 19, WHITE, true));
        for (Row row : rows) {
            ui.gap(container, 9);
            LinearLayout panel = ui.put(container, ui.row());
            panel.setBackground(ui.shape(PANEL, 16));
            LinearLayout open = ui.add(panel, ui.row(), 0, WRAP, 1);
            ui.tap(
                    open,
                    0,
                    16,
                    () ->
                            host.startActivity(
                                    new Intent(host, FolderActivity.class)
                                            .setData(row.grant.getUri())));
            ui.pad(open, 13, 12);
            ui.add(open, ui.icon(R.drawable.ic_album, MINT), 21, 21);
            ui.gap(open, 10);
            LinearLayout detail = ui.add(open, ui.col(), 0, WRAP, 1);
            ui.put(detail, ui.single(row.title(), 15, WHITE, true));
            ui.gap(detail, 4);
            FolderActivity.Summary s = row.summary;
            String label =
                    !row.done
                            ? "Подсчёт…"
                            : s == null
                                    ? "Проверьте доступ"
                                    : "Файлов "
                                            + count(s.files)
                                            + (s.skipped > 0
                                                    ? " · Пропущено " + count(s.skipped)
                                                    : "");
            ui.put(
                    detail,
                    ui.text(
                            label,
                            12,
                            row.done && (s == null || s.skipped > 0) ? ORANGE : MUTED,
                            false));
            if (s != null) {
                ui.gap(open, 5);
                ui.add(open, ui.single(bytes(s.bytes), 14, MINT, true), WRAP, WRAP);
            }
            ui.add(
                    panel,
                    ui.action(
                            R.drawable.ic_close,
                            "Отключить папку " + row.title(),
                            () -> confirmForget(row)),
                    46,
                    46);
        }
    }

    private void confirmForget(Row row) {
        LinearLayout box = ui.col();
        Dialog dialog = host.panel(box);
        ui.put(box, ui.text("Отключить папку?", 20, WHITE, true));
        ui.gap(box, 12);
        ui.put(
                box,
                ui.text(
                        "Space Cleaner забудет доступ к папке «"
                                + row.title()
                                + "». Файлы останутся на месте. Фото и видео могут быть доступны через медиатеку.",
                        15,
                        MUTED,
                        false));
        ui.gap(box, 18);
        ui.put(
                box,
                ui.button(
                        "Отключить",
                        MINT,
                        BG,
                        () -> {
                            dialog.dismiss();
                            try {
                                int flags =
                                        Intent.FLAG_GRANT_READ_URI_PERMISSION
                                                | (row.grant.isWritePermission()
                                                        ? Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                                                        : 0);
                                resolver.releasePersistableUriPermission(row.grant.getUri(), flags);
                            } catch (SecurityException unavailable) {
                                host.report("Проверьте разрешения в настройках Android");
                            }
                            refresh();
                        }));
        ui.gap(box, 6);
        ui.put(box, ui.button("Отмена", 0, MUTED, dialog::dismiss));
        dialog.show();
    }

    @Override
    public void close() {
        closed = true;
        if (active != null) active.cancel();
        active = null;
        detach();
        worker.shutdownNow();
    }
}
