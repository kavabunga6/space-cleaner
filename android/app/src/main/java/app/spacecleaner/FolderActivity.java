package app.spacecleaner;

import android.app.Dialog;
import android.content.Context;
import android.content.Intent;
import android.content.UriPermission;
import android.content.pm.PackageManager;
import android.content.res.ColorStateList;
import android.database.Cursor;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.Typeface;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.GradientDrawable;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.CancellationSignal;
import android.os.OperationCanceledException;
import android.os.SystemClock;
import android.provider.DocumentsContract;
import android.provider.DocumentsContract.Document;
import android.text.TextUtils;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowInsets;
import android.widget.ImageButton;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.ProgressBar;
import android.widget.ScrollView;
import android.widget.TextView;
import android.widget.Toast;

import androidx.recyclerview.widget.LinearLayoutManager;
import androidx.recyclerview.widget.RecyclerView;

import java.io.File;
import java.io.IOException;
import java.text.SimpleDateFormat;
import java.util.ArrayList;
import java.util.Collections;
import java.util.Date;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.function.IntConsumer;

/** Browse either a granted SAF tree or one level of a shared storage volume at a time. */
public final class FolderActivity extends LocalizedActivity {
    private static final int PICK = 13;
    private static final int BG = 0xff0e1116,
            PANEL = 0xff191e26,
            FG = 0xfff1f5fb,
            DIM = 0xffa4afbf,
            MINT = 0xff50e0b8,
            RED = 0xffff8691,
            BLUE = 0xff76baff;
    private static final int MATCH = ViewGroup.LayoutParams.MATCH_PARENT;
    private static final int WRAP = ViewGroup.LayoutParams.WRAP_CONTENT;
    private static final String[] COLUMNS = {
        Document.COLUMN_DOCUMENT_ID, Document.COLUMN_DISPLAY_NAME, Document.COLUMN_MIME_TYPE,
        Document.COLUMN_SIZE, Document.COLUMN_LAST_MODIFIED, Document.COLUMN_FLAGS
    };
    private final ExecutorService worker = Executors.newSingleThreadExecutor();
    private CancellationSignal active;
    private Uri tree;
    private String volume, localRoot, localPath;
    private final HashMap<String, Integer> localPositions = new HashMap<>();
    private Node current;
    private boolean writable, deleting, openingSaved;
    private Dialog activeDialog;
    private TextView path, summary, count, status, stop, sort, selectAll;
    private LinearLayout top, selectionBar;
    private TextView selectedCount, selectedSize, deleteButton;
    private final FolderSelection<Node> selection = new FolderSelection<>();
    private SavedSelection restore;
    private FolderOrder order;
    private boolean descending;
    private SimpleDateFormat date;
    private String[] sizeUnits;
    private ImageButton refresh, pick;
    private RecyclerView list;
    private ProgressBar progress;

    public static final class Summary {
        public final String name;
        public final long bytes;
        public final int files, skipped;

        private Summary(String name, long bytes, int files, int skipped) {
            this.name = name;
            this.bytes = bytes;
            this.files = files;
            this.skipped = skipped;
        }
    }

    private static UriPermission savedGrant(Context context, Uri uri) {
        if (uri == null || !DocumentsContract.isTreeUri(uri)) return null;
        try {
            for (UriPermission grant : context.getContentResolver().getPersistedUriPermissions()) {
                if (grant.isReadPermission() && uri.equals(grant.getUri())) return grant;
            }
        } catch (SecurityException ignored) {
            // Ask the user to select the folder again.
        }
        return null;
    }

    /** Worker-thread only. Discard file metadata as each SAF cursor advances. */
    public static Summary summarize(Context context, Uri tree, CancellationSignal signal)
            throws IOException {
        signal.throwIfCanceled();
        try {
            if (savedGrant(context, tree) == null)
                throw new IOException(context.getString(R.string.folder_access_expired));
            Node root = metadata(context, tree, DocumentsContract.getTreeDocumentId(tree), signal);
            return walk(context, tree, root, null, signal, null);
        } catch (OperationCanceledException e) {
            throw e;
        } catch (RuntimeException e) {
            signal.throwIfCanceled();
            throw new IOException(context.getString(R.string.folder_unavailable), e);
        }
    }

    private static final class Node implements FolderOrder.Item, FolderSelection.Item {
        final LocalStorage.Entry local;
        final String id, name, mime;
        final long size, modified;
        final int flags;
        final List<Node> children;
        Node parent;
        long bytes;
        int files, folders, skipped, localSkipped;
        int position;

        Node(Cursor cursor, Node parent) {
            local = null;
            this.parent = parent;
            id = cursor.getString(0);
            name = cursor.getString(1);
            mime = cursor.getString(2);
            if (TextUtils.isEmpty(id) || TextUtils.isEmpty(name) || TextUtils.isEmpty(mime))
                throw new IllegalArgumentException();
            size = cursor.isNull(3) ? -1 : cursor.getLong(3);
            modified = cursor.isNull(4) ? 0 : cursor.getLong(4);
            flags = cursor.getInt(5);
            children = Document.MIME_TYPE_DIR.equals(mime) ? new ArrayList<>() : null;
            if (children == null) {
                files = 1;
                bytes = Math.max(0, size);
                if (size < 0) skipped = 1;
            }
        }

        Node(LocalStorage.Entry entry, Node parent) {
            local = entry;
            this.parent = parent;
            id = entry.path;
            name = entry.name;
            mime = TextUtils.isEmpty(entry.mime) ? "application/octet-stream" : entry.mime;
            size = bytes = entry.bytes;
            modified = entry.modified;
            flags = 0;
            files = entry.files;
            folders = entry.folders;
            skipped = entry.skipped;
            // Only the visible level has a row collection. Opening a subdirectory
            // requests another listing and releases the previous one.
            children =
                    !entry.directory
                            ? null
                            : parent == null ? new ArrayList<>() : Collections.emptyList();
        }

        @Override
        public String sortName() {
            return name;
        }

        @Override
        public String sortId() {
            return id;
        }

        @Override
        public long sortSize() {
            return (children == null && size < 0) || (bytes == 0 && skipped > 0) ? -1 : bytes;
        }

        @Override
        public long sortModified() {
            return modified;
        }

        @Override
        public long selectionBytes() {
            return bytes;
        }

        @Override
        public boolean removable() {
            if (local != null) return !local.directory && local.removable;
            return children == null
                    && size >= 0
                    && modified > 0
                    && (flags & Document.FLAG_SUPPORTS_DELETE) != 0
                    && (flags & (Document.FLAG_VIRTUAL_DOCUMENT | Document.FLAG_PARTIAL)) == 0;
        }

        void aggregate() {
            bytes = files = folders = 0;
            skipped = localSkipped;
            for (Node child : children) {
                bytes += child.bytes;
                files += child.files;
                folders += child.folders + (child.children != null ? 1 : 0);
                skipped += child.skipped;
            }
        }
    }

