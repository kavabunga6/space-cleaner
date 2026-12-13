package app.spacecleaner;

import android.content.Context;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.os.UserHandle;

import java.io.ByteArrayOutputStream;
import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.List;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.FutureTask;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.regex.Pattern;

/** Call from worker threads. Listing applications never invokes su. */
public final class Applications {
    private Applications() {}

    public static final class Entry {
        public final String name, packageName, version;
        public final long size, updated;
        public final boolean system, updatedSystem;
        public final ApplicationInfo info;
        private final Identity identity;

        private Entry(PackageManager pm, PackageInfo pkg) {
            info = pkg.applicationInfo;
            identity = Identity.of(pkg);
            packageName = identity.name;
            updated = identity.updated;
            version =
                    pkg.versionName == null ? Long.toString(identity.versionCode) : pkg.versionName;
            updatedSystem = (identity.systemFlags & ApplicationInfo.FLAG_UPDATED_SYSTEM_APP) != 0;
            system = identity.systemFlags != 0;
            String title;
            try {
                title = info.loadLabel(pm).toString().trim();
            } catch (RuntimeException unavailable) {
                title = packageName;
            }
            name = displayName(title, packageName);
            long total = length(info.sourceDir);
            if (info.splitSourceDirs != null) {
                for (String path : info.splitSourceDirs) total += length(path);
            }
            size = total;
        }

        private static long length(String path) {
            if (path == null) return 0;
            try {
                return new File(path).length();
            } catch (SecurityException unavailable) {
                return 0;
            }
        }
    }

    // Labels are supplied by another application. Keep them on one line and strip
    // bidi overrides so a label cannot disguise the package ID or warning below it.
    static String displayName(String label, String fallback) {
        StringBuilder text = new StringBuilder();
        for (int i = 0; i < label.length() && text.length() < 120; ) {
            int cp = label.codePointAt(i);
            i += Character.charCount(cp);
            int type = Character.getType(cp);
            if (type == Character.FORMAT || type == Character.SURROGATE) continue;
            if (type == Character.LINE_SEPARATOR
                    || type == Character.PARAGRAPH_SEPARATOR
                    || Character.isISOControl(cp)
                    || Character.isSpaceChar(cp)) {
                if (text.length() > 0 && text.charAt(text.length() - 1) != ' ') text.append(' ');
            } else {
                text.appendCodePoint(cp);
            }
        }
        String result = text.toString().trim();
        return result.isEmpty() ? fallback : result;
    }

    // Keep an immutable identity independent of the mutable ApplicationInfo used to load icons.
    static final class Identity {
        final String name;
        final int uid, systemFlags;
        final long versionCode, installed, updated;

        Identity(String name, int uid, int flags, long versionCode, long installed, long updated) {
            this.name = name;
            this.uid = uid;
            systemFlags =
                    flags & (ApplicationInfo.FLAG_SYSTEM | ApplicationInfo.FLAG_UPDATED_SYSTEM_APP);
            this.versionCode = versionCode;
            this.installed = installed;
            this.updated = updated;
        }

        static Identity of(PackageInfo pkg) {
            return new Identity(
                    pkg.packageName,
                    pkg.applicationInfo.uid,
                    pkg.applicationInfo.flags,
                    pkg.getLongVersionCode(),
                    pkg.firstInstallTime,
                    pkg.lastUpdateTime);
        }

        boolean matches(Identity current) {
            return name.equals(current.name)
                    && uid == current.uid
                    && systemFlags == current.systemFlags
                    && versionCode == current.versionCode
                    && installed == current.installed
                    && updated == current.updated;
        }
    }

    static boolean allowedName(String self, String packageName, String applicationName) {
        return packageName != null
                && !packageName.equals(self)
                && packageName.equals(applicationName)
                && PACKAGE.matcher(packageName).matches();
    }

    private static boolean eligible(Context context, PackageInfo pkg) {
        ApplicationInfo info = pkg.applicationInfo;
        return info != null
                && !pkg.isApex
                && allowedName(context.getPackageName(), pkg.packageName, info.packageName)
                && (info.flags & ApplicationInfo.FLAG_INSTALLED) != 0
                && UserHandle.getUserHandleForUid(info.uid)
                        .equals(android.os.Process.myUserHandle());
    }

