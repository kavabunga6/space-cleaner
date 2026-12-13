package app.spacecleaner;

import android.net.Uri;

/** A MediaStore snapshot. Sizes are bytes, modified is epoch seconds, duration is ms. */
public final class MediaItem {
    public final Uri uri;
    public final String name, folder, volume, mime;
    public final boolean video, screenshot;
    public final long size, modified, duration, generation;
    public final int width, height;

    public MediaItem(
            Uri uri,
            String name,
            String folder,
            String volume,
            String mime,
            long size,
            long modified,
            long duration,
            long generation,
            int width,
            int height) {
        this.uri = uri;
        this.name = name == null ? "" : name;
        this.folder = normalize(folder);
        this.volume = volume == null ? "" : volume;
        this.mime = mime == null ? "" : mime;
        this.size = Math.max(0, size);
        this.modified = modified;
        this.duration = Math.max(0, duration);
        this.generation = generation;
        this.width = Math.max(0, width);
        this.height = Math.max(0, height);
        video = this.mime.regionMatches(true, 0, "video/", 0, 6);
        screenshot =
                !video
                        && (looksLikeScreenshot(this.name, 0)
                                || looksLikeScreenshot(
                                        this.folder, this.folder.lastIndexOf('/') + 1));
    }

    private static String normalize(String path) {
        if (path == null) return "";
        int n = path.length();
        while (n > 0 && path.charAt(n - 1) == '/') n--;
        return path.substring(0, n);
    }

    private static final String[] SCREENSHOT_NAMES = {
        "Screenshot",
        "Screen shot",
        "Screen_shot",
        "Screen-shot",
        "Снимок экрана",
        "Снимки экрана",
        "Скриншот"
    };

    private static boolean looksLikeScreenshot(String value, int offset) {
        for (String prefix : SCREENSHOT_NAMES) {
            if (value.regionMatches(true, offset, prefix, 0, prefix.length())) return true;
        }
        return false;
    }

    boolean matches(MediaItem other) {
        return other != null
                && uri.equals(other.uri)
                && size == other.size
                && generation == other.generation
                && modified == other.modified
                && width == other.width
                && height == other.height
                && duration == other.duration
                && name.equals(other.name)
                && folder.equals(other.folder)
                && volume.equals(other.volume)
                && mime.equals(other.mime);
    }
}
