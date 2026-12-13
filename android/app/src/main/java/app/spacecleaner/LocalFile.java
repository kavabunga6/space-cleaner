package app.spacecleaner;

import java.io.IOException;
import java.nio.file.DirectoryStream;
import java.nio.file.Files;
import java.nio.file.LinkOption;
import java.nio.file.Path;
import java.nio.file.SecureDirectoryStream;
import java.nio.file.attribute.BasicFileAttributeView;
import java.nio.file.attribute.BasicFileAttributes;
import java.nio.file.attribute.FileTime;
import java.util.Objects;

/** Identity captured when a regular file is listed on a mounted shared volume. */
final class LocalFile {
    private final Object parentKey, key;
    private final FileTime modified;
    private final long bytes;

    LocalFile(Object parentKey, BasicFileAttributes file) {
        this.parentKey = parentKey;
        key = file.fileKey();
        modified = file.lastModifiedTime();
        bytes = file.size();
    }

    boolean identifiable() {
        return parentKey != null && key != null;
    }

    boolean sameVersion(LocalFile other) {
        return identifiable()
                && parentKey.equals(other.parentKey)
                && key.equals(other.key)
                && bytes == other.bytes
                && modified.equals(other.modified);
    }

    boolean matches(BasicFileAttributes live) {
        return live.isRegularFile()
                && Objects.equals(key, live.fileKey())
                && live.size() == bytes
                && modified.equals(live.lastModifiedTime());
    }

    boolean remove(Path volume, Path file, Runnable check) throws IOException {
        check.run();
        if (!identifiable() || !DiskScan.permitted(volume, file) || file.equals(volume))
            return false;
        Path parent = file.getParent();
        if (!parentKey.equals(DiskScan.inspect(volume, parent).fileKey())) return false;
        try (DirectoryStream<Path> opened = Files.newDirectoryStream(parent)) {
            if (!(opened instanceof SecureDirectoryStream<Path> dir)) return false;
            // Both the final stat and unlink must use the SAME directory descriptor.
            // A second absolute-path stat could validate a different directory entirely.
            DiskScan.verifyDirectory(dir, parent, parentKey);
            Path name = file.getFileName();
            BasicFileAttributeView view =
                    dir.getFileAttributeView(
                            name, BasicFileAttributeView.class, LinkOption.NOFOLLOW_LINKS);
            check.run();
            // The descriptor may still be valid after its directory was renamed.
            if (!parentKey.equals(DiskScan.inspect(volume, parent).fileKey())) return false;
            if (!matches(view.readAttributes())) return false;
            // unlinkat cannot remove a directory even if the name changes at the last instant.
            dir.deleteFile(name);
            return true;
        }
    }
}
