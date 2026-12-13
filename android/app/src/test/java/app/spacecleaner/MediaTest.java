package app.spacecleaner;

import static org.junit.Assert.*;

import org.junit.Test;

import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;
import java.util.concurrent.CancellationException;

public class MediaTest {
    private static MediaItem photo(String name, long size, long modified) {
        return new MediaItem(
                null,
                name,
                "DCIM/Camera",
                "external_primary",
                "image/jpeg",
                size,
                modified,
                0,
                1,
                1280,
                720);
    }

    @Test
    public void totalsCountScreenshotsOnlyOnceAndSeparateVolumes() {
        MediaItem image = photo("sun.jpg", 5, 1);
        MediaItem movie =
                new MediaItem(
                        null,
                        "clip.mp4",
                        "DCIM/Camera",
                        "external_primary",
                        "video/mp4",
                        150,
                        2,
                        123,
                        1,
                        640,
                        480);
        MediaItem card =
                new MediaItem(
                        null,
                        "sun.jpg",
                        "DCIM/Camera",
                        "card",
                        "image/jpeg",
                        70,
                        3,
                        0,
                        1,
                        600,
                        400);
        MediaItem shot =
                new MediaItem(
                        null,
                        "Screenshot_20250101.png",
                        "Pictures/Screenshots",
                        "external_primary",
                        "image/png",
                        12,
                        4,
                        0,
                        1,
                        1080,
                        2000);
        MediaStats stats = new MediaStats(Arrays.asList(shot, image, card, movie));
        assertEquals(237, stats.bytes);
        assertEquals(87, stats.photoBytes);
        assertEquals(17, stats.primaryPhotoBytes);
        assertEquals(150, stats.primaryVideoBytes);
        assertEquals(150, stats.videoBytes);
        assertEquals(12, stats.screenshotBytes);
        assertEquals(3, stats.photos);
        assertEquals(1, stats.videos);
        assertEquals(1, stats.screenshots);
        assertEquals(3, stats.albums.size());
        assertEquals("Camera", stats.albums.get(0).name);
        assertEquals(155, stats.albums.get(0).bytes);
        assertEquals(movie, stats.albums.get(0).items.get(0));
        assertEquals("card", stats.albums.get(1).volume);
    }

    @Test
    public void identicalPrefixNeedsFullHashAndUniqueSizesAreNeverOpened() {
        int size = 200_000;
        MediaItem original = photo("old", size, 1);
        MediaItem copy = photo("copy", size, 2);
        MediaItem differentTail = photo("different", size, 3);
        MediaItem differentPrefix = photo("other", size, 4);
        List<MediaItem> inputs =
                Arrays.asList(
                        photo("zero", 0, 1),
                        photo("empty", 0, 2),
                        copy,
                        photo("only", 33, 1),
                        differentTail,
                        original,
                        differentPrefix,
                        photo("small-copy", 3, 2),
                        photo("small-original", 3, 1),
                        photo("small-3", 3, 3));
        List<Integer> updates = new ArrayList<>();
        int[] opens = {0};
        Duplicates.Result result =
                Duplicates.scan(
                        inputs,
                        item -> {
                            assertTrue(item.size == size || item.size == 3);
                            byte[] data = new byte[(int) item.size];
                            if (item == differentTail) data[size - 1] = 45;
                            if (item == differentPrefix) data[0] = 45;
                            opens[0]++;
                            return new ByteArrayInputStream(data);
                        },
                        () -> {},
                        (done, total) -> {
                            assertEquals(7, total);
                            updates.add(done);
                        });
        assertEquals(10, opens[0]); // 4 prefixes, 3 matching full files and 3 short files
        assertEquals(7, updates.get(updates.size() - 1).intValue());
        assertEquals(2, result.groups.size());
        assertEquals(Arrays.asList(original, copy), result.groups.get(0));
        assertEquals("small-original", result.groups.get(1).get(0).name);
        assertEquals(size + 6, result.extraBytes);
        assertEquals(0, result.skipped);
    }

    @Test
    public void changedAndInaccessibleFilesAreSkipped() {
        List<MediaItem> files =
                Arrays.asList(
                        photo("short", 4, 1),
                        photo("grown", 4, 2),
                        photo("unreadable", 4, 3),
                        photo("valid", 4, 4),
                        photo("copy", 4, 5));
        Duplicates.Result result =
                Duplicates.scan(
                        files,
                        item -> {
                            if (item == files.get(2)) throw new IOException();
                            return new ByteArrayInputStream(
                                    new byte
                                            [item == files.get(0)
                                                    ? 2
                                                    : item == files.get(1) ? 5 : 4]);
                        },
                        () -> {},
                        (d, t) -> {});
        assertEquals(3, result.skipped);
        assertEquals(1, result.groups.size());
        assertEquals(4, result.extraBytes);
        assertEquals(files.subList(3, 5), result.groups.get(0));
    }

    @Test
    public void cancellingMidReadClosesTheStream() {
        boolean[] state = new boolean[2];
        try {
            Duplicates.scan(
                    Arrays.asList(photo("1", 250_000, 1), photo("2", 250_000, 2)),
                    item ->
                            new ByteArrayInputStream(new byte[250_000]) {
                                @Override
                                public int read(byte[] b, int off, int len) {
                                    state[0] = true;
                                    return super.read(b, off, len);
                                }

                                @Override
                                public void close() {
                                    state[1] = true;
                                }
                            },
                    () -> {
                        if (state[0]) throw new CancellationException();
                    },
                    (d, t) -> {});
            fail("Cancellation must interrupt the scan");
        } catch (CancellationException expected) {
            assertTrue(state[1]);
        }
    }
}
