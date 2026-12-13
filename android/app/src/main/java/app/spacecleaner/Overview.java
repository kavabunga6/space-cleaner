package app.spacecleaner;

import static app.spacecleaner.Ui.*;

import android.os.Environment;
import android.os.StatFs;
import android.view.*;
import android.widget.*;

import java.util.*;

final class Overview {
    private final MainActivity host;
    private final Ui ui;
    private final LinearLayout content;
    private final MediaStats stats;

    Overview(MainActivity host) {
        this.host = host;
        ui = host.ui;
        stats = host.stats;
        ScrollView scroll = ui.add(host.body, new ScrollView(host), MATCH, 0, 1);
        scroll.setVerticalScrollBarEnabled(false);
        content = ui.col();
        ui.pad(content, 18, 8);
        scroll.addView(content);
        storage();
        host.storagePanel.attach(ui.put(content, ui.col()));
        host.folders.attach(ui.put(content, ui.col()));
        if (host.access() == 0) {
            ui.gap(content, 14);
            host.permissionCard(content);
        } else if (stats == null) {
            ui.gap(content, 14);
            host.loading(content);
        } else {
            if (host.partial()) {
                ui.gap(content, 10);
                ui.put(
                        content,
                        ui.button(
                                host.getString(R.string.media_partial_access),
                                SOFT,
                                ORANGE,
                                host::permissions));
            }
            ui.gap(content, 18);
            heading(
                    host.getString(R.string.media_library),
                    host.getString(R.string.media_open_gallery),
                    () -> host.gallery(0));
            ui.gap(content, 9);
            LinearLayout first = ui.put(content, ui.row());
            tile(
                    first,
                    host.getString(R.string.media_videos),
                    R.drawable.ic_video,
                    PURPLE,
                    bytes(stats.videoBytes),
                    count(stats.videos),
                    () -> host.gallery(1));
            ui.gap(first, 10);
            tile(
                    first,
                    host.getString(R.string.media_photos),
                    R.drawable.ic_photo,
                    MINT,
                    bytes(stats.photoBytes),
                    count(stats.photos),
                    () -> host.gallery(2));
            ui.gap(content, 10);
            LinearLayout second = ui.put(content, ui.row());
            tile(
                    second,
                    host.getString(R.string.media_screenshots),
                    R.drawable.ic_screens,
                    BLUE,
                    bytes(stats.screenshotBytes),
                    count(stats.screenshots),
                    () -> host.gallery(3));
            ui.gap(second, 10);
            tile(
                    second,
                    host.getString(R.string.media_duplicates),
                    R.drawable.ic_copy,
                    ORANGE,
                    host.copies == null
                            ? host.getString(R.string.media_find_duplicates)
                            : bytes(host.copies.extraBytes),
                    "",
                    host::duplicates);
            if (!stats.albums.isEmpty()) mediaFolders();
            if (!host.media.isEmpty()) {
                ui.gap(content, 16);
                heading(
                        host.getString(R.string.media_largest),
                        host.getString(R.string.media_see_all),
                        () -> host.gallery(0));
                ui.gap(content, 6);
                LinearLayout top = ui.put(content, ui.row());
                for (int i = 0; i < 3; i++) {
                    if (i > 0) ui.gap(top, 8);
                    if (i >= host.media.size()) {
                        ui.add(top, new Space(host), 0, 100, 1);
                        continue;
                    }
                    MediaItem m = host.media.get(i);
                    FrameLayout box = ui.add(top, new FrameLayout(host), 0, 105, 1);
                    ui.tap(box, PANEL, 14, () -> host.preview(m));
                    box.setClipToOutline(true);
                    ImageView image = new ImageView(host);
                    image.setScaleType(ImageView.ScaleType.CENTER_CROP);
                    box.addView(image, new FrameLayout.LayoutParams(MATCH, MATCH));
                    image.setContentDescription(m.name);
                    host.thumbs.show(image, m, ui.dp(140));
                    boolean compact = host.getResources().getConfiguration().screenWidthDp < 360;
                    TextView label =
                            ui.fitted(
                                    m.video
                                            ? host.getString(R.string.video_duration, bytes(m.size))
                                            : bytes(m.size),
                                    9,
                                    12,
                                    WHITE,
                                    true);
                    label.setBackground(ui.shape(0xb90a0d11, 7));
                    ui.pad(label, compact ? 4 : 6, 3);
                    LibraryAdapter.frame(
                            box,
                            label,
                            WRAP,
                            ui.dp(23),
                            Gravity.BOTTOM | Gravity.START,
                            ui.dp(compact ? 4 : 6));
                }
            }
        }
        ui.gap(content, 18);
        LinearLayout folder = ui.put(content, ui.row());
        ui.tap(folder, PANEL, 16, host.storagePanel::chooseFolder);
        ui.pad(folder, 16, 16);
        ui.add(folder, ui.icon(R.drawable.ic_album, MINT), 25, 25);
        ui.gap(folder, 13);
        LinearLayout desc = ui.add(folder, ui.col(), 0, WRAP, 1);
        boolean manager = LocalStorage.allowed();
        ui.put(desc, ui.text(host.getString(R.string.screen_add_folder), 16, WHITE, true));
        ui.gap(desc, 4);
        ui.put(
                desc,
                ui.text(
                        manager
                                ? host.getString(R.string.screen_pin_folder)
                                : host.getString(R.string.screen_choose_folder),
                        12,
                        MUTED,
                        false));
        ui.add(folder, ui.icon(R.drawable.ic_arrow, MUTED), 16, 16);
        ui.gap(content, 16);
    }

