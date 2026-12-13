package app.spacecleaner;

import static org.junit.Assert.*;

import org.junit.Assume;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.channels.FileChannel;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardOpenOption;
import java.util.ArrayList;
import java.util.List;
import java.util.Map;
import java.util.concurrent.CancellationException;
import java.util.concurrent.atomic.AtomicInteger;

public class DiskScanTest {
    @Rule public TemporaryFolder temp = new TemporaryFolder();

    private Path volume() throws IOException {
        return temp.newFolder("volume").toPath().toRealPath();
    }

    private static Map<String, DiskScan.Totals> scan(Path volume, Path folder) throws IOException {
        return DiskScan.scan(volume, folder, () -> {}, files -> {});
    }

    private static void totals(
            Map<String, DiskScan.Totals> map,
            Path folder,
            long bytes,
            int files,
            int folders,
            int skipped) {
        DiskScan.Totals value = map.get(folder.toString());
        assertNotNull(folder.toString(), value);
        assertEquals(bytes, value.bytes);
        assertEquals(files, value.files);
        assertEquals(folders, value.folders);
        assertEquals(skipped, value.skipped);
    }

    @Test
    public void recursiveTotalsExcludeFilesFromTheDirectoryMap() throws IOException {
        Path root = volume();
        Path parent = Files.createDirectory(root.resolve("Фотографии"));
        Path empty = Files.createDirectory(parent.resolve("empty"));
        Path album = Files.createDirectory(parent.resolve("album"));
        Files.write(root.resolve("root.txt"), new byte[9]);
        Files.write(parent.resolve("empty.txt"), new byte[0]);
        Path file = Files.write(album.resolve("one.jpg"), new byte[7]);
        assertEquals(7, DiskScan.inspect(root, file).size());
        assertTrue(DiskScan.inspect(root, empty).isDirectory());
        Map<String, DiskScan.Totals> all = scan(root, root);
        assertEquals(4, all.size());
        assertFalse(all.containsKey(file.toString()));
        totals(all, root, 16, 3, 3, 0);
        totals(all, parent, 7, 2, 2, 0);
        totals(all, empty, 0, 0, 0, 0);
        totals(all, album, 7, 1, 0, 0);

        Files.write(file, new byte[11]);
        Map<String, DiskScan.Totals> partial = scan(root, parent);
        assertEquals(3, partial.size());
        assertFalse(partial.containsKey(root.toString()));
        totals(partial, parent, 11, 2, 2, 0);
        totals(all, parent, 7, 2, 2, 0);
        assertThrows(IOException.class, () -> scan(root, file));
    }

    @Test
    public void excludesOnlyVolumeLevelPrivateAreasIgnoringCase() throws IOException {
        Path root = volume();
        Path android = Files.createDirectory(root.resolve("AnDrOiD"));
        for (String name : new String[] {"dAtA", "ObB", "SANDBOX"}) {
            Path hidden = Files.createDirectory(android.resolve(name));
            Path file = Files.write(hidden.resolve("private"), new byte[20]);
            assertFalse(DiskScan.permitted(root, hidden));
            assertFalse(DiskScan.permitted(root, file));
            assertThrows(IOException.class, () -> DiskScan.inspect(root, file));
            assertThrows(IOException.class, () -> scan(root, hidden));
        }
        Path shared = Files.createDirectory(android.resolve("media"));
        Files.write(shared.resolve("one.mp4"), new byte[32]);
        Path ordinary = Files.createDirectories(root.resolve("Documents/example/Android/data"));
        Files.write(ordinary.resolve("two.jpg"), new byte[6]);
        assertTrue(DiskScan.permitted(root, shared));
        assertTrue(DiskScan.permitted(root, android.resolve("database")));
        assertTrue(DiskScan.permitted(root, ordinary));
        Map<String, DiskScan.Totals> all = scan(root, root);
        totals(all, android, 32, 1, 1, 3);
        totals(all, root, 38, 2, 6, 3);
        totals(all, ordinary, 6, 1, 0, 0);
        totals(scan(root, android), android, 32, 1, 1, 3);
        totals(scan(root, shared), shared, 32, 1, 0, 0);
    }

    @Test
    public void rejectsRelativeUnnormalizedAndSiblingPaths() throws IOException {
        Path root = volume();
        assertTrue(DiskScan.permitted(root, root));
        Path sibling = Files.createDirectory(root.resolveSibling("volume-two"));
        for (Path invalid :
                new Path[] {
                    sibling,
                    root.resolve(".."),
                    root.resolve("./folder"),
                    root.resolve("folder/../other"),
                    root.getFileName()
                }) {
            assertFalse(DiskScan.permitted(root, invalid));
            assertThrows(IOException.class, () -> DiskScan.inspect(root, invalid));
            assertThrows(IOException.class, () -> scan(root, invalid));
        }
        assertFalse(DiskScan.permitted(root.getFileName(), root));
        assertFalse(DiskScan.permitted(root.resolve("."), root));
    }