    // Large selections stay in memory across rotation. Never put thousands of paths
    // into the saved-state Bundle or retain the entire SAF tree.
    private record Version(
            String name, String mime, long size, long modified, LocalStorage.Entry local) {
        Version(Node item) {
            this(item.name, item.mime, item.size, item.modified, item.local);
        }

        boolean matches(Node item) {
            return name.equals(item.name)
                    && mime.equals(item.mime)
                    && modified == item.modified
                    && size == item.size
                    && (local == null
                            ? item.local == null
                            : item.local != null && local.sameKey(item.local));
        }
    }

    private static final class SavedSelection {
        final String folder;
        final Uri tree;
        final HashMap<String, Version> files = new HashMap<>();

        SavedSelection(Node folder, Uri tree, List<Node> selected) {
            this.folder = folder.id;
            this.tree = tree;
            for (Node item : selected) files.put(item.id, new Version(item));
        }
    }

    @Override
    public Object onRetainNonConfigurationInstance() {
        if (restore != null) return restore;
        return selection.isEmpty() || current == null
                ? null
                : new SavedSelection(current, tree, selection.snapshot());
    }

    @Override
    public void onCreate(Bundle state) {
        super.onCreate(state);
        date = new SimpleDateFormat(getString(R.string.folder_date_format), Language.locale());
        sizeUnits = getResources().getStringArray(R.array.folder_size_units);
        restore = (SavedSelection) getLastNonConfigurationInstance();
        var prefs = getPreferences(MODE_PRIVATE);
        order = FolderOrder.valueOf(prefs.getString("order", FolderOrder.SIZE.name()));
        descending = prefs.getBoolean("descending", true);
        volume = getIntent().getStringExtra("volume");
        if (volume != null) {
            localRoot = getIntent().getStringExtra("folder");
            if (TextUtils.isEmpty(localRoot)) localRoot = volume;
            localPath = state == null ? localRoot : state.getString("localPath", localRoot);
            if (state != null) localPositions.put(localPath, state.getInt("localPosition"));
        }
        Window window = getWindow();
        window.setDecorFitsSystemWindows(false);
        window.setStatusBarColor(Color.TRANSPARENT);
        window.setNavigationBarColor(Color.TRANSPARENT);
        LinearLayout page = column();
        page.setBackgroundColor(BG);
        page.setOnApplyWindowInsetsListener(
                (v, insets) -> {
                    Insets i =
                            insets.getInsets(
                                    WindowInsets.Type.systemBars()
                                            | WindowInsets.Type.displayCutout());
                    v.setPadding(i.left + dp(14), i.top, i.right + dp(14), i.bottom);
                    return insets;
                });
        top = row();
        top.addView(icon(R.drawable.ic_back, getString(R.string.folder_back), this::back));
        Ui ui = new Ui(this);
        top.addView(ui.fitted(getString(R.string.folder_analysis), 13, 19, FG, true), fill());
        pick =
                volume == null
                        ? icon(
                                R.drawable.ic_album,
                                getString(R.string.folder_choose_another),
                                this::choose)
                        : icon(R.drawable.ic_pin, getString(R.string.folder_pin), this::togglePin);
        refresh = icon(R.drawable.ic_refresh, getString(R.string.folder_refresh), this::rescan);
        top.addView(pick);
        top.addView(refresh);
        boolean compact = ui.compactHeight();
        int header = dp(compact ? 52 : 60);
        page.addView(top, MATCH, header);
        selectionBar = row();
        selectionBar.addView(
                icon(
                        R.drawable.ic_close,
                        getString(R.string.folder_clear_selection),
                        this::clearSelection));
        LinearLayout selected = column();
        selectedCount = ui.fitted("", 12, 17, FG, true);
        selectedSize = ui.fitted("", 11, 13, MINT, false);
        selected.addView(selectedCount, MATCH, WRAP);
        selected.addView(selectedSize, MATCH, WRAP);
        selectionBar.addView(selected, fill());
        deleteButton =
                action(getString(R.string.folder_delete), RED, 0xff39262d, this::confirmSelection);
        selectionBar.addView(deleteButton);
        page.addView(selectionBar, MATCH, header);

        LinearLayout card = compact ? row() : column();
        card.setBackground(round(PANEL, 18));
        int pad = dp(compact ? 8 : 14);
        card.setPadding(dp(18), pad, dp(18), pad);
        path =
                text(
                        volume == null
                                ? getString(R.string.folder_chosen)
                                : getString(R.string.folder_storage),
                        15,
                        FG,
                        true);
        path.setSingleLine();
        path.setEllipsize(TextUtils.TruncateAt.START);
        summary = text("—", compact ? 21 : 29, MINT, true);
        count =
                text(
                        volume == null
                                ? getString(R.string.folder_limited_access)
                                : getString(R.string.folder_reading),
                        13,
                        DIM,
                        false);
        if (compact) {
            LinearLayout labels = column();
            labels.addView(path);
            labels.addView(count);
            card.addView(labels, fill());
            summary.setPadding(dp(12), 0, 0, 0);
            card.addView(summary);
        } else {
            card.addView(path);
            card.addView(summary);
            card.addView(count);
        }
        page.addView(card);
        progress = new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal);
        progress.setIndeterminate(true);
        progress.setIndeterminateTintList(ColorStateList.valueOf(MINT));
        page.addView(progress, MATCH, dp(4));
        LinearLayout info = row();
        status = text("", 13, DIM, false);
        stop = action(getString(R.string.folder_stop), MINT, PANEL, this::back);
        sort = action("", MINT, Color.TRANSPARENT, this::chooseOrder);
        sort.setCompoundDrawablesWithIntrinsicBounds(R.drawable.ic_sort, 0, 0, 0);
        sort.setCompoundDrawableTintList(ColorStateList.valueOf(MINT));
        sort.setCompoundDrawablePadding(dp(6));
        sort.setPadding(dp(4), 0, dp(6), 0);
        selectAll =
                action(
                        getString(R.string.folder_all_files),
                        MINT,
                        Color.TRANSPARENT,
                        this::selectFiles);
        selectAll.setPadding(dp(6), 0, dp(4), 0);
        selectAll.setContentDescription(getString(R.string.folder_all_files_action));
        info.addView(sort);
        info.addView(status, fill());
        info.addView(selectAll);
        info.addView(stop);
        info.setMinimumHeight(dp(48));
        page.addView(info);
        list = new RecyclerView(this);
        list.setLayoutManager(new LinearLayoutManager(this));
        list.setItemAnimator(null);
        page.addView(list, new LinearLayout.LayoutParams(MATCH, 0, 1));
        setContentView(page);
        if (Build.VERSION.SDK_INT >= 33) {
            getOnBackInvokedDispatcher()
                    .registerOnBackInvokedCallback(
                            android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::back);
        }
        idle();
        if (volume != null) {
            writable = true;
            loadLocal(localPath, false);
        } else if (state != null && state.containsKey("tree")) {
            tree = Uri.parse(state.getString("tree"));
            UriPermission grant = savedGrant(this, tree);
            if (grant != null || hasSessionGrant(Intent.FLAG_GRANT_READ_URI_PERMISSION)) {
                writable =
                        grant != null
                                ? grant.isWritePermission()
                                : hasSessionGrant(Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
                openingSaved = true;
                scan(state.getString("node"));
            } else {
                tree = null;
                choose();
            }
        } else if (state == null) {
            UriPermission grant = savedGrant(this, getIntent().getData());
            if (grant == null) {
                choose();
            } else {
                tree = grant.getUri();
                writable = grant.isWritePermission();
                openingSaved = true;
                rescan();
            }
        }
    }

