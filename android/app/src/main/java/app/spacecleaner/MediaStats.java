package app.spacecleaner;

import java.util.ArrayList;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.List;
import java.util.Map;

/** Snapshot of just the media visible to the app. Screenshots are a subset of photos. */
public final class MediaStats {
    public final long bytes, photoBytes, videoBytes, screenshotBytes;
    public final long primaryPhotoBytes, primaryVideoBytes;
    public final int photos, videos, screenshots;
    public final List<Album> albums;

    public static final class Album {
        public final String name, folder, volume;
        public final long bytes;
        public final List<MediaItem> items;

        private Album(List<MediaItem> files) {
            MediaItem first = files.get(0);
            folder = first.folder;
            volume = first.volume;
            name = folder.isEmpty() ? "/" : folder.substring(folder.lastIndexOf('/') + 1);
            long total = 0;
            for (MediaItem file : files) total += Math.max(0, file.size);
            bytes = total;
            files.sort(Comparator.comparingLong((MediaItem item) -> item.size).reversed());
            items = Collections.unmodifiableList(files);
        }
    }

    public MediaStats(List<MediaItem> all) {
        long photoSize = 0, videoSize = 0, screenshotSize = 0;
        long primaryPhotos = 0, primaryVideos = 0;
        int photoCount = 0, videoCount = 0, screenshotCount = 0;
        Map<String, List<MediaItem>> folders = new HashMap<>();
        for (MediaItem item : all) {
            long size = Math.max(0, item.size);
            if ("external_primary".equals(item.volume)) {
                if (item.video) primaryVideos += size;
                else primaryPhotos += size;
            }
            if (item.video) {
                videoCount++;
                videoSize += size;
            } else {
                photoCount++;
                photoSize += size;
                if (item.screenshot) {
                    screenshotCount++;
                    screenshotSize += size;
                }
            }
            // A card can have exactly the same DCIM/Camera path as internal storage.
            folders.computeIfAbsent(item.volume + '\0' + item.folder, k -> new ArrayList<>())
                    .add(item);
        }
        photos = photoCount;
        videos = videoCount;
        screenshots = screenshotCount;
        photoBytes = photoSize;
        primaryPhotoBytes = primaryPhotos;
        primaryVideoBytes = primaryVideos;
        videoBytes = videoSize;
        screenshotBytes = screenshotSize;
        bytes = photoSize + videoSize;
        List<Album> result = new ArrayList<>(folders.size());
        for (List<MediaItem> files : folders.values()) result.add(new Album(files));
        result.sort(
                Comparator.comparingLong((Album a) -> a.bytes)
                        .reversed()
                        .thenComparing(a -> a.folder)
                        .thenComparing(a -> a.volume));
        albums = Collections.unmodifiableList(result);
    }
}
