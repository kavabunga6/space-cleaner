package app.spacecleaner;

import android.content.ContentUris;
import android.content.Context;
import android.content.Intent;
import android.content.SharedPreferences;
import android.database.Cursor;
import android.net.Uri;
import android.os.CancellationSignal;
import android.os.Environment;
import android.os.storage.StorageManager;
import android.os.storage.StorageVolume;
import android.provider.MediaStore;
import android.webkit.MimeTypeMap;

import java.io.File;
import java.io.IOException;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.Paths;
import java.nio.file.SecureDirectoryStream;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashSet;
import java.util.List;
import java.util.Locale;
import java.util.Objects;
import java.util.Set;
import java.util.concurrent.ConcurrentHashMap;
import java.util.function.IntConsumer;

/** Direct access is restricted to mounted shared volumes. Validate paths before use. */
final class LocalStorage {
    private LocalStorage() {}

    private static final ConcurrentHashMap<String, DirectoryIndex> indexes =
            new ConcurrentHashMap<>();

    static boolean allowed() {
        return Environment.isExternalStorageManager();
    }

    static void invalidate() {
        indexes.clear();
    }

    static final class Volume {
        final String root, name, mediaName;
        final boolean readOnly;

        Volume(Context c, StorageVolume volume, File dir) {
            root = dir.getAbsolutePath();
            name =
                    volume.isPrimary()
                            ? c.getString(R.string.storage_phone)
                            : volume.getDescription(c);
            mediaName = volume.getMediaStoreVolumeName();
            readOnly = Environment.MEDIA_MOUNTED_READ_ONLY.equals(volume.getState());
        }
    }

    static List<Volume> volumes(Context c) throws IOException {
        if (!allowed()) throw new IOException(c.getString(R.string.storage_access_disabled));
        List<Volume> result = new ArrayList<>();
        for (StorageVolume volume : c.getSystemService(StorageManager.class).getStorageVolumes()) {
            File dir = volume.getDirectory();
            if (dir == null || !dir.isAbsolute() || dir.getParent() == null) continue;
            if (Environment.MEDIA_MOUNTED.equals(volume.getState())
                    || Environment.MEDIA_MOUNTED_READ_ONLY.equals(volume.getState())) {
                result.add(new Volume(c, volume, dir));
            }
        }
        return result;
    }

    private static Volume mounted(Context c, String root) throws IOException {
        for (Volume v : volumes(c)) if (v.root.equals(root)) return v;
        throw new IOException(c.getString(R.string.storage_unavailable));
    }

    static final class Listing {
        final Entry parent;
        final List<Entry> children;

        Listing(Entry parent, List<Entry> children) {
            this.parent = parent;
            this.children = children;
        }
    }

    static final class Entry {
        final String path, name, mime;
        final boolean directory, removable;
        final long bytes, modified;
        final int files, folders, skipped;
        private final Object key;

        boolean sameKey(Entry other) {
            return Objects.equals(key, other.key);
        }

        Entry(Path file, Volume volume, DiskScan.Totals summary) {
            this(file, volume, summary, 0);
        }

        private Entry(Path file, Volume volume, DiskScan.Totals summary, long modified) {
            directory = true;
            removable = false;
            path = file.toString();
            name = path.equals(volume.root) ? volume.name : file.getFileName().toString();
            mime = "vnd.android.document/directory";
            this.modified = modified;
            key = null;
            bytes = summary == null ? 0 : summary.bytes;
            files = summary == null ? 0 : summary.files;
            folders = summary == null ? 0 : summary.folders;
            skipped = summary == null ? 1 : summary.skipped;
        }