    @Override
    protected void onResume() {
        super.onResume();
        if (volume != null) {
            if (checkLocalAccess() && active == null && current != null) idle();
        } else if (tree != null && current != null) {
            UriPermission grant = savedGrant(this, tree);
            if (grant == null && !hasSessionGrant(Intent.FLAG_GRANT_READ_URI_PERMISSION)) {
                tree = null;
                accessLost();
            } else {
                writable =
                        (grant != null && grant.isWritePermission())
                                || hasSessionGrant(Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
                if (!writable && activeDialog != null) activeDialog.dismiss();
                if (active == null) updateSelection();
            }
        }
    }

    private boolean checkLocalAccess() {
        if (isFinishing() || isDestroyed()) return false;
        if (volume == null || LocalStorage.allowed()) return true;
        accessLost();
        return false;
    }

    private void accessLost() {
        if (active != null) active.cancel();
        if (activeDialog != null) activeDialog.dismiss();
        current = null;
        writable = false;
        list.setAdapter(null);
        idle();
        path.setText(R.string.folder_storage);
        summary.setText("—");
        count.setText(R.string.folder_access_off);
        toast(getString(R.string.folder_access_off));
        finish();
    }

    private void updatePin() {
        if (volume == null) return;
        if (current == null || volume.equals(current.id)) {
            pick.setVisibility(View.GONE);
            return;
        }
        boolean pinned = LocalStorage.pinned(this, volume, current.id);
        String label = pinned ? getString(R.string.folder_unpin) : getString(R.string.folder_pin);
        pick.setVisibility(View.VISIBLE);
        pick.setContentDescription(label);
        pick.setTooltipText(label);
        pick.setColorFilter(pinned ? MINT : DIM);
        pick.setSelected(pinned);
        if (pinned && selection.isEmpty() && !current.children.isEmpty())
            status.setText(R.string.folder_pinned);
    }

    private void togglePin() {
        if (active != null || current == null || volume.equals(current.id) || !checkLocalAccess())
            return;
        boolean pinned = LocalStorage.togglePin(this, volume, current.id);
        idle();
        toast(
                pinned
                        ? getString(R.string.folder_pin_success)
                        : getString(R.string.folder_unpin_success));
    }

    private void loadLocal(String folder, boolean force) {
        if (active != null || !checkLocalAccess()) return;
        if (current != null) localPositions.put(current.id, position());
        CancellationSignal signal = begin(false);
        worker.execute(
                () -> {
                    try {
                        LocalStorage.Listing listing =
                                LocalStorage.list(
                                        this,
                                        volume,
                                        folder,
                                        force,
                                        signal,
                                        found ->
                                                runOnUiThread(
                                                        () -> {
                                                            if (active == signal)
                                                                status.setText(
                                                                        getString(
                                                                                R.string
                                                                                        .folder_found,
                                                                                found));
                                                        }));
                        Node shown = new Node(listing.parent, null);
                        for (LocalStorage.Entry child : listing.children) {
                            signal.throwIfCanceled();
                            shown.children.add(new Node(child, shown));
                        }
                        runOnUiThread(
                                () -> {
                                    if (active != signal || !checkLocalAccess()) return;
                                    localPath = shown.id;
                                    shown.position = localPositions.getOrDefault(localPath, 0);
                                    show(shown);
                                });
                    } catch (IOException | RuntimeException e) {
                        runOnUiThread(
                                () -> {
                                    if (active != signal || !checkLocalAccess()) return;
                                    if (current == null || folder.equals(localPath)) {
                                        // A revoked mount or a deleted directory must not leave
                                        // actionable rows.
                                        current = null;
                                        list.setAdapter(null);
                                        path.setText(R.string.folder_storage);
                                        summary.setText("—");
                                        count.setText(R.string.folder_unavailable);
                                    }
                                    idle();
                                    status.setText(R.string.folder_check_permission);
                                });
                    }
                });
    }

    private boolean hasSessionGrant(int flag) {
        return checkUriPermission(
                        tree, android.os.Process.myPid(), android.os.Process.myUid(), flag)
                == PackageManager.PERMISSION_GRANTED;
    }

    private void choose() {
        if (active != null) return;
        Intent request =
                new Intent(Intent.ACTION_OPEN_DOCUMENT_TREE)
                        .addFlags(
                                Intent.FLAG_GRANT_READ_URI_PERMISSION
                                        | Intent.FLAG_GRANT_WRITE_URI_PERMISSION
                                        | Intent.FLAG_GRANT_PERSISTABLE_URI_PERMISSION
                                        | Intent.FLAG_GRANT_PREFIX_URI_PERMISSION);
        if (tree != null) request.putExtra(DocumentsContract.EXTRA_INITIAL_URI, tree);
        try {
            startActivityForResult(request, PICK);
        } catch (RuntimeException e) {
            status.setText(R.string.folder_picker_unavailable);
        }
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request != PICK) return;
        if (result != RESULT_OK
                || data == null
                || data.getData() == null
                || !DocumentsContract.isTreeUri(data.getData())) {
            if (tree == null) finish();
            return;
        }
        int flags =
                data.getFlags()
                        & (Intent.FLAG_GRANT_READ_URI_PERMISSION
                                | Intent.FLAG_GRANT_WRITE_URI_PERMISSION);
        if ((flags & Intent.FLAG_GRANT_READ_URI_PERMISSION) == 0) {
            toast(getString(R.string.folder_access_denied));
            if (tree == null) finish();
            return;
        }
        openingSaved = false;
        tree = data.getData();
        writable = (flags & Intent.FLAG_GRANT_WRITE_URI_PERMISSION) != 0;
        if (!persist(flags) && !(writable && persist(Intent.FLAG_GRANT_READ_URI_PERMISSION))) {
            toast(getString(R.string.folder_temporary));
        }
        current = null;
        list.setAdapter(null);
        path.setText(R.string.folder_chosen);
        summary.setText("—");
        count.setText(R.string.folder_reading);
        rescan();
    }

    private boolean persist(int flags) {
        try {
            getContentResolver().takePersistableUriPermission(tree, flags);
            return true;
        } catch (SecurityException
                | IllegalArgumentException
                | UnsupportedOperationException ignored) {
            return false;
        }
    }

