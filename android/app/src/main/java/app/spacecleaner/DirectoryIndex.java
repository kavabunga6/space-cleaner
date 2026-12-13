package app.spacecleaner;

import java.io.File;
import java.util.HashMap;
import java.util.Map;

/** Only directory totals are retained. The listing of files lives with the open screen. */
final class DirectoryIndex {
    private final Map<String, DiskScan.Totals> folders = new HashMap<>();

    DiskScan.Totals get(String folder) {
        return folders.get(folder);
    }

    // Called after a successful unlink, under the same lock as replace(). A later
    // rescan will compare with these adjusted totals, even if a batch was interrupted.
    void fileRemoved(String volume, String folder, long bytes) {
        boolean valid = bytes >= 0;
        while (folder != null) {
            DiskScan.Totals old = folders.get(folder);
            // External changes can make the cached totals impossible. Drop just the
            // uncertain chain so the next visit can recover without losing siblings.
            if (!valid
                    || old == null
                    || old.files <= 0
                    || old.bytes < bytes
                    || (old.files == 1 && old.bytes != bytes)) {
                valid = false;
                folders.remove(folder);
            } else {
                folders.put(
                        folder,
                        new DiskScan.Totals(
                                old.bytes - bytes, old.files - 1, old.folders, old.skipped));
            }
            if (folder.equals(volume)) break;
            folder = new File(folder).getParent();
        }
    }

    void replace(String volume, String folder, Map<String, DiskScan.Totals> scanned) {
        DiskScan.Totals now = scanned.get(folder);
        if (now == null) throw new IllegalArgumentException("Missing directory total");
        DiskScan.Totals old = folders.get(folder);
        if (volume.equals(folder)) {
            folders.clear();
        } else {
            String prefix = folder + File.separator;
            folders.keySet().removeIf(path -> path.startsWith(prefix));
            // An unindexed branch can appear after a move or a permission change.
            // In that case invalidate ancestors rather than guessing a size delta.
            String parent = new File(folder).getParent();
            while (parent != null) {
                DiskScan.Totals t = folders.get(parent);
                if (old == null) folders.remove(parent);
                else if (t != null)
                    folders.put(
                            parent,
                            new DiskScan.Totals(
                                    t.bytes - old.bytes + now.bytes,
                                    t.files - old.files + now.files,
                                    t.folders - old.folders + now.folders,
                                    t.skipped - old.skipped + now.skipped));
                if (parent.equals(volume)) break;
                parent = new File(parent).getParent();
            }
        }
        folders.putAll(scanned);
    }
}
