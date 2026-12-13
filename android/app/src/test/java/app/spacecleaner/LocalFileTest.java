package app.spacecleaner;

import static org.junit.Assert.*;

import org.junit.Assume;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;

import java.io.IOException;
import java.io.UncheckedIOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.SecureDirectoryStream;
import java.nio.file.attribute.BasicFileAttributes;
import java.nio.file.attribute.FileTime;
import java.util.concurrent.CancellationException;
import java.util.concurrent.CyclicBarrier;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicInteger;

public class LocalFileTest {
    @Rule public TemporaryFolder temp = new TemporaryFolder();

    private static LocalFile capture(Path root, Path file) throws IOException {
        return new LocalFile(
                DiskScan.inspect(root, file.getParent()).fileKey(), DiskScan.inspect(root, file));
    }

    private static boolean secureDirectory(Path dir) throws IOException {
        try (var stream = Files.newDirectoryStream(dir)) {
            return stream instanceof SecureDirectoryStream<?>;
        }
    }

    @Test
    public void longUnicodePathDeletesOnlyTheChosenNameOrRefusesUnsafeProvider()
            throws IOException {
        Path root = temp.newFolder().toPath().toRealPath();
        Path directory = Files.createDirectory(root.resolve("d".repeat(165)));
        String prefix = "Ж".repeat(118);
        Path file = Files.write(directory.resolve(prefix + "🌍-1.txt"), new byte[7]);
        Path sibling = Files.write(directory.resolve(prefix + "🌍-2.txt"), new byte[9]);
        try {
            assertTrue(file.toString().length() > 260);
            assertEquals(
                    16, DiskScan.scan(root, root, () -> {}, n -> {}).get(root.toString()).bytes);
            boolean supported = secureDirectory(directory);
            assertEquals(supported, capture(root, file).remove(root, file, () -> {}));
            assertEquals(!supported, Files.exists(file));
            assertEquals(9, Files.size(sibling));
        } finally {
            Files.deleteIfExists(file);
            Files.deleteIfExists(sibling);
            Files.deleteIfExists(directory);
        }
    }

    @Test
    public void replacementWithSameNameSizeAndTimestampIsNotTheSelectedFile() throws IOException {
        Path root = temp.newFolder().toPath().toRealPath();
        Path file = Files.write(root.resolve("a"), new byte[8]);
        LocalFile selected = capture(root, file);
        FileTime stamp = Files.getLastModifiedTime(file);
        Files.move(file, root.resolve("old"));
        Files.write(file, new byte[8]);
        Files.setLastModifiedTime(file, stamp);
        assertFalse(selected.sameVersion(capture(root, file)));
        assertFalse(selected.remove(root, file, () -> {}));
        assertEquals(8, Files.size(file));
    }

    @Test
    public void subMillisecondChangesInvalidateTheSelection() throws IOException {
        Path root = temp.newFolder().toPath().toRealPath();
        Path file = Files.createFile(root.resolve("a"));
        long start = System.currentTimeMillis() * 1000;
        Files.setLastModifiedTime(file, FileTime.from(start, TimeUnit.MICROSECONDS));
        BasicFileAttributes before = DiskScan.inspect(root, file);
        LocalFile selected = capture(root, file);
        Files.setLastModifiedTime(file, FileTime.from(start + 300, TimeUnit.MICROSECONDS));
        BasicFileAttributes after = DiskScan.inspect(root, file);
        Assume.assumeFalse(before.lastModifiedTime().equals(after.lastModifiedTime()));
        assertEquals(before.lastModifiedTime().toMillis(), after.lastModifiedTime().toMillis());
        assertFalse(selected.matches(after));
        assertFalse(selected.sameVersion(capture(root, file)));
    }

    @Test
    public void changedParentIsRejectedEvenWhenFileKeyIsUnchanged() throws IOException {
        Path root = temp.newFolder().toPath().toRealPath();
        Path parent = Files.createDirectory(root.resolve("folder"));
        Path file = Files.createFile(parent.resolve("a"));
        LocalFile selected = capture(root, file);
        Path old = Files.move(parent, root.resolve("old"));
        Files.createDirectory(parent);
        Files.move(old.resolve("a"), file);
        assertTrue(selected.matches(DiskScan.inspect(root, file)));
        assertFalse(selected.sameVersion(capture(root, file)));
        assertFalse(selected.remove(root, file, () -> {}));
        assertTrue(Files.exists(file));
    }