    private static Uri doc(Uri tree, String id) {
        return DocumentsContract.buildDocumentUriUsingTree(tree, id);
    }

    private static Node metadata(Context context, Uri tree, String id, CancellationSignal signal) {
        try (Cursor cursor =
                context.getContentResolver()
                        .query(doc(tree, id), COLUMNS, null, null, null, signal)) {
            if (cursor == null || !cursor.moveToFirst()) throw new IllegalStateException();
            Node item = new Node(cursor, null);
            if (!id.equals(item.id) || cursor.moveToNext()) throw new IllegalStateException();
            return item;
        }
    }

    // Both screens use the same traversal and duplicate-ID guard. Only the interactive
    // screen keeps a tree. Ordering is applied to the visible level only.
    private static Summary walk(
            Context context,
            Uri tree,
            Node root,
            Node old,
            CancellationSignal signal,
            IntConsumer report) {
        if (root.children == null) throw new IllegalStateException();
        boolean keepTree = report != null;
        List<Node> dirs = new ArrayList<>();
        dirs.add(root);
        Set<String> seen = new HashSet<>();
        for (Node node = old; node != null; node = node.parent) seen.add(node.id);
        seen.add(root.id);
        int files = 0, skipped = 0;
        long bytes = 0, last = SystemClock.elapsedRealtime();
        for (int i = 0; i < dirs.size(); i++) {
            signal.throwIfCanceled();
            Node parent = dirs.get(i);
            Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(tree, parent.id);
            try (Cursor rows =
                    context.getContentResolver()
                            .query(children, COLUMNS, null, null, null, signal)) {
                if (rows == null) throw new IllegalStateException();
                while (rows.moveToNext()) {
                    signal.throwIfCanceled();
                    Node child;
                    try {
                        child = new Node(rows, keepTree ? parent : null);
                    } catch (IllegalArgumentException e) {
                        parent.localSkipped++;
                        continue;
                    }
                    if (!seen.add(child.id)) {
                        parent.localSkipped++;
                        continue;
                    }
                    if (keepTree) parent.children.add(child);
                    if (child.children != null) dirs.add(child);
                    else {
                        files++;
                        bytes += child.bytes;
                        skipped += child.skipped;
                    }
                    if (keepTree && SystemClock.elapsedRealtime() - last >= 250) {
                        last = SystemClock.elapsedRealtime();
                        report.accept(files);
                    }
                }
                if (rows.getExtras().getBoolean(DocumentsContract.EXTRA_LOADING)
                        || rows.getExtras().containsKey(DocumentsContract.EXTRA_ERROR))
                    parent.localSkipped++;
            } catch (OperationCanceledException e) {
                throw e;
            } catch (RuntimeException e) {
                signal.throwIfCanceled();
                if (i == 0) throw e;
                parent.localSkipped++;
            }
            skipped += parent.localSkipped;
            if (!keepTree) dirs.set(i, null);
        }
        if (keepTree) {
            for (int i = dirs.size() - 1; i >= 0; i--) {
                signal.throwIfCanceled();
                dirs.get(i).aggregate();
            }
        }
        signal.throwIfCanceled();
        return new Summary(root.name, bytes, files, skipped);
    }

    private static Node restored(Node root, String id) {
        if (id == null || root.id.equals(id)) return root;
        List<Node> pending = new ArrayList<>();
        pending.add(root);
        while (!pending.isEmpty()) {
            Node next = pending.remove(pending.size() - 1);
            for (Node child : next.children) {
                if (child.children == null) continue;
                if (id.equals(child.id)) return child;
                pending.add(child);
            }
        }
        return root;
    }

    private void rescan() {
        if (!selection.isEmpty()) return;
        if (volume != null) loadLocal(localPath, true);
        else scan(null);
    }

    private void scan(String restoreId) {
        if (tree == null || active != null) return;
        Uri selected = tree;
        Node old = current;
        CancellationSignal signal = begin(false);
        worker.execute(
                () -> {
                    try {
                        String id =
                                old == null
                                        ? DocumentsContract.getTreeDocumentId(selected)
                                        : old.id;
                        Node root = metadata(this, selected, id, signal);
                        walk(
                                this,
                                selected,
                                root,
                                old,
                                signal,
                                found ->
                                        runOnUiThread(
                                                () -> {
                                                    if (active == signal)
                                                        status.setText(
                                                                getString(
                                                                        R.string.folder_found,
                                                                        found));
                                                }));
                        Node shown = restored(root, restoreId);
                        runOnUiThread(
                                () -> {
                                    if (active != signal) return;
                                    openingSaved = false;
                                    if (old != null) {
                                        root.position = position();
                                        root.parent = old.parent;
                                        if (old.parent != null)
                                            old.parent.children.set(
                                                    old.parent.children.indexOf(old), root);
                                        for (Node n = old.parent; n != null; n = n.parent)
                                            n.aggregate();
                                    }
                                    show(shown);
                                });
                    } catch (OperationCanceledException ignored) {
                        if (!signal.isCanceled()) error(signal);
                    } catch (RuntimeException e) {
                        error(signal);
                    }
                });
    }

    private void error(CancellationSignal signal) {
        runOnUiThread(
                () -> {
                    if (active != signal) return;
                    idle();
                    status.setText(R.string.folder_choose_again);
                    if (openingSaved) {
                        openingSaved = false;
                        tree = null;
                        writable = false;
                        refresh.setEnabled(false);
                        choose();
                    }
                });
    }

    private CancellationSignal begin(boolean removal) {
        deleting = removal;
        active = new CancellationSignal();
        pick.setEnabled(false);
        refresh.setEnabled(false);
        progress.setVisibility(View.VISIBLE);
        sort.setVisibility(View.GONE);
        selectAll.setVisibility(View.GONE);
        stop.setVisibility(removal ? View.GONE : View.VISIBLE);
        status.setText(removal ? R.string.folder_checking : R.string.folder_scanning);
        return active;
    }

    private void idle() {
        active = null;
        deleting = false;
        pick.setEnabled(true);
        refresh.setEnabled(tree != null || volume != null);
        progress.setVisibility(View.INVISIBLE);
        stop.setVisibility(View.GONE);
        boolean hasItems = current != null && !current.children.isEmpty();
        sort.setVisibility(hasItems ? View.VISIBLE : View.GONE);
        sort.setText(getString(R.string.folder_order, orderTitle(order), descending ? "↓" : "↑"));
        sort.setContentDescription(
                getString(R.string.folder_sort_state, orderLabel(order, descending)));
        status.setText(
                current == null
                        ? getString(R.string.folder_choose_to_scan)
                        : hasItems ? "" : getString(R.string.folder_empty));
        updateSelection();
        updatePin();
    }