    private void mediaFolders() {
        ui.gap(content, 16);
        heading(
                host.getString(R.string.media_folders),
                host.getString(R.string.media_all_albums),
                host::albums);
        ui.gap(content, 6);
        LinearLayout box = ui.put(content, ui.col());
        box.setBackground(ui.shape(PANEL, 17));
        for (int i = 0; i < Math.min(3, stats.albums.size()); i++) {
            MediaStats.Album album = stats.albums.get(i);
            LinearLayout row = ui.put(box, ui.row());
            ui.tap(row, 0, 15, () -> host.openAlbum(album));
            ui.pad(row, 13, 11);
            ui.add(row, ui.icon(R.drawable.ic_album, MINT), 21, 21);
            ui.gap(row, 10);
            LinearLayout info = ui.add(row, ui.col(), 0, WRAP, 1);
            LinearLayout title = ui.put(info, ui.row());
            TextView path =
                    ui.add(
                            title,
                            ui.single(host.location(album.items.get(0)), 14, WHITE, true),
                            0,
                            WRAP,
                            1);
            path.setEllipsize(android.text.TextUtils.TruncateAt.START);
            ui.gap(title, 8);
            ui.add(title, ui.single(bytes(album.bytes), 14, MINT, true), WRAP, WRAP);
            ui.gap(info, 8);
            FrameLayout track = ui.add(info, new FrameLayout(host), MATCH, 4);
            track.setBackground(ui.shape(0xff303742, 2));
            View bar = new View(host);
            bar.setBackground(ui.shape(MINT, 2));
            bar.setPivotX(0);
            float share = (float) album.bytes / Math.max(1, stats.bytes);
            bar.setScaleX(Math.max(.007f, share));
            track.addView(bar, new FrameLayout.LayoutParams(MATCH, MATCH));
            ui.gap(row, 8);
            ui.add(row, ui.icon(R.drawable.ic_arrow, MUTED), 16, 16);
        }
    }

    private void heading(String title, String link, Runnable onClick) {
        LinearLayout row = ui.put(content, ui.row());
        ui.add(row, ui.fitted(title, 14, 19, WHITE, true), 0, 34, 1);
        ui.gap(row, 6);
        TextView all = ui.add(row, ui.single(link, 13, MINT, true), WRAP, 34);
        ui.tap(all, 0, 9, onClick);
    }

