package app.spacecleaner;

import android.content.ContentResolver;
import android.content.Context;
import android.graphics.Bitmap;
import android.net.Uri;
import android.os.CancellationSignal;
import android.os.Handler;
import android.os.Looper;
import android.os.Process;
import android.util.LruCache;
import android.util.Size;
import android.widget.ImageView;

import java.io.IOException;
import java.lang.ref.WeakReference;
import java.util.WeakHashMap;
import java.util.concurrent.ArrayBlockingQueue;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;

/** Call from the main thread. The adapter owns the ImageView's scale type and placeholder. */
public final class Thumbnails implements AutoCloseable {
    private final ContentResolver resolver;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final WeakHashMap<ImageView, Request> pending = new WeakHashMap<>();
    private final ThreadPoolExecutor workers =
            new ThreadPoolExecutor(
                    3,
                    3,
                    20,
                    TimeUnit.SECONDS,
                    new ArrayBlockingQueue<>(96),
                    task ->
                            new Thread(
                                    () -> {
                                        Process.setThreadPriority(
                                                Process.THREAD_PRIORITY_BACKGROUND);
                                        task.run();
                                    },
                                    "media-thumbnail"));
    private final LruCache<String, Bitmap> cache;
    private boolean closed;

    public Thumbnails(Context context) {
        resolver = context.getApplicationContext().getContentResolver();
        workers.allowCoreThreadTimeOut(true);
        int budget = (int) Math.min(32L << 20, Runtime.getRuntime().maxMemory() / 10);
        cache =
                new LruCache<String, Bitmap>(budget) {
                    @Override
                    protected int sizeOf(String key, Bitmap value) {
                        return value.getAllocationByteCount();
                    }
                };
    }

    public void show(ImageView target, MediaItem item, int pixels) {
        if (closed || item == null || item.uri == null) {
            clear(target);
            return;
        }
        int side = Math.max(1, Math.min(1536, pixels));
        String key =
                item.uri
                        + "|"
                        + item.generation
                        + "|"
                        + item.modified
                        + "|"
                        + item.size
                        + "|"
                        + side;
        Request current = pending.get(target);
        if (current != null && current.key.equals(key)) return;
        clear(target);
        Bitmap hit = cache.get(key);
        if (hit != null) {
            target.setImageBitmap(hit);
            return;
        }
        Request next = new Request(target, item.uri, key, side);
        pending.put(target, next);
        next.enqueue();
    }

    public void clear(ImageView target) {
        Request request = pending.remove(target);
        if (request != null) request.cancel();
        target.setImageDrawable(null);
    }

    @Override
    public void close() {
        closed = true;
        for (Request request : pending.values()) request.cancel();
        pending.clear();
        workers.shutdownNow();
        cache.evictAll();
    }

    private final class Request implements Runnable {
        final WeakReference<ImageView> view;
        final Uri uri;
        final String key;
        final int side;
        final CancellationSignal signal = new CancellationSignal();

        Request(ImageView view, Uri uri, String key, int side) {
            this.view = new WeakReference<>(view);
            this.uri = uri;
            this.key = key;
            this.side = side;
        }

        void enqueue() {
            if (closed || signal.isCanceled() || view.get() == null) return;
            try {
                workers.execute(this);
            } catch (RejectedExecutionException full) {
                // Never let a full queue run bitmap decoding on the UI thread.
                main.postDelayed(this::enqueue, 80);
            }
        }

        void cancel() {
            workers.remove(this);
            signal.cancel();
        }

        @Override
        public void run() {
            if (signal.isCanceled() || view.get() == null) return;
            try {
                Bitmap bitmap = resolver.loadThumbnail(uri, new Size(side, side), signal);
                if (!signal.isCanceled()) main.post(() -> finish(bitmap));
            } catch (IOException | RuntimeException unavailable) {
                // The provider may reject a damaged file or a recently revoked grant.
                if (!signal.isCanceled()) main.post(() -> finish(null));
            }
        }

        void finish(Bitmap bitmap) {
            ImageView target = view.get();
            if (closed || target == null || pending.get(target) != this) return;
            pending.remove(target);
            if (bitmap == null) return;
            cache.put(key, bitmap);
            target.setImageBitmap(bitmap);
        }
    }
}