    private void show(Node node) {
        if (current != node) selection.clear();
        current = node;
        if (restore != null) {
            if (restore.folder.equals(node.id) && java.util.Objects.equals(restore.tree, tree)) {
                for (Node item : node.children) {
                    Version previous = restore.files.get(item.id);
                    if (previous != null && previous.matches(item)) selection.toggle(item);
                }
            }
            restore.files.clear();
            restore = null;
        }
        idle();
        if (node.local != null && node.id.startsWith(volume + "/")) {
            path.setText(node.id.substring(volume.length() + 1).replace("/", " / "));
        } else {
            path.setText(node.parent == null ? node.name : node.parent.name + " / " + node.name);
        }
        summary.setText(size(node.bytes));
        count.setText(withSkipped(this, totals(this, node.files, node.folders), node.skipped));
        displayRows(node, node.position);
    }

    static String fileCount(Context context, int files) {
        return context.getResources()
                .getQuantityString(R.plurals.folder_files, files, Ui.count(files));
    }

    static String totals(Context context, int files, int folders) {
        String dirs =
                context.getResources()
                        .getQuantityString(
                                R.plurals.folder_directories, folders, Ui.count(folders));
        return context.getString(R.string.folder_totals, fileCount(context, files), dirs);
    }

    static String withSkipped(Context context, String summary, int skipped) {
        if (skipped == 0) return summary;
        return context.getString(R.string.folder_with_skipped, summary, Ui.count(skipped));
    }

    private String orderTitle(FolderOrder key) {
        return switch (key) {
            case SIZE -> getString(R.string.folder_sort_size);
            case NAME -> getString(R.string.folder_sort_name);
            case MODIFIED -> getString(R.string.folder_sort_date);
        };
    }

    private String orderLabel(FolderOrder key, boolean desc) {
        return switch (key) {
            case SIZE ->
                    desc
                            ? getString(R.string.folder_sort_largest)
                            : getString(R.string.folder_sort_smallest);
            case NAME ->
                    desc
                            ? getString(R.string.folder_sort_descending)
                            : getString(R.string.folder_sort_ascending);
            case MODIFIED ->
                    desc
                            ? getString(R.string.folder_sort_latest)
                            : getString(R.string.folder_sort_earliest);
        };
    }

    private void chooseOrder() {
        if (active != null || current == null) return;
        Dialog dialog = newDialog();
        LinearLayout body = dialogBody(getString(R.string.folder_sort));
        for (FolderOrder key : FolderOrder.values()) {
            TextView label =
                    text(
                            key == FolderOrder.MODIFIED
                                    ? getString(R.string.folder_sort_modified)
                                    : orderTitle(key),
                            13,
                            DIM,
                            false);
            label.setPadding(0, dp(12), 0, dp(3));
            body.addView(label);
            boolean first = key != FolderOrder.NAME;
            for (boolean desc : new boolean[] {first, !first}) {
                boolean chosen = order == key && descending == desc;
                LinearLayout option = row();
                option.setPadding(dp(12), 0, dp(12), 0);
                option.setMinimumHeight(dp(48));
                option.setBackground(round(chosen ? 0xff193b37 : Color.TRANSPARENT, 12));
                option.setSelected(chosen);
                option.addView(text(orderLabel(key, desc), 15, chosen ? MINT : FG, chosen), fill());
                if (chosen)
                    option.addView(new Ui(this).icon(R.drawable.ic_tick, MINT), dp(22), dp(22));
                option.setOnClickListener(
                        v -> {
                            dialog.dismiss();
                            if (chosen || active != null || current == null) return;
                            order = key;
                            descending = desc;
                            getPreferences(MODE_PRIVATE)
                                    .edit()
                                    .putString("order", key.name())
                                    .putBoolean("descending", desc)
                                    .apply();
                            idle();
                            displayRows(current, 0);
                        });
                body.addView(option, MATCH, WRAP);
            }
        }
        button(body, getString(R.string.folder_close), FG, 0xff2a323e, dialog::dismiss);
        showDialogBody(dialog, body);
    }

    private void displayRows(Node folder, int start) {
        folder.position = start < folder.children.size() ? start : 0;
        Rows rows = new Rows(folder);
        list.setAdapter(rows);
        var orderBy = order.comparator(descending);
        List<Node> snapshot = new ArrayList<>(folder.children);
        Runnable sorted =
                () -> {
                    if (isDestroyed() || list.getAdapter() != rows) return;
                    sort.setEnabled(true);
                    rows.items = snapshot;
                    rows.notifyItemRangeInserted(0, snapshot.size());
                    if (start > 0 && start < snapshot.size()) {
                        ((LinearLayoutManager) list.getLayoutManager())
                                .scrollToPositionWithOffset(start, 0);
                    }
                };
        if (snapshot.size() < 512) {
            snapshot.sort(orderBy);
            sorted.run();
        } else {
            sort.setEnabled(false);
            worker.execute(
                    () -> {
                        snapshot.sort(orderBy);
                        runOnUiThread(sorted);
                    });
        }
    }

    private void toggle(Node item, int index) {
        boolean entering = selection.isEmpty();
        selection.toggle(item);
        if (entering || selection.isEmpty()) {
            selectionChanged();
        } else {
            updateSelection();
            if (index != RecyclerView.NO_POSITION) list.getAdapter().notifyItemChanged(index);
        }
    }

    private void selectFiles() {
        if (active != null || current == null || !writable) return;
        if (current.children.stream().noneMatch(Node::removable)) {
            toast(getString(R.string.folder_nothing_to_delete));
            return;
        }
        selection.selectFiles(current.children);
        selectionChanged();
    }

    private void clearSelection() {
        if (active != null) return;
        selection.clear();
        selectionChanged();
    }

    private void selectionChanged() {
        idle();
        RecyclerView.Adapter<?> rows = list.getAdapter();
        if (rows != null) rows.notifyItemRangeChanged(0, rows.getItemCount());
    }

    private void updateSelection() {
        boolean selecting = !selection.isEmpty();
        top.setVisibility(selecting ? View.GONE : View.VISIBLE);
        selectionBar.setVisibility(selecting ? View.VISIBLE : View.GONE);
        selectAll.setVisibility(selecting && writable ? View.VISIBLE : View.GONE);
        if (!selecting) return;
        selectedCount.setText(getString(R.string.folder_selected, selection.size()));
        selectedSize.setText(size(selection.bytes()));
        boolean allowed = writable && selection.canRemove();
        deleteButton.setEnabled(allowed);
        deleteButton.setAlpha(allowed ? 1f : .45f);
        deleteButton.setText(
                allowed
                        ? R.string.folder_delete
                        : writable ? R.string.folder_files_only : R.string.folder_read_only);
    }

    private int position() {
        int first = ((LinearLayoutManager) list.getLayoutManager()).findFirstVisibleItemPosition();
        return first == RecyclerView.NO_POSITION ? current.position : first;
    }