    @Test
    public void cancellationAndReplacementAfterOpeningDirectoryPreventUnlink() throws IOException {
        Path root = temp.newFolder().toPath().toRealPath();
        Assume.assumeTrue(secureDirectory(root));
        Path file = Files.write(root.resolve("original"), new byte[2]);
        LocalFile selected = capture(root, file);
        AtomicInteger polls = new AtomicInteger();
        assertThrows(
                CancellationException.class,
                () ->
                        selected.remove(
                                root,
                                file,
                                () -> {
                                    if (polls.incrementAndGet() == 2)
                                        throw new CancellationException();
                                }));
        assertEquals(2, Files.size(file));
        polls.set(0);
        assertFalse(
                selected.remove(
                        root,
                        file,
                        () -> {
                            if (polls.incrementAndGet() != 2) return;
                            try {
                                Files.move(file, root.resolve("moved"));
                                Files.write(file, new byte[9]);
                            } catch (IOException e) {
                                throw new UncheckedIOException(e);
                            }
                        }));
        assertEquals(9, Files.size(file));
        assertEquals(2, Files.size(root.resolve("moved")));
    }

    @Test
    public void movedOpenParentCannotDeleteFromItsNewLocation() throws IOException {
        Path root = temp.newFolder().toPath().toRealPath();
        Assume.assumeTrue(secureDirectory(root));
        Path parent = Files.createDirectory(root.resolve("parent"));
        Path file = Files.createFile(parent.resolve("a"));
        LocalFile selected = capture(root, file);
        Path moved = root.resolve("moved");
        AtomicInteger polls = new AtomicInteger();
        assertFalse(
                selected.remove(
                        root,
                        file,
                        () -> {
                            if (polls.incrementAndGet() != 2) return;
                            try {
                                Files.move(parent, moved);
                                Files.createDirectory(parent);
                                Files.write(file, new byte[9]);
                            } catch (IOException e) {
                                throw new UncheckedIOException(e);
                            }
                        }));
        assertEquals(9, Files.size(file));
        assertTrue(Files.exists(moved.resolve("a")));
    }

    @Test
    public void concurrentRequestsCountOneUnlinkAndRejectRetryAfterRecreation() throws Exception {
        Path root = temp.newFolder().toPath().toRealPath();
        Assume.assumeTrue(secureDirectory(root));
        Path file = Files.createFile(root.resolve("file"));
        LocalFile selected = capture(root, file);
        Path replacement = Files.createFile(root.resolve("replacement"));
        Files.setLastModifiedTime(replacement, Files.getLastModifiedTime(file));
        CyclicBarrier start = new CyclicBarrier(2);
        var executor = Executors.newFixedThreadPool(2);
        try {
            java.util.concurrent.Callable<Boolean> remove =
                    () -> {
                        start.await(5, TimeUnit.SECONDS);
                        try {
                            return selected.remove(root, file, () -> {});
                        } catch (java.nio.file.NoSuchFileException alreadyGone) {
                            return false;
                        }
                    };
            var first = executor.submit(remove);
            var second = executor.submit(remove);
            assertNotEquals(first.get(10, TimeUnit.SECONDS), second.get(10, TimeUnit.SECONDS));
            assertFalse(Files.exists(file));
            Files.move(replacement, file);
            assertFalse(selected.remove(root, file, () -> {}));
            assertTrue(Files.exists(file));
        } finally {
            executor.shutdownNow();
        }
    }

    @Test
    public void replacingParentWithLinkToTheSameDirectoryIsRejected() throws IOException {
        Path root = temp.newFolder().toPath().toRealPath();
        Path parent = Files.createDirectory(root.resolve("folder"));
        Path file = Files.createFile(parent.resolve("a"));
        LocalFile selected = capture(root, file);
        Path moved = Files.move(parent, root.resolve("moved"));
        try {
            Files.createSymbolicLink(parent, moved);
        } catch (IOException | UnsupportedOperationException | SecurityException unavailable) {
            Assume.assumeNoException(unavailable);
        }
        try {
            if (selected.identifiable()) {
                assertThrows(IOException.class, () -> selected.remove(root, file, () -> {}));
            } else assertFalse(selected.remove(root, file, () -> {}));
            assertTrue(Files.exists(moved.resolve("a")));
        } finally {
            Files.deleteIfExists(parent);
        }
    }
}