    @Test
    public void neverFollowsLinksAtOrBelowTheRoot() throws IOException {
        Path root = volume();
        Path sub = Files.createDirectory(root.resolve("folder"));
        Path outside = Files.createDirectory(root.resolveSibling("outside"));
        Path secret = Files.write(outside.resolve("secret"), new byte[7]);
        Path link = sub.resolve("link");
        try {
            Files.createSymbolicLink(link, outside);
        } catch (IOException | UnsupportedOperationException | SecurityException unavailable) {
            // Some Windows test hosts need Developer Mode to create a symbolic link.
            Assume.assumeNoException(unavailable);
        }
        Path loop = sub.resolve("loop");
        Path fileLink = root.resolve("file-link");
        try {
            Files.createSymbolicLink(loop, root);
            Files.createSymbolicLink(fileLink, secret);
            assertThrows(IOException.class, () -> DiskScan.inspect(root, link.resolve("secret")));
            assertThrows(IOException.class, () -> DiskScan.inspect(root, fileLink));
            assertThrows(IOException.class, () -> scan(root, link));
            assertThrows(IOException.class, () -> scan(link, link));
            Map<String, DiskScan.Totals> all = scan(root, root);
            totals(all, root, 0, 0, 1, 3);
            totals(all, sub, 0, 0, 0, 2);
            assertEquals(2, all.size());
        } finally {
            Files.deleteIfExists(loop);
            Files.deleteIfExists(fileLink);
            Files.deleteIfExists(link);
        }
    }

    @Test
    public void disappearingDirectoryCountsAsOneSkip() throws IOException {
        Path root = volume();
        Path empty = Files.createDirectory(root.resolve("empty"));
        AtomicInteger polls = new AtomicInteger();
        Map<String, DiskScan.Totals> all =
                DiskScan.scan(
                        root,
                        root,
                        () -> {
                            if (polls.incrementAndGet() == 2) assertTrue(empty.toFile().delete());
                        },
                        count -> {});
        totals(all, root, 0, 0, 0, 1);
        assertEquals(1, all.size());
    }

    @Test
    public void replacementDirectoryIsNotScannedUnderTheOldIdentity() throws IOException {
        Path root = volume();
        Path folder = Files.createDirectory(root.resolve("folder"));
        // The Windows JDK lacks file keys. Android and Linux supply both device and inode.
        Assume.assumeNotNull(DiskScan.inspect(root, folder).fileKey());
        AtomicInteger polls = new AtomicInteger();
        Map<String, DiskScan.Totals> all =
                DiskScan.scan(
                        root,
                        root,
                        () -> {
                            if (polls.incrementAndGet() != 2) return;
                            try {
                                Files.move(folder, root.resolve("moved"));
                                Files.createDirectory(folder);
                                Files.write(folder.resolve("unseen"), new byte[42]);
                            } catch (IOException e) {
                                throw new java.io.UncheckedIOException(e);
                            }
                        },
                        n -> {});
        totals(all, root, 0, 0, 0, 1);
        assertEquals(1, all.size());
    }

    @Test
    public void cancellationInterruptsWideDirectoriesWithoutRetry() throws IOException {
        Path root = volume();
        for (int i = 0; i < 140; i++) Files.createFile(root.resolve("file-" + i));
        AtomicInteger polls = new AtomicInteger();
        assertThrows(
                CancellationException.class,
                () ->
                        DiskScan.scan(
                                root,
                                root,
                                () -> {
                                    if (polls.incrementAndGet() == 2)
                                        throw new CancellationException();
                                },
                                count -> {}));
        assertEquals(2, polls.get());
        List<Integer> updates = new ArrayList<>();
        long start = System.nanoTime();
        totals(DiskScan.scan(root, root, () -> {}, updates::add), root, 0, 140, 0, 0);
        assertTrue(updates.size() <= (System.nanoTime() - start) / 250_000_000L);
    }

    @Test
    public void countsLogicalSizesLargerThanFourGiB() throws IOException {
        Path root = volume();
        // Only use a sparse test file on filesystems known to support holes.
        String fs;
        try {
            fs = Files.getFileStore(root).type();
        } catch (SecurityException unavailable) {
            // Android blocks getFileStore. Do not risk allocating 4 GiB without a sparse-file
            // check.
            Assume.assumeNoException(unavailable);
            return;
        }
        Assume.assumeTrue(fs.matches("(?i)ntfs|apfs|ext[234]|xfs|btrfs|tmpfs|overlay"));
        Path folder = Files.createDirectory(root.resolve("archive"));
        long offset = 1L << 32;
        try (FileChannel file =
                FileChannel.open(
                        folder.resolve("big"),
                        StandardOpenOption.CREATE_NEW,
                        StandardOpenOption.WRITE,
                        StandardOpenOption.SPARSE)) {
            file.position(offset);
            file.write(ByteBuffer.wrap(new byte[] {1}));
        }
        Files.write(root.resolve("small"), new byte[2]);
        Map<String, DiskScan.Totals> all = scan(root, root);
        totals(all, root, offset + 3, 2, 1, 0);
        totals(all, folder, offset + 1, 1, 0, 0);
    }
}