    private final class Rows extends RecyclerView.Adapter<Holder> {
        final Node folder;
        List<Node> items = Collections.emptyList();

        Rows(Node folder) {
            this.folder = folder;
        }

        @Override
        public int getItemCount() {
            return items.size();
        }

        @Override
        public Holder onCreateViewHolder(ViewGroup parent, int type) {
            return new Holder(row());
        }

        @Override
        public void onBindViewHolder(Holder h, int index) {
            Node item = items.get(index);
            boolean dir = item.children != null;
            h.label.setText(item.name);
            h.amount.setText(item.sortSize() < 0 ? "—" : size(item.bytes));
            String detail = dir ? fileCount(FolderActivity.this, item.files) : item.mime;
            if (order == FolderOrder.MODIFIED) {
                detail =
                        item.modified > 0
                                ? date.format(new Date(item.modified))
                                : getString(R.string.folder_unknown_date);
            }
            boolean partial = dir && item.skipped > 0;
            h.detail.setMaxLines(partial ? 2 : 1);
            h.detail.setText(partial ? getString(R.string.folder_partial, detail) : detail);
            boolean checked = selection.contains(item);
            boolean selecting = !selection.isEmpty();
            h.itemView.setSelected(checked);
            h.itemView.setStateDescription(
                    selecting
                            ? checked
                                    ? getString(R.string.folder_checked)
                                    : getString(R.string.folder_unchecked)
                            : null);
            h.background.setColor(checked ? 0xff193b37 : PANEL);
            h.arrow.setBackground(selecting ? checked ? h.checked : h.empty : null);
            h.arrow.setImageResource(
                    checked ? R.drawable.ic_tick : selecting ? 0 : R.drawable.ic_arrow);
            h.arrow.setColorFilter(checked ? BG : DIM);
            h.image.setImageResource(dir ? R.drawable.ic_album : R.drawable.ic_disk);
            h.image.setColorFilter(dir ? MINT : BLUE);
            h.bar.setProgressTintList(ColorStateList.valueOf(dir ? MINT : BLUE));
            h.bar.setProgress(folder.bytes == 0 ? 0 : (int) (item.bytes * 1000d / folder.bytes));
            h.itemView.setOnLongClickListener(
                    v -> {
                        if (active != null || folder != current || list.getAdapter() != this)
                            return false;
                        toggle(item, h.getBindingAdapterPosition());
                        return true;
                    });
            h.itemView.setOnClickListener(
                    v -> {
                        if (active != null || folder != current || list.getAdapter() != this)
                            return;
                        if (!selection.isEmpty()) {
                            toggle(item, h.getBindingAdapterPosition());
                        } else if (dir && item.local != null) {
                            loadLocal(item.id, false);
                        } else if (dir) {
                            folder.position = position();
                            show(item);
                        } else details(item);
                    });
        }
    }

    private final class Holder extends RecyclerView.ViewHolder {
        final TextView label, detail, amount;
        final ImageView image, arrow;
        final GradientDrawable background = round(PANEL, 13);
        final GradientDrawable checked = round(MINT, 12), empty = round(Color.TRANSPARENT, 12);
        final ProgressBar bar;

        Holder(LinearLayout line) {
            super(line);
            RecyclerView.LayoutParams lp = new RecyclerView.LayoutParams(MATCH, WRAP);
            lp.bottomMargin = dp(7);
            line.setLayoutParams(lp);
            line.setBackground(background);
            empty.setStroke(dp(1), DIM);
            line.setPadding(dp(12), dp(11), dp(10), dp(11));
            image = new ImageView(FolderActivity.this);
            line.addView(image, dp(24), dp(24));
            LinearLayout body = column();
            body.setPadding(dp(12), 0, dp(8), 0);
            label = text("", 15, FG, true);
            label.setSingleLine();
            label.setEllipsize(TextUtils.TruncateAt.MIDDLE);
            detail = text("", 12, DIM, false);
            detail.setEllipsize(TextUtils.TruncateAt.END);
            body.addView(label);
            body.addView(detail);
            bar =
                    new ProgressBar(
                            FolderActivity.this, null, android.R.attr.progressBarStyleHorizontal);
            bar.setMax(1000);
            bar.setProgressBackgroundTintList(ColorStateList.valueOf(0xff333c49));
            body.addView(bar, MATCH, dp(8));
            line.addView(body, fill());
            amount = text("", 14, FG, true);
            line.addView(amount);
            arrow = new ImageView(FolderActivity.this);
            arrow.setPadding(dp(2), dp(2), dp(2), dp(2));
            LinearLayout.LayoutParams end = new LinearLayout.LayoutParams(dp(21), dp(21));
            end.leftMargin = dp(7);
            line.addView(arrow, end);
        }
    }

    private Dialog newDialog() {
        if (activeDialog != null) activeDialog.dismiss();
        Dialog dialog = new Dialog(this);
        activeDialog = dialog;
        dialog.setOnDismissListener(
                ignored -> {
                    if (activeDialog == dialog) activeDialog = null;
                });
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
        return dialog;
    }

    private LinearLayout dialogBody(String title) {
        LinearLayout body = column();
        body.setPadding(dp(20), dp(18), dp(20), dp(18));
        body.setBackground(round(PANEL, 22));
        body.addView(text(title, 19, FG, true));
        return body;
    }

    private void showDialogBody(Dialog dialog, LinearLayout body) {
        ScrollView scroll = new ScrollView(this);
        scroll.addView(body);
        dialog.setContentView(scroll);
        dialog.getWindow().setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        dialog.show();
        dialog.getWindow()
                .setLayout(Math.min(dp(440), getWindow().getDecorView().getWidth() - dp(32)), WRAP);
    }

    private void confirmSelection() {
        if (active != null || !writable || !selection.canRemove()) return;
        confirmRemoval(selection.snapshot(), selection.bytes());
    }

