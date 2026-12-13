package app.spacecleaner;

import static org.junit.Assert.*;

import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Map;

public class DirectoryIndexTest {
    @Rule public TemporaryFolder temp = new TemporaryFolder();

    @Test
    public void refreshUpdatesAncestorsAndDropsOnlyObsoleteChildren() throws Exception {
        Path root = temp.newFolder().toPath();
        Path downloads = Files.createDirectory(root.resolve("Download"));
        Path keep = Files.createDirectory(downloads.resolve("Projects-backup"));
        Files.write(keep.resolve("archive"), new byte[21]);
        Path work = Files.createDirectory(downloads.resolve("Projects"));
        Path old = Files.createDirectory(work.resolve("old"));
        Files.write(old.resolve("notes"), new byte[32]);
        DirectoryIndex index = new DirectoryIndex();
        index.replace(
                root.toString(), root.toString(), DiskScan.scan(root, root, () -> {}, n -> {}));
        assertEquals(53, index.get(root.toString()).bytes);
        Files.delete(old.resolve("notes"));
        Files.delete(old);
        Files.write(work.resolve("new"), new byte[7]);
        index.replace(
                root.toString(), work.toString(), DiskScan.scan(root, work, () -> {}, n -> {}));
        assertNull(index.get(old.toString()));
        assertEquals(21, index.get(keep.toString()).bytes);
        assertEquals(28, index.get(downloads.toString()).bytes);
        assertEquals(28, index.get(root.toString()).bytes);
        assertEquals(2, index.get(root.toString()).files);
        assertEquals(3, index.get(root.toString()).folders);
    }

    @Test
    public void newlyDiscoveredDirectoryInvalidatesUnknownAncestorDelta() throws Exception {
        String root = temp.newFolder().toString();
        String child = new java.io.File(root, "new").toString();
        DirectoryIndex index = new DirectoryIndex();
        index.replace(root, root, Map.of(root, new DiskScan.Totals(0, 0, 0, 1)));
        index.replace(root, child, Map.of(child, new DiskScan.Totals(50, 1, 0, 0)));
        assertNull(index.get(root));
        assertEquals(50, index.get(child).bytes);
    }

    @Test
    public void cancelledRefreshLeavesCorrectTotalsAndRetryOnlyAppliesNewChanges()
            throws Exception {
        Path root = temp.newFolder().toPath();
        Path album = Files.createDirectories(root.resolve("DCIM").resolve("Camera"));
        Path keep = Files.createDirectory(root.resolve("Pictures"));
        Files.write(keep.resolve("photo"), new byte[17]);
        Path clip = Files.write(album.resolve("clip"), new byte[30]);
        Path empty = Files.createFile(album.resolve("empty"));
        Files.write(album.resolve("notes"), new byte[4]);
        String volume = root.toString(), folder = album.toString();
        DirectoryIndex index = new DirectoryIndex();
        index.replace(volume, volume, DiskScan.scan(root, root, () -> {}, n -> {}));
        DiskScan.Totals sibling = index.get(keep.toString());

        Files.delete(clip);
        index.fileRemoved(volume, folder, 30);
        Files.delete(empty);
        index.fileRemoved(volume, folder, 0);
        // No rescan has committed yet.
        assertEquals(4, index.get(folder).bytes);
        assertEquals(1, index.get(folder).files);
        assertEquals(4, index.get(album.getParent().toString()).bytes);
        assertEquals(21, index.get(volume).bytes);
        assertEquals(2, index.get(volume).files);
        assertEquals(3, index.get(volume).folders);

        index.replace(volume, folder, DiskScan.scan(root, album, () -> {}, n -> {}));
        assertEquals(21, index.get(volume).bytes);
        assertEquals(2, index.get(volume).files);
        Files.write(album.resolve("new"), new byte[7]);
        index.replace(volume, folder, DiskScan.scan(root, album, () -> {}, n -> {}));
        assertEquals(28, index.get(volume).bytes);
        assertEquals(3, index.get(volume).files);
        assertSame(sibling, index.get(keep.toString()));
    }

    @Test
    public void largeFileDirectlyOnVolumeKeepsDirectoryAndSkipCounts() throws Exception {
        String root = temp.newFolder().toString();
        DirectoryIndex index = new DirectoryIndex();
        index.replace(root, root, Map.of(root, new DiskScan.Totals(1L << 34, 1, 5, 2)));
        index.fileRemoved(root, root, 1L << 34);
        DiskScan.Totals remaining = index.get(root);
        assertEquals(0, remaining.bytes);
        assertEquals(0, remaining.files);
        assertEquals(5, remaining.folders);
        assertEquals(2, remaining.skipped);
    }

    @Test
    public void staleOrAbsentBranchCannotSubtractFromSibling() throws Exception {
        Path volume = temp.newFolder().toPath();
        String root = volume.toString(), keep = volume.resolve("keep").toString();
        String changed = volume.resolve("changed").toString();
        DiskScan.Totals sibling = new DiskScan.Totals(100, 2, 0, 0);
        DirectoryIndex index = new DirectoryIndex();
        index.replace(
                root,
                root,
                Map.of(
                        root,
                        new DiskScan.Totals(101, 3, 2, 0),
                        keep,
                        sibling,
                        changed,
                        new DiskScan.Totals(1, 1, 0, 0)));
        index.fileRemoved(root, changed, 12);
        assertNull(index.get(changed));
        assertNull(index.get(root));
        assertSame(sibling, index.get(keep));

        index.replace(root, root, Map.of(root, new DiskScan.Totals(100, 2, 1, 0), keep, sibling));
        index.fileRemoved(root, changed, 0);
        assertNull(index.get(root));
        assertSame(sibling, index.get(keep));
    }
}
