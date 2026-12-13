package app.spacecleaner;

import android.content.ContentResolver;
import android.content.Context;
import android.content.res.AssetFileDescriptor;
import android.net.Uri;
import android.os.CancellationSignal;

import java.io.IOException;
import java.io.InputStream;
import java.nio.ByteBuffer;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** Read-only scan. Call on a worker thread. Neither file names nor hashes are persisted. */
public final class Duplicates {
    private static final int PREFIX = 64 * 1024;

    private Duplicates() {}

    public interface Progress {
        void update(int done, int total);
    }

    public static final class Result {
        public final List<List<MediaItem>> groups;
        public final int skipped;
        public final long extraBytes;

        private Result(List<List<MediaItem>> matches, int skipped) {
            matches.sort(
                    Comparator.comparingLong(Duplicates::extra)
                            .reversed()
                            .thenComparing(g -> g.get(0).name));
            long total = 0;
            for (List<MediaItem> group : matches) total += extra(group);
            groups = Collections.unmodifiableList(matches);
            this.skipped = skipped;
            extraBytes = total;
        }
    }

    private static long extra(List<MediaItem> group) {
        return (group.size() - 1L) * group.get(0).size;
    }

    public static Result find(
            Context context, List<MediaItem> items, CancellationSignal signal, Progress progress) {
        ContentResolver resolver = context.getContentResolver();
        return scan(
                items,
                item -> {
                    AssetFileDescriptor fd =
                            resolver.openAssetFileDescriptor(item.uri, "r", signal);
                    if (fd == null) throw new IOException("Media unavailable");
                    try {
                        // Closing the stream also closes the underlying descriptor.
                        return fd.createInputStream();
                    } catch (IOException | RuntimeException e) {
                        fd.close();
                        throw e;
                    }
                },
                signal::throwIfCanceled,
                progress);
    }

    interface Source {
        InputStream open(MediaItem item) throws IOException;
    }

    static Result scan(List<MediaItem> items, Source source, Runnable check, Progress progress) {
        Map<Long, List<MediaItem>> bySize = new HashMap<>();
        Set<Uri> seen = new HashSet<>();
        for (MediaItem item : items) {
            check.run();
            if (item.size > 0 && (item.uri == null || seen.add(item.uri))) {
                bySize.computeIfAbsent(item.size, k -> new ArrayList<>()).add(item);
            }
        }
        bySize.values().removeIf(files -> files.size() < 2);
        int total = 0;
        for (List<MediaItem> files : bySize.values()) total += files.size();
        progress.update(0, total);
        Scanner scanner = new Scanner(source, check, progress, total);
        for (List<MediaItem> files : bySize.values()) {
            boolean small = files.get(0).size <= PREFIX;
            for (List<MediaItem> samePrefix : scanner.partition(files, small)) {
                if (samePrefix.size() == 1) {
                    if (!small) scanner.complete();
                } else if (small) {
                    // For a small file the prefix already covered every byte.
                    scanner.add(samePrefix);
                } else {
                    for (List<MediaItem> sameHash : scanner.partition(samePrefix, true)) {
                        if (sameHash.size() > 1) scanner.add(sameHash);
                    }
                }
            }
        }
        check.run();
        return new Result(scanner.matches, scanner.skipped);
    }

    private static final class Scanner {
        final Source source;
        final Runnable check;
        final Progress progress;
        final int total;
        final byte[] buffer = new byte[PREFIX];
        final MessageDigest sha;
        final List<List<MediaItem>> matches = new ArrayList<>();
        int skipped, done;
        long lastUpdate = System.nanoTime();

        Scanner(Source source, Runnable check, Progress progress, int total) {
            this.source = source;
            this.check = check;
            this.progress = progress;
            this.total = total;
            try {
                sha = MessageDigest.getInstance("SHA-256");
            } catch (NoSuchAlgorithmException impossible) {
                throw new AssertionError(impossible);
            }
        }

        void add(List<MediaItem> group) {
            group.sort(
                    Comparator.comparingLong((MediaItem f) -> f.modified)
                            .thenComparing(f -> f.folder)
                            .thenComparing(f -> f.name));
            matches.add(Collections.unmodifiableList(group));
        }

        void complete() {
            done++;
            long now = System.nanoTime();
            if (done == total || now - lastUpdate >= 180_000_000L) {
                progress.update(done, total);
                lastUpdate = now;
            }
        }

        Iterable<List<MediaItem>> partition(List<MediaItem> files, boolean full) {
            Map<ByteBuffer, List<MediaItem>> groups = new HashMap<>();
            for (MediaItem item : files) {
                check.run();
                try {
                    ByteBuffer key = digest(item, full);
                    groups.computeIfAbsent(key, k -> new ArrayList<>()).add(item);
                    if (full) complete();
                } catch (IOException | SecurityException | IllegalArgumentException e) {
                    check.run();
                    skipped++;
                    complete();
                }
            }
            return groups.values();
        }

        ByteBuffer digest(MediaItem item, boolean full) throws IOException {
            sha.reset();
            long remaining = full ? item.size : PREFIX;
            try (InputStream stream = source.open(item)) {
                while (remaining > 0) {
                    check.run();
                    int count = stream.read(buffer, 0, (int) Math.min(remaining, buffer.length));
                    if (count <= 0) throw new IOException("Short read");
                    sha.update(buffer, 0, count);
                    remaining -= count;
                }
                check.run();
                if (full && stream.read() != -1) throw new IOException("Size changed");
            }
            return ByteBuffer.wrap(sha.digest());
        }
    }
}