    private void confirmRemoval(List<Node> targets, long bytes) {
        Dialog dialog = newDialog();
        LinearLayout body = dialogBody(getString(R.string.folder_confirm_delete));
        boolean compact = new Ui(this).compactHeight();
        TextView total =
                text(
                        getString(
                                R.string.folder_totals,
                                fileCount(this, targets.size()),
                                size(bytes)),
                        15,
                        MINT,
                        true);
        TextView location = text(path.getText().toString(), 13, DIM, false);
        if (compact) {
            body.setPadding(dp(16), dp(10), dp(16), dp(10));
            LinearLayout meta = row();
            meta.addView(total);
            location.setSingleLine();
            location.setEllipsize(TextUtils.TruncateAt.START);
            location.setPadding(dp(12), 0, 0, 0);
            meta.addView(location, fill());
            body.addView(meta);
        } else {
            total.setPadding(0, dp(8), 0, dp(4));
            body.addView(total);
            body.addView(location);
        }
        // A bounded, recycled preview keeps the confirmation usable for large folders.
        int maxHeight =
                Math.min(dp(200), getWindow().getDecorView().getHeight() / (compact ? 5 : 4));
        RecyclerView preview =
                new RecyclerView(this) {
                    @Override
                    protected void onMeasure(int width, int height) {
                        super.onMeasure(
                                width, MeasureSpec.makeMeasureSpec(maxHeight, MeasureSpec.AT_MOST));
                    }
                };
        preview.setLayoutManager(new LinearLayoutManager(this));
        preview.setVerticalFadingEdgeEnabled(true);
        preview.setFadingEdgeLength(dp(14));
        preview.setBackground(round(BG, 12));
        preview.setAdapter(
                new RecyclerView.Adapter<RecyclerView.ViewHolder>() {
                    @Override
                    public int getItemCount() {
                        return targets.size();
                    }

                    @Override
                    public RecyclerView.ViewHolder onCreateViewHolder(ViewGroup parent, int type) {
                        TextView name = text("", 14, FG, false);
                        name.setPadding(dp(12), dp(9), dp(12), dp(9));
                        name.setLayoutParams(new RecyclerView.LayoutParams(MATCH, WRAP));
                        return new RecyclerView.ViewHolder(name) {};
                    }

                    @Override
                    public void onBindViewHolder(RecyclerView.ViewHolder h, int index) {
                        ((TextView) h.itemView).setText(targets.get(index).name);
                    }
                });
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(MATCH, WRAP);
        lp.topMargin = dp(compact ? 6 : 12);
        body.addView(preview, lp);
        TextView warning = text(getString(R.string.folder_warning), 14, RED, false);
        warning.setPadding(0, dp(compact ? 6 : 14), 0, 0);
        body.addView(warning);
        Runnable confirm =
                () -> {
                    if (dialog != activeDialog || !dialog.isShowing()) return;
                    dialog.dismiss();
                    remove(targets);
                };
        if (compact) {
            LinearLayout actions = row();
            actions.setPadding(0, dp(8), 0, 0);
            actions.addView(
                    action(getString(R.string.folder_cancel), FG, 0xff2a323e, dialog::dismiss),
                    new LinearLayout.LayoutParams(0, MATCH, 1));
            LinearLayout.LayoutParams end = new LinearLayout.LayoutParams(0, MATCH, 1);
            end.leftMargin = dp(10);
            actions.addView(
                    action(getString(R.string.folder_delete_permanently), BG, RED, confirm), end);
            body.addView(actions);
        } else {
            button(body, getString(R.string.folder_delete_permanently), BG, RED, confirm);
            button(body, getString(R.string.folder_cancel), FG, 0xff2a323e, dialog::dismiss);
        }
        showDialogBody(dialog, body);
    }

    private void details(Node item) {
        Dialog dialog = newDialog();
        LinearLayout body = dialogBody(getString(R.string.folder_info));
        TextView name = text(item.name, 16, FG, false);
        name.setPadding(0, dp(14), 0, dp(6));
        body.addView(name);
        body.addView(
                text(
                        getString(
                                R.string.folder_totals,
                                item.size < 0
                                        ? getString(R.string.folder_unknown_size)
                                        : size(item.size),
                                item.mime),
                        14,
                        MINT,
                        true));
        button(
                body,
                getString(R.string.folder_open_in_app),
                BG,
                MINT,
                () -> {
                    dialog.dismiss();
                    open(item);
                });
        if (writable && item.removable()) {
            button(
                    body,
                    getString(R.string.folder_delete),
                    RED,
                    0xff39262d,
                    () -> {
                        dialog.dismiss();
                        confirmRemoval(Collections.singletonList(item), item.bytes);
                    });
        } else body.addView(text(getString(R.string.folder_view_only), 13, DIM, false));
        button(body, getString(R.string.folder_cancel), FG, 0xff2a323e, dialog::dismiss);
        showDialogBody(dialog, body);
    }

    private void open(Node item) {
        if (active != null || item.parent != current || !checkLocalAccess()) return;
        CancellationSignal signal = begin(false);
        status.setText(R.string.folder_opening);
        worker.execute(
                () -> {
                    Intent intent;
                    try {
                        signal.throwIfCanceled();
                        intent =
                                item.local != null
                                        ? LocalStorage.open(this, volume, item.local)
                                        : new Intent(Intent.ACTION_VIEW)
                                                .setDataAndType(doc(tree, item.id), item.mime)
                                                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                    } catch (IOException | RuntimeException e) {
                        intent = null;
                    }
                    Intent ready = intent;
                    runOnUiThread(
                            () -> {
                                if (active != signal || !checkLocalAccess()) return;
                                idle();
                                if (ready != null) {
                                    try {
                                        startActivity(ready);
                                        return;
                                    } catch (RuntimeException ignored) {
                                        // Missing handler or grant revoked while preparing the
                                        // intent.
                                    }
                                }
                                toast(getString(R.string.folder_open_failed));
                            });
                });
    }

    // A provider can keep a document ID after a move within the granted tree.
    // Recheck direct membership once per batch in addition to each file's metadata.
    private Set<String> directChildren(Uri selected, String folder, CancellationSignal signal) {
        Uri children = DocumentsContract.buildChildDocumentsUriUsingTree(selected, folder);
        Set<String> ids = new HashSet<>();
        try (Cursor rows =
                getContentResolver()
                        .query(
                                children,
                                new String[] {Document.COLUMN_DOCUMENT_ID},
                                null,
                                null,
                                null,
                                signal)) {
            if (rows == null) return Collections.emptySet();
            while (rows.moveToNext()) {
                signal.throwIfCanceled();
                ids.add(rows.getString(0));
            }
            if (rows.getExtras().getBoolean(DocumentsContract.EXTRA_LOADING)
                    || rows.getExtras().containsKey(DocumentsContract.EXTRA_ERROR))
                return Collections.emptySet();
            return ids;
        } catch (RuntimeException unavailable) {
            return Collections.emptySet();
        }
    }

    private boolean stillInFolder(Uri selected, String folder, String id) throws IOException {
        Uri file = doc(selected, id);
        try {
            DocumentsContract.Path path =
                    DocumentsContract.findDocumentPath(getContentResolver(), file);
            if (path == null) return false;
            List<String> ids = path.getPath();
            return ids.size() >= 2
                    && folder.equals(ids.get(ids.size() - 2))
                    && id.equals(ids.get(ids.size() - 1));
        } catch (UnsupportedOperationException unavailable) {
            // Providers can omit canonical paths. Repeat the subtree check as
            // close as possible to deletion, in addition to the batch listing.
            return DocumentsContract.isChildDocument(
                    getContentResolver(), doc(selected, folder), file);
        }
    }

    private boolean removeFile(Node item, Uri selected, String folder, CancellationSignal signal)
            throws IOException {
        signal.throwIfCanceled();
        if (item.local != null) return LocalStorage.remove(this, volume, item.local, signal);
        Node live = metadata(this, selected, item.id, signal);
        if (!live.removable() || !new Version(item).matches(live)) return false;
        if (!stillInFolder(selected, folder, item.id)) return false;
        signal.throwIfCanceled();
        return DocumentsContract.deleteDocument(getContentResolver(), doc(selected, item.id));
    }