    private void tile(
            LinearLayout parent,
            String name,
            int icon,
            int color,
            String amount,
            String count,
            Runnable click) {
        LinearLayout tile = ui.add(parent, ui.col(), 0, WRAP, 1);
        boolean narrow = host.getResources().getConfiguration().screenWidthDp < 360;
        ui.tap(tile, PANEL, 17, click);
        ui.pad(tile, narrow ? 10 : 13, 13);
        LinearLayout row = ui.put(tile, ui.row());
        ui.add(row, ui.icon(icon, color), 20, 20);
        ui.gap(row, narrow ? 5 : 7);
        ui.add(row, ui.fitted(name, 11, 14, WHITE, true), 0, 20, 1);
        ui.gap(tile, 12);
        LinearLayout bottom = ui.add(tile, ui.row(), MATCH, 26);
        ui.add(bottom, ui.fitted(amount, 11, 19, count.isEmpty() ? color : WHITE, true), 0, 26, 1);
        if (count.isEmpty()) ui.add(bottom, ui.icon(R.drawable.ic_arrow, color), 16, 16);
        else {
            ui.gap(bottom, 4);
            ui.add(bottom, ui.single(count, 11, MUTED, false), WRAP, WRAP);
        }
    }

    private void storage() {
        StatFs fs = new StatFs(Environment.getDataDirectory().getPath());
        long total = fs.getTotalBytes(), free = fs.getAvailableBytes(), used = total - free;
        long videos = stats == null ? 0 : stats.primaryVideoBytes;
        long photos = stats == null ? 0 : stats.primaryPhotoBytes;
        LinearLayout panel = ui.put(content, ui.col());
        panel.setBackground(ui.shape(PANEL, 22));
        ui.pad(panel, 17, 18);
        LinearLayout heading = ui.put(panel, ui.row());
        ui.add(heading, ui.icon(R.drawable.ic_disk, MUTED), 20, 20);
        ui.gap(heading, 8);
        ui.add(
                heading,
                ui.single(host.getString(R.string.screen_device_storage), 16, WHITE, true),
                0,
                WRAP,
                1);
        ui.gap(panel, 18);
        LinearLayout line = ui.put(panel, ui.row());
        int side = host.getResources().getConfiguration().screenWidthDp < 360 ? 94 : 121;
        FrameLayout circle = ui.add(line, new FrameLayout(host), side, side);
        circle.addView(new Ui.Ring(host, total, free, videos, photos));
        LinearLayout center = ui.col();
        center.setGravity(Gravity.CENTER);
        ui.add(
                center,
                ui.text(
                        host.getString(
                                R.string.screen_percent,
                                Math.round(100.0 * used / Math.max(1, total))),
                        24,
                        WHITE,
                        true),
                WRAP,
                WRAP);
        ui.add(
                center,
                ui.text(host.getString(R.string.screen_used_lower), 12, MUTED, false),
                WRAP,
                WRAP);
        circle.addView(center, new FrameLayout.LayoutParams(MATCH, MATCH));
        ui.gap(line, side < 100 ? 10 : 18);
        LinearLayout legend = ui.add(line, ui.col(), 0, WRAP, 1);
        if (stats != null) {
            label(legend, PURPLE, host.getString(R.string.media_videos), videos);
            label(legend, MINT, host.getString(R.string.media_photos), photos);
            label(
                    legend,
                    0xff77869e,
                    host.getString(R.string.screen_other),
                    Math.max(0, used - photos - videos));
        } else label(legend, 0xff77869e, host.getString(R.string.screen_used), used);
        label(legend, 0xff485161, host.getString(R.string.screen_free), free);
        ui.gap(panel, 15);
        View divider = ui.add(panel, new View(host), MATCH, 1);
        divider.setBackgroundColor(LINE);
        ui.gap(panel, 12);
        ui.put(
                panel,
                ui.text(
                        host.getString(R.string.screen_usage, bytes(used), bytes(total)),
                        13,
                        MUTED,
                        false));
    }

    private void label(LinearLayout parent, int color, String name, long value) {
        LinearLayout row = ui.add(parent, ui.row(), MATCH, 28);
        ui.add(row, new View(host), 8, 8).setBackground(ui.shape(color, 4));
        ui.gap(row, 7);
        ui.add(row, ui.fitted(name, 10, 13, MUTED, false), 0, 28, 1);
        ui.gap(row, 6);
        ui.add(row, ui.single(bytes(value), 13, WHITE, true), WRAP, WRAP);
    }
}