    public static List<Entry> list(Context context) {
        PackageManager pm = context.getPackageManager();
        List<Entry> result = new ArrayList<>();
        for (PackageInfo pkg : pm.getInstalledPackages(0)) {
            if (eligible(context, pkg)) result.add(new Entry(pm, pkg));
        }
        result.sort(
                Comparator.comparingLong((Entry e) -> e.size)
                        .reversed()
                        .thenComparing(e -> e.name, String.CASE_INSENSITIVE_ORDER)
                        .thenComparing(e -> e.packageName));
        return result;
    }

    public static boolean stillInstalled(Context context, Entry selected) {
        try {
            PackageInfo now = context.getPackageManager().getPackageInfo(selected.packageName, 0);
            return eligible(context, now) && selected.identity.matches(Identity.of(now));
        } catch (PackageManager.NameNotFoundException | SecurityException unavailable) {
            return false;
        }
    }

    /** Only after the user deliberately asks to check root access. */
    public static boolean requestRoot() {
        try {
            return runSu("/system/bin/id -u", "0");
        } catch (IOException unavailable) {
            return false;
        }
    }

    private static final Pattern PACKAGE = Pattern.compile("[a-zA-Z0-9_]+(?:\\.[a-zA-Z0-9_]+)*");
    // Android assigns each profile a block of 100,000 UIDs (UserHandle.PER_USER_RANGE).
    private static final int UID_RANGE = 100_000;

    // Resolve user-facing messages in the current Activity, never from raw process output.
    static final class OperationError extends IOException {
        final int messageId;

        OperationError(int messageId) {
            this(messageId, null);
        }

        OperationError(int messageId, Throwable cause) {
            super(cause);
            this.messageId = messageId;
        }
    }

    static String uninstallCommand(int user, Identity selected, String self) throws IOException {
        if (user < 0
                || user > Integer.MAX_VALUE / UID_RANGE
                || selected.uid < 0
                || selected.uid / UID_RANGE != user
                || !allowedName(self, selected.name, selected.name)
                || selected.versionCode < 0
                || selected.versionCode == Long.MAX_VALUE) {
            throw new OperationError(R.string.apps_invalid_package);
        }
        // Package Manager rechecks the exact long version after any su permission dialog.
        return "/system/bin/pm uninstall --user "
                + user
                + " --versionCode "
                + selected.versionCode
                + " "
                + selected.name;
    }

    /** Called only for a confirmed, single selection from this profile's package list. */
    public static void uninstallRoot(Context context, Entry selected) throws IOException {
        int user = android.os.Process.myUid() / UID_RANGE;
        String command = uninstallCommand(user, selected.identity, context.getPackageName());
        if (!stillInstalled(context, selected)) {
            throw new OperationError(R.string.apps_changed);
        }
        if (!runSu(command, "Success")) {
            throw new OperationError(R.string.apps_not_confirmed);
        }
    }

    private static boolean runSu(String command, String expected) throws IOException {
        Process process = new ProcessBuilder("su", "-c", command).redirectErrorStream(true).start();
        try {
            process.getOutputStream().close();
            // Drain the pipe concurrently so a verbose root manager cannot stall the child.
            FutureTask<String> output =
                    new FutureTask<>(
                            () -> {
                                try (InputStream stream = process.getInputStream()) {
                                    ByteArrayOutputStream kept = new ByteArrayOutputStream();
                                    byte[] buffer = new byte[512];
                                    for (int n; (n = stream.read(buffer)) != -1; ) {
                                        kept.write(buffer, 0, Math.min(n, 4096 - kept.size()));
                                    }
                                    return kept.toString(StandardCharsets.UTF_8.name());
                                }
                            });
            Thread reader = new Thread(output, "package-result");
            reader.setDaemon(true);
            reader.start();
            if (!process.waitFor(30, TimeUnit.SECONDS)) {
                throw new OperationError(R.string.apps_root_timeout);
            }
            if (process.exitValue() != 0) return false;
            for (String line : output.get(1, TimeUnit.SECONDS).split("\n")) {
                if (line.trim().equals(expected)) return true;
            }
            return false;
        } catch (InterruptedException stopped) {
            Thread.currentThread().interrupt();
            throw new OperationError(R.string.apps_root_interrupted, stopped);
        } catch (ExecutionException | TimeoutException error) {
            throw new OperationError(R.string.apps_root_unverified, error);
        } finally {
            if (process.isAlive()) process.destroyForcibly();
        }
    }
}