    private void remove(List<Node> targets) {
        if (active != null
                || !writable
                || current == null
                || targets.isEmpty()
                || !checkLocalAccess()) return;
        for (Node item : targets) {
            if (item.parent != current || !item.removable()) return;
        }
        Uri selected = tree;
        String folder = current.id;
        clearSelection();
        CancellationSignal signal = begin(true);
        status.setText(getString(R.string.folder_removing, 0, targets.size()));
        worker.execute(
                () -> {
                    Set<Node> removed = new HashSet<>();
                    Set<String> children =
                            selected == null ? null : directChildren(selected, folder, signal);
                    long last = SystemClock.elapsedRealtime();
                    for (int i = 0; i < targets.size(); i++) {
                        if (signal.isCanceled()) break;
                        Node item = targets.get(i);
                        try {
                            if ((children == null || children.contains(item.id))
                                    && removeFile(item, selected, folder, signal)) {
                                removed.add(item);
                            }
                        } catch (IOException | RuntimeException ignored) {
                            // A missing, changed or inaccessible file must not block other files.
                        }
                        if (SystemClock.elapsedRealtime() - last >= 200) {
                            last = SystemClock.elapsedRealtime();
                            int done = i + 1;
                            runOnUiThread(
                                    () -> {
                                        if (active == signal)
                                            status.setText(
                                                    getString(
                                                            R.string.folder_removing,
                                                            done,
                                                            targets.size()));
                                    });
                        }
                    }
                    if (selected != null && !removed.isEmpty()) LocalStorage.invalidate();
                    runOnUiThread(
                            () -> {
                                if (active != signal || !checkLocalAccess()) return;
                                idle();
                                if (!removed.isEmpty()) {
                                    // A cancelled or failed refresh must not resurrect successful
                                    // deletions.
                                    current.position = position();
                                    current.children.removeIf(removed::contains);
                                    if (current.local != null) {
                                        for (Node item : removed)
                                            current.bytes = Math.max(0, current.bytes - item.bytes);
                                        current.files = Math.max(0, current.files - removed.size());
                                    } else {
                                        for (Node n = current; n != null; n = n.parent)
                                            n.aggregate();
                                    }
                                    show(current);
                                }
                                int skipped = targets.size() - removed.size();
                                if (targets.size() == 1) {
                                    toast(
                                            skipped == 0
                                                    ? getString(R.string.folder_deleted)
                                                    : getString(R.string.folder_delete_failed));
                                } else {
                                    toast(
                                            withSkipped(
                                                    this,
                                                    getString(
                                                            R.string.folder_deleted_files,
                                                            removed.size(),
                                                            targets.size()),
                                                    skipped));
                                }
                                rescan();
                            });
                });
    }

    private void back() {
        if (deleting) return;
        if (active != null) {
            active.cancel();
            idle();
            if (current == null) finish();
        } else if (!selection.isEmpty()) {
            clearSelection();
        } else if (volume != null && localPath.startsWith(localRoot + "/")) {
            // Read the parent's updated totals from the storage cache, not an old view.
            String parent = new File(localPath).getParent();
            if (parent == null) finish();
            else loadLocal(parent, false);
        } else if (current != null && current.parent != null) show(current.parent);
        else finish();
    }

    // Only Android 11–12 use this fallback. Newer versions register OnBackInvokedCallback.
    @android.annotation.SuppressLint("GestureBackNavigation")
    @Override
    public void onBackPressed() {
        back();
    }

    @Override
    public boolean onKeyDown(int key, KeyEvent event) {
        if (key == KeyEvent.KEYCODE_F5) {
            rescan();
            return true;
        }
        return super.onKeyDown(key, event);
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        if (volume != null) {
            state.putString("localPath", localPath);
            if (current != null) state.putInt("localPosition", position());
        } else if (tree != null) {
            state.putString("tree", tree.toString());
            if (current != null) state.putString("node", current.id);
        }
    }

    @Override
    protected void onDestroy() {
        if (activeDialog != null) activeDialog.dismiss();
        if (active != null) active.cancel();
        active = null;
        worker.shutdownNow();
        super.onDestroy();
    }

    private String size(long value) {
        double n = value;
        int i = 0;
        while (n >= 1024 && i < sizeUnits.length - 1) {
            n /= 1024;
            i++;
        }
        return String.format(Language.locale(), i == 0 ? "%.0f %s" : "%.1f %s", n, sizeUnits[i]);
    }

    private void toast(String message) {
        Toast.makeText(this, message, Toast.LENGTH_SHORT).show();
    }

    private int dp(int value) {
        return Math.round(value * getResources().getDisplayMetrics().density);
    }

    private LinearLayout.LayoutParams fill() {
        return new LinearLayout.LayoutParams(0, WRAP, 1);
    }

    private GradientDrawable round(int color, int radius) {
        GradientDrawable bg = new GradientDrawable();
        bg.setColor(color);
        bg.setCornerRadius(dp(radius));
        return bg;
    }

    private LinearLayout column() {
        LinearLayout box = new LinearLayout(this);
        box.setOrientation(LinearLayout.VERTICAL);
        return box;
    }

    private LinearLayout row() {
        LinearLayout box = new LinearLayout(this);
        box.setGravity(Gravity.CENTER_VERTICAL);
        return box;
    }

    private TextView text(String value, int sp, int color, boolean bold) {
        TextView view = new TextView(this);
        view.setText(value);
        view.setTextSize(sp);
        view.setTextColor(color);
        if (bold) view.setTypeface(Typeface.DEFAULT_BOLD);
        return view;
    }

    private ImageButton icon(int drawable, String label, Runnable click) {
        ImageButton view = new ImageButton(this);
        view.setLayoutParams(new LinearLayout.LayoutParams(dp(48), dp(48)));
        view.setImageResource(drawable);
        view.setBackgroundResource(android.R.drawable.list_selector_background);
        view.setColorFilter(MINT);
        view.setContentDescription(label);
        view.setOnClickListener(v -> click.run());
        return view;
    }

    private TextView action(String title, int fg, int bg, Runnable click) {
        TextView view = text(title, 14, fg, true);
        view.setGravity(Gravity.CENTER);
        view.setMinHeight(dp(48));
        view.setPadding(dp(12), dp(6), dp(12), dp(6));
        view.setBackground(round(bg, 12));
        view.setOnClickListener(v -> click.run());
        return view;
    }

    private void button(LinearLayout body, String label, int fg, int bg, Runnable click) {
        LinearLayout.LayoutParams lp = new LinearLayout.LayoutParams(MATCH, WRAP);
        lp.topMargin = dp(10);
        body.addView(action(label, fg, bg, click), lp);
    }
}