        Entry(Path file, Volume volume, BasicFileAttributes a) {
            directory = false;
            path = file.toString();
            name = file.getFileName().toString();
            String ext = name.substring(name.lastIndexOf('.') + 1).toLowerCase(Locale.ROOT);
            String type = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext);
            mime = type == null ? "application/octet-stream" : type;
            bytes = a.size();
            modified = a.lastModifiedTime().toMillis();
            key = a.fileKey();
            removable = !volume.readOnly && modified > 0 && !name.startsWith(".pending-");
            files = 1;
            folders = skipped = 0;
        }
    }

    // All scans and directory reads run off the UI thread. Overview and browser share
    // a per-volume index so entering a large subtree does not read it recursively again.
    static Listing list(
            Context c,
            String volume,
            String folder,
            boolean force,
            CancellationSignal signal,
            IntConsumer report)
            throws IOException {
        Volume disk = mounted(c, volume);
        Path root = Paths.get(volume);
        Path dir = Paths.get(folder);
        DirectoryIndex index = indexes.computeIfAbsent(volume, key -> new DirectoryIndex());
        synchronized (index) {
            signal.throwIfCanceled();
            BasicFileAttributes parent = DiskScan.inspect(root, dir);
            if (!parent.isDirectory())
                throw new IOException(c.getString(R.string.storage_expected_dir));
            if (force || index.get(folder) == null) {
                var scanned =
                        DiskScan.scan(
                                root,
                                dir,
                                signal::throwIfCanceled,
                                files -> {
                                    if (report != null) report.accept(files);
                                });
                signal.throwIfCanceled();
                if (!allowed()) throw new IOException(c.getString(R.string.storage_revoked));
                index.replace(volume, folder, scanned);
            }
            List<Entry> rows = new ArrayList<>();
            try (DirectoryStream<Path> children = Files.newDirectoryStream(dir)) {
                for (Path child : children) {
                    signal.throwIfCanceled();
                    if (!DiskScan.permitted(root, child)) continue;
                    try {
                        BasicFileAttributes a =
                                Files.readAttributes(
                                        child,
                                        BasicFileAttributes.class,
                                        LinkOption.NOFOLLOW_LINKS);
                        if (a.isDirectory())
                            rows.add(
                                    new Entry(
                                            child,
                                            disk,
                                            index.get(child.toString()),
                                            a.lastModifiedTime().toMillis()));
                        else if (a.isRegularFile()) rows.add(new Entry(child, disk, a));
                    } catch (IOException | SecurityException inaccessible) {
                        // A file can disappear between enumeration and stat.
                    }
                }
            }
            signal.throwIfCanceled();
            if (!allowed()) throw new IOException(c.getString(R.string.storage_revoked));
            return new Listing(
                    new Entry(dir, disk, index.get(folder), parent.lastModifiedTime().toMillis()),
                    rows);
        }
    }

    private static SharedPreferences preferences(Context c) {
        return c.getSharedPreferences("local_folders", Context.MODE_PRIVATE);
    }

    private static Set<String> pins(Context c, String volume) {
        return preferences(c).getStringSet(volume, Collections.emptySet());
    }

    static boolean pinned(Context c, String volume, String folder) {
        return pins(c, volume).contains(folder);
    }

    static boolean togglePin(Context c, String volume, String folder) {
        if (!allowed()
                || volume.equals(folder)
                || !DiskScan.permitted(Paths.get(volume), Paths.get(folder))) return false;
        Set<String> changed = new HashSet<>(pins(c, volume));
        boolean add = !changed.remove(folder);
        if (add) changed.add(folder);
        preferences(c).edit().putStringSet(volume, changed).apply();
        return add;
    }

    static List<Entry> shortcuts(Context c, Volume volume) {
        List<Entry> rows = new ArrayList<>();
        DirectoryIndex index = indexes.get(volume.root);
        if (index == null || !allowed()) return rows;
        synchronized (index) {
            for (String folder : pins(c, volume.root)) {
                if (DiskScan.permitted(Paths.get(volume.root), Paths.get(folder)))
                    rows.add(new Entry(Paths.get(folder), volume, index.get(folder)));
            }
        }
        rows.sort(
                Comparator.comparingLong((Entry e) -> e.bytes)
                        .reversed()
                        .thenComparing(e -> e.name));
        return rows;
    }

    private static Path verify(Context c, Volume volume, Entry item) throws IOException {
        if (item.directory) throw new IOException(c.getString(R.string.storage_expected_file));
        Path path = Paths.get(item.path);
        BasicFileAttributes live = DiskScan.inspect(Paths.get(volume.root), path);
        if (!live.isRegularFile()
                || live.size() != item.bytes
                || !Objects.equals(live.fileKey(), item.key)
                || live.lastModifiedTime().toMillis() != item.modified)
            throw new IOException(c.getString(R.string.storage_file_changed));
        return path;
    }

    static boolean remove(Context c, String volume, Entry item) throws IOException {
        Volume disk = mounted(c, volume);
        if (disk.readOnly || !item.removable) return false;
        Path file = verify(c, disk, item);
        DirectoryIndex index = indexes.computeIfAbsent(volume, key -> new DirectoryIndex());
        // A concurrent scan must see both the file and its contribution, or neither.
        synchronized (index) {
            try (DirectoryStream<Path> parent = Files.newDirectoryStream(file.getParent())) {
                if (!allowed() || Thread.currentThread().isInterrupted()) return false;
                verify(c, disk, item);
                if (parent instanceof SecureDirectoryStream<Path> anchored)
                    anchored.deleteFile(file.getFileName());
                else Files.delete(file);
                index.fileRemoved(volume, file.getParent().toString(), item.bytes);
            }
            return true;
        }
    }

    static Intent open(Context c, String volume, Entry item) throws IOException {
        Volume disk = mounted(c, volume);
        verify(c, disk, item);
        if (disk.mediaName == null)
            throw new IOException(c.getString(R.string.storage_no_provider));
        Uri collection = MediaStore.Files.getContentUri(disk.mediaName);
        String[] columns = {
            MediaStore.MediaColumns._ID,
            MediaStore.MediaColumns.MIME_TYPE,
            MediaStore.MediaColumns.DATA
        };
        try (Cursor rows =
                c.getContentResolver()
                        .query(
                                collection,
                                columns,
                                MediaStore.MediaColumns.DATA + "=?",
                                new String[] {item.path},
                                null)) {
            if (rows == null || !rows.moveToFirst() || !item.path.equals(rows.getString(2)))
                throw new IOException(c.getString(R.string.storage_not_indexed));
            Uri uri = ContentUris.withAppendedId(collection, rows.getLong(0));
            String type = rows.getString(1);
            return new Intent(Intent.ACTION_VIEW)
                    .setDataAndType(uri, type == null ? item.mime : type)
                    .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
        }
    }
}
