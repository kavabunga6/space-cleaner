package app.spacecleaner;

import android.content.ContentUris;
import android.content.Context;
import android.database.Cursor;
import android.net.Uri;
import android.os.CancellationSignal;
import android.provider.MediaStore;
import android.provider.MediaStore.MediaColumns;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Blocking operations for a worker thread. Never resolves a filesystem path from a URI. */
public final class MediaLibrary {
    private MediaLibrary() {}

    private static final String ACTIVE =
            MediaColumns.IS_PENDING + "=0 AND " + MediaColumns.IS_TRASHED + "=0";
    private static final String[] IMAGE = {
        MediaColumns._ID,
        MediaColumns.VOLUME_NAME,
        MediaColumns.DISPLAY_NAME,
        MediaColumns.RELATIVE_PATH,
        MediaColumns.MIME_TYPE,
        MediaColumns.SIZE,
        MediaColumns.DATE_MODIFIED,
        MediaColumns.GENERATION_MODIFIED,
        MediaColumns.WIDTH,
        MediaColumns.HEIGHT
    };
    private static final String[] VIDEO = Arrays.copyOf(IMAGE, IMAGE.length + 1);

    static {
        VIDEO[IMAGE.length] = MediaColumns.DURATION;
    }

    private static Uri collection(boolean video) {
        return video
                ? MediaStore.Video.Media.getContentUri(MediaStore.VOLUME_EXTERNAL)
                : MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL);
    }

    /** Query each collection separately so Android can restrict either or both to a subset. */
    public static List<MediaItem> load(Context context, CancellationSignal signal)
            throws IOException {
        List<MediaItem> all = new ArrayList<>();
        boolean readable = false;
        for (boolean video : new boolean[] {false, true}) {
            int start = all.size();
            try {
                read(context, video, null, signal, all);
                readable = true;
            } catch (SecurityException denied) {
                // Access can be revoked while a cursor is still being consumed.
                all.subList(start, all.size()).clear();
            }
        }
        if (!readable) throw new IOException(context.getString(R.string.media_no_access));
        signal.throwIfCanceled();
        all.sort(
                Comparator.comparingLong((MediaItem item) -> item.size)
                        .reversed()
                        .thenComparing(
                                Comparator.comparingLong((MediaItem item) -> item.modified)
                                        .reversed())
                        .thenComparing(item -> item.name));
        signal.throwIfCanceled();
        return all;
    }

    private static void read(
            Context context,
            boolean video,
            String[] ids,
            CancellationSignal signal,
            List<MediaItem> out)
            throws IOException {
        signal.throwIfCanceled();
        String selection = ACTIVE;
        if (ids != null) {
            selection +=
                    " AND "
                            + MediaColumns._ID
                            + " IN ("
                            + String.join(",", Collections.nCopies(ids.length, "?"))
                            + ")";
        }
        // A URI for the concrete volume stays unambiguous across SD cards and primary storage.
        Map<String, Uri> bases = new HashMap<>();
        Map<String, String> folders = new HashMap<>();
        try (Cursor rows =
                context.getContentResolver()
                        .query(
                                collection(video),
                                video ? VIDEO : IMAGE,
                                selection,
                                ids,
                                null,
                                signal)) {
            if (rows == null) throw new IOException(context.getString(R.string.media_unavailable));
            while (rows.moveToNext()) {
                signal.throwIfCanceled();
                String volume = rows.getString(1);
                if (volume == null || volume.isEmpty() || rows.isNull(0)) continue;
                Uri base =
                        bases.computeIfAbsent(
                                volume,
                                key ->
                                        video
                                                ? MediaStore.Video.Media.getContentUri(key)
                                                : MediaStore.Images.Media.getContentUri(key));
                String folder = rows.getString(3);
                if (folder != null)
                    folder =
                            folders.computeIfAbsent(
                                    folder,
                                    key ->
                                            key.endsWith("/")
                                                    ? key.substring(0, key.length() - 1)
                                                    : key);
                String mime = rows.getString(4);
                String type = video ? "video/" : "image/";
                if (mime == null || !mime.regionMatches(true, 0, type, 0, type.length())) {
                    mime = type + "*";
                }
                out.add(
                        new MediaItem(
                                ContentUris.withAppendedId(base, rows.getLong(0)),
                                rows.getString(2),
                                folder,
                                volume,
                                mime,
                                rows.getLong(5),
                                rows.getLong(6),
                                video ? rows.getLong(10) : 0L,
                                rows.getLong(7),
                                rows.getInt(8),
                                rows.getInt(9)));
            }
        }
    }

    /** Check the live rows in small batches. Reject the entire request on any mismatch. */
    public static void validate(Context context, List<MediaItem> items, CancellationSignal signal)
            throws IOException {
        if (items.isEmpty()) throw new IOException(context.getString(R.string.media_choose_file));
        String changed = context.getString(R.string.media_changed);
        Map<Uri, MediaItem> pending = new HashMap<>();
        for (MediaItem item : items) {
            if (item.uri == null || pending.put(item.uri, item) != null)
                throw new IOException(changed);
        }
        try {
            for (boolean video : new boolean[] {false, true}) {
                List<String> ids = new ArrayList<>();
                for (MediaItem item : items) {
                    if (item.video == video) ids.add(Long.toString(ContentUris.parseId(item.uri)));
                }
                for (int i = 0; i < ids.size(); i += 200) {
                    List<MediaItem> current = new ArrayList<>();
                    String[] batch =
                            ids.subList(i, Math.min(i + 200, ids.size())).toArray(new String[0]);
                    read(context, video, batch, signal, current);
                    for (MediaItem item : current) {
                        if (!item.matches(pending.remove(item.uri))) throw new IOException(changed);
                    }
                }
            }
        } catch (SecurityException denied) {
            throw new IOException(context.getString(R.string.media_access_changed), denied);
        }
        signal.throwIfCanceled();
        if (!pending.isEmpty()) throw new IOException(changed);
    }
}
