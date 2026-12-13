package app.spacecleaner;

import java.io.IOException;
import java.nio.file.AccessDeniedException;
import java.nio.file.DirectoryIteratorException;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.NotDirectoryException;
import java.nio.file.Path;
import java.nio.file.SecureDirectoryStream;
import java.nio.file.attribute.BasicFileAttributeView;
import java.nio.file.attribute.BasicFileAttributes;
import java.util.ArrayDeque;
import java.util.HashMap;
import java.util.Map;
import java.util.Objects;
import java.util.function.IntConsumer;

/** Directory totals for a selected subtree of one shared storage volume. */
final class DiskScan {
    private DiskScan() {}

    static final class Totals {
        final long bytes;
        final int files, folders, skipped;

        Totals(long bytes, int files, int folders, int skipped) {
            this.bytes = bytes;
            this.files = files;
            this.folders = folders;
            this.skipped = skipped;
        }
    }

    // On case-insensitive storage a different spelling must not bypass the exclusion.
    private static boolean restricted(String name) {
        return "data".equalsIgnoreCase(name)
                || "obb".equalsIgnoreCase(name)
                || "sandbox".equalsIgnoreCase(name);
    }

    /** Lexical gate only. Reject non-normalized input rather than resolving ".." across a link. */
    static boolean permitted(Path volume, Path path) {
        if (volume == null
                || path == null
                || !volume.isAbsolute()
                || !path.isAbsolute()
                || !volume.equals(volume.normalize())
                || !path.equals(path.normalize())
                || !path.startsWith(volume)) return false;
        int base = volume.getNameCount();
        return path.getNameCount() < base + 2
                || !"Android".equalsIgnoreCase(path.getName(base).toString())
                || !restricted(path.getName(base + 1).toString());
    }

    private static BasicFileAttributes attributes(Path path) throws IOException {
        try {
            return Files.readAttributes(path, BasicFileAttributes.class, LinkOption.NOFOLLOW_LINKS);
        } catch (SecurityException denied) {
            throw new AccessDeniedException(path.toString());
        }
    }

    // Enumerate and stat through the same directory handle. A queued directory may
    // have been replaced, or one of its ancestors redirected, since its discovery.
    static void verifyDirectory(DirectoryStream<Path> opened, Path path, Object expectedKey)
            throws IOException {
        BasicFileAttributes live =
                opened instanceof SecureDirectoryStream<Path> dir
                        ? dir.getFileAttributeView(BasicFileAttributeView.class).readAttributes()
                        : attributes(path);
        if (!live.isDirectory() || !Objects.equals(expectedKey, live.fileKey()))
            throw new NotDirectoryException(path.toString());
    }

    static BasicFileAttributes childAttributes(DirectoryStream<Path> opened, Path path)
            throws IOException {
        if (opened instanceof SecureDirectoryStream<Path> dir)
            return dir.getFileAttributeView(
                            path.getFileName(),
                            BasicFileAttributeView.class,
                            LinkOption.NOFOLLOW_LINKS)
                    .readAttributes();
        return attributes(path);
    }

    /** Check every component of a caller-supplied path, starting at the trusted mount path. */
    static BasicFileAttributes inspect(Path volume, Path path) throws IOException {
        if (!permitted(volume, path)) throw new AccessDeniedException(String.valueOf(path));
        Path current = volume;
        BasicFileAttributes info = attributes(current);
        if (!info.isDirectory()) throw new NotDirectoryException(current.toString());
        for (int i = volume.getNameCount(); i < path.getNameCount(); i++) {
            current = current.resolve(path.getName(i));
            info = attributes(current);
            if (info.isDirectory()) continue;
            if (!info.isRegularFile()) throw new AccessDeniedException(current.toString());
            if (i + 1 < path.getNameCount()) throw new NotDirectoryException(current.toString());
        }
        return info;
    }

    private static final class Progress {
        final Runnable check;
        final IntConsumer report;
        int files, steps;
        long last = System.nanoTime();

        Progress(Runnable check, IntConsumer report) {
            this.check = check;
            this.report = report;
        }

        void poll() {
            check.run();
            long now = System.nanoTime();
            if (now - last >= 250_000_000L) {
                last = now;
                report.accept(files);
            }
        }
    }

    private record Pending(Path path, Object key) {}

    private static final class Frame {
        final Path path;
        ArrayDeque<Pending> children;
        long bytes;
        int files, folders, skipped;

        Frame(Path path) {
            this.path = path;
        }

        void include(Frame child) {
            bytes += child.bytes;
            files += child.files;
            folders += child.folders + 1;
            skipped += child.skipped;
        }
    }

    private static DirectoryStream<Path> open(Path folder) throws IOException {
        try {
            return Files.newDirectoryStream(folder);
        } catch (SecurityException denied) {
            throw new AccessDeniedException(folder.toString());
        }
    }

    private static Frame read(Path volume, Path folder, Object expectedKey, Progress progress)
            throws IOException {
        Frame frame = new Frame(folder);
        boolean androidRoot =
                folder.getNameCount() == volume.getNameCount() + 1
                        && "Android".equalsIgnoreCase(folder.getFileName().toString());
        try (DirectoryStream<Path> entries = open(folder)) {
            verifyDirectory(entries, folder, expectedKey);
            for (Path child : entries) {
                if ((++progress.steps & 63) == 0) progress.poll();
                if (androidRoot && restricted(child.getFileName().toString())) {
                    frame.skipped++;
                    continue;
                }
                BasicFileAttributes info;
                try {
                    info = childAttributes(entries, child);
                } catch (IOException | SecurityException inaccessible) {
                    frame.skipped++;
                    continue;
                }
                if (info.isRegularFile()) {
                    frame.bytes += info.size();
                    frame.files++;
                    progress.files++;
                } else if (info.isDirectory()) {
                    if (frame.children == null) frame.children = new ArrayDeque<>();
                    frame.children.addLast(new Pending(child, info.fileKey()));
                } else {
                    frame.skipped++;
                }
            }
        } catch (DirectoryIteratorException failure) {
            throw failure.getCause();
        }
        return frame;
    }

    static Map<String, Totals> scan(Path volume, Path folder, Runnable check, IntConsumer report)
            throws IOException {
        Progress progress = new Progress(check, report);
        progress.poll();
        BasicFileAttributes top = inspect(volume, folder);
        if (!top.isDirectory()) throw new NotDirectoryException(folder.toString());
        Map<String, Totals> result = new HashMap<>();
        // Close each stream before descending. Retain only pending directory paths, never files.
        ArrayDeque<Frame> stack = new ArrayDeque<>();
        stack.push(read(volume, folder, top.fileKey(), progress));
        while (!stack.isEmpty()) {
            progress.poll();
            Frame frame = stack.peek();
            if (frame.children != null && !frame.children.isEmpty()) {
                Pending next = frame.children.removeLast();
                int previous = progress.files;
                try {
                    // A directory may have become a link while waiting in the stack.
                    if (attributes(next.path()).isDirectory())
                        stack.push(read(volume, next.path(), next.key(), progress));
                    else frame.skipped++;
                } catch (IOException inaccessible) {
                    progress.files = previous;
                    frame.skipped++;
                }
                continue;
            }
            stack.pop();
            result.put(
                    frame.path.toString(),
                    new Totals(frame.bytes, frame.files, frame.folders, frame.skipped));
            if (!stack.isEmpty()) stack.peek().include(frame);
        }
        return result;
    }
}
