package app.spacecleaner;

import static app.spacecleaner.Ui.*;

import android.Manifest;
import android.app.*;
import android.content.*;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.*;
import android.net.Uri;
import android.os.*;
import android.provider.*;
import android.text.*;
import android.view.*;
import android.view.inputmethod.InputMethodManager;
import android.widget.*;

import androidx.recyclerview.widget.*;

import java.util.*;
import java.util.concurrent.*;

public final class MainActivity extends LocalizedActivity {
    private static final int HOME = 0, GALLERY = 1, ALBUMS = 2, APPS = 3, DUPLICATES = 4;
    private static final int PERMISSION = 10, TRASH = 11, PERMANENT = 12;
    private static final String ASKED_MEDIA = "asked_media";
    private static final int[] TABS = {
        R.string.screen_overview,
        R.string.screen_gallery,
        R.string.screen_albums,
        R.string.screen_apps
    };
    private static final int[] ICONS = {
        R.drawable.ic_overview, R.drawable.ic_photo, R.drawable.ic_album, R.drawable.ic_apps
    };
    private static final int[] KINDS = {
        R.string.screen_all,
        R.string.media_videos,
        R.string.media_photos,
        R.string.media_screenshots
    };
    private final ExecutorService worker = Executors.newFixedThreadPool(2);
    private final Handler main = new Handler(Looper.getMainLooper());
    private CancellationSignal scan, hashes, validation;
    private boolean awaitingRemoval;
    private Future<?> filtering;
    private int generation, screen = HOME, filter, sort, previous = HOME, lastAccess = -1;
    private boolean started, permissionDenied, resumed;
    private String albumPath, albumVolume, query = "", problem;
    private RecyclerView grid;
    private LinearLayout header, nav, selection, root;
    private TextView tally;
    private EditText search;
    private AppPanel apps;
    private Dialog sheet;
    Ui ui;
    LinearLayout body;
    List<MediaItem> media = Collections.emptyList();
    MediaStats stats;
    Duplicates.Result copies;
    Thumbnails thumbs;
    StartupFolders folders;
    StoragePanel storagePanel;
    final Map<Uri, MediaItem> chosen = new LinkedHashMap<>();

    @Override
    public void onCreate(Bundle state) {
        super.onCreate(state);
        ui = new Ui(this);
        folders = new StartupFolders(this);
        storagePanel = new StoragePanel(this);
        SharedPreferences preferences = getPreferences(MODE_PRIVATE);
        boolean firstRun = !preferences.getBoolean(ASKED_MEDIA, false);
        permissionDenied = !firstRun && access() == 0;
        thumbs = new Thumbnails(this);
        getWindow().setDecorFitsSystemWindows(false);
        root = ui.col();
        root.setBackgroundColor(BG);
        root.setOnApplyWindowInsetsListener(
                (v, i) -> {
                    Insets in =
                            i.getInsets(
                                    WindowInsets.Type.systemBars()
                                            | WindowInsets.Type.displayCutout()
                                            | WindowInsets.Type.ime());
                    v.setPadding(in.left, in.top, in.right, in.bottom);
                    return WindowInsets.CONSUMED;
                });
        header = ui.put(root, ui.row());
        body = ui.add(root, ui.col(), MATCH, 0, 1);
        selection = ui.put(root, ui.row());
        nav = ui.put(root, ui.row());
        setContentView(root);
        if (state != null) {
            awaitingRemoval = state.getBoolean("awaitingRemoval");
            screen = state.getInt("screen", HOME);
            if (screen == DUPLICATES) screen = HOME;
            filter = state.getInt("filter", 0);
            sort = state.getInt("sort", 0);
            albumPath = state.getString("album");
            albumVolume = state.getString("volume");
        }
        if (Build.VERSION.SDK_INT >= 33)
            getOnBackInvokedDispatcher()
                    .registerOnBackInvokedCallback(
                            android.window.OnBackInvokedDispatcher.PRIORITY_DEFAULT, this::back);
        render();
        if (firstRun && state == null) {
            preferences.edit().putBoolean(ASKED_MEDIA, true).apply();
            if (access() == 0) permissions();
        }
    }

    @Override
    protected void onSaveInstanceState(Bundle state) {
        super.onSaveInstanceState(state);
        state.putBoolean("awaitingRemoval", awaitingRemoval);
        state.putInt("screen", screen);
        state.putInt("filter", filter);
        state.putInt("sort", sort);
        state.putString("album", albumPath);
        state.putString("volume", albumVolume);
    }

    @Override
    public void onConfigurationChanged(Configuration config) {
        super.onConfigurationChanged(config);
        if (screen == APPS && apps != null) {
            navigation();
            apps.resize();
        } else if (hashes == null) render();
    }

    @Override
    protected void onResume() {
        super.onResume();
        resumed = true;
        if (screen == HOME) {
            folders.refresh();
            storagePanel.refresh(false);
        }
        if (screen == APPS) {
            if (started && apps != null) apps.reload();
        } else if (hashes == null && !removing()) refresh(false);
        started = true;
    }

    @Override
    protected void onPause() {
        resumed = false;
        super.onPause();
    }

    // Android 11–12 fallback. On Android 13+ the dispatcher registered in onCreate handles back.
    @android.annotation.SuppressLint("GestureBackNavigation")
    @Override
    public void onBackPressed() {
        back();
    }

    private void back() {
        if (awaitingRemoval) return;
        if (apps != null && apps.back()) return;
        if (validation != null) {
            validation.cancel();
            validation = null;
            updateSelection();
            return;
        }
        if (!chosen.isEmpty()) {
            chosen.clear();
            updateSelection();
            return;
        }
        if (search != null && search.getVisibility() == View.VISIBLE) {
            showSearch(false);
            return;
        }
        if (screen == GALLERY && albumPath != null) {
            go(ALBUMS);
            return;
        }
        if (screen == DUPLICATES) {
            go(HOME);
            return;
        }
        if (screen == GALLERY && previous == ALBUMS) {
            go(ALBUMS);
            return;
        }
        if (screen != HOME) {
            go(HOME);
            return;
        }
        finish();
    }

    @Override
    protected void onDestroy() {
        folders.close();
        storagePanel.close();
        if (sheet != null) sheet.dismiss();
        if (apps != null) apps.close();
        if (scan != null) scan.cancel();
        if (hashes != null) hashes.cancel();
        if (validation != null) validation.cancel();
        thumbs.close();
        worker.shutdownNow();
        main.removeCallbacksAndMessages(null);
        super.onDestroy();
    }

    void report(String text) {
        Toast.makeText(this, text, Toast.LENGTH_SHORT).show();
    }

    private boolean allowed(String permission) {
        return checkSelfPermission(permission) == PackageManager.PERMISSION_GRANTED;
    }

    int access() {
        // Distinguish all-files access from media-only grants to invalidate stale previews.
        if (LocalStorage.allowed()) return 3 | 8;
        if (Build.VERSION.SDK_INT < 33)
            return allowed(Manifest.permission.READ_EXTERNAL_STORAGE) ? 3 : 0;
        int a =
                (allowed(Manifest.permission.READ_MEDIA_IMAGES) ? 1 : 0)
                        | (allowed(Manifest.permission.READ_MEDIA_VIDEO) ? 2 : 0);
        if (Build.VERSION.SDK_INT >= 34
                && allowed(Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED)) a |= 4;
        return a;
    }

    boolean partial() {
        return (access() & 3) != 3;
    }

    void permissions() {
        String[] permissions =
                Build.VERSION.SDK_INT < 33
                        ? new String[] {Manifest.permission.READ_EXTERNAL_STORAGE}
                        : Build.VERSION.SDK_INT < 34
                                ? new String[] {
                                    Manifest.permission.READ_MEDIA_IMAGES,
                                    Manifest.permission.READ_MEDIA_VIDEO
                                }
                                : new String[] {
                                    Manifest.permission.READ_MEDIA_IMAGES,
                                    Manifest.permission.READ_MEDIA_VIDEO,
                                    Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED
                                };
        if (permissionDenied
                && access() == 0
                && !shouldShowRequestPermissionRationale(permissions[0])) {
            startActivity(
                    new Intent(
                            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                            Uri.parse("package:" + getPackageName())));
            return;
        }
        requestPermissions(permissions, PERMISSION);
    }

    @Override
    public void onRequestPermissionsResult(int code, String[] permissions, int[] results) {
        super.onRequestPermissionsResult(code, permissions, results);
        if (code == PERMISSION) {
            permissionDenied = access() == 0;
            if (resumed) refresh(false);
        }
    }

    void permissionCard(LinearLayout parent) {
        LinearLayout p = ui.put(parent, ui.col());
        p.setBackground(ui.shape(PANEL, 18));
        ui.pad(p, 18, 18);
        ui.put(p, ui.text(getString(R.string.media_access_title), 20, WHITE, true));
        ui.gap(p, 9);
        ui.put(p, ui.text(getString(R.string.media_access_info), 15, MUTED, false));
        ui.gap(p, 18);
        ui.put(
                p,
                ui.button(
                        getString(
                                permissionDenied
                                        ? R.string.media_manage_access
                                        : R.string.media_choose_access),
                        MINT,
                        BG,
                        this::permissions));
    }

    void loading(LinearLayout p) {
        if (problem != null) {
            ui.put(p, ui.text(problem, 15, ORANGE, false));
            return;
        }
        LinearLayout l = ui.put(p, ui.row());
        ui.pad(l, 16, 22);
        ui.add(l, new ProgressBar(this), 24, 24);
        ui.gap(l, 14);
        ui.put(l, ui.text(getString(R.string.media_loading), 15, MUTED, false));
    }

    private void refresh(boolean manual) {
        if (manual && screen == HOME) {
            folders.refresh();
            storagePanel.refresh(true);
        }
        if (screen == APPS) {
            if (apps != null) apps.reload();
            return;
        }
        if (hashes != null || removing()) return;
        if (scan != null) scan.cancel();
        int a = access();
        boolean invalidate = a != lastAccess || partial();
        lastAccess = a;
        problem = null;
        if (invalidate) {
            if (sheet != null) sheet.dismiss();
            thumbs.close();
            thumbs = new Thumbnails(this);
            stats = null;
            media = Collections.emptyList();
            chosen.clear();
            copies = null;
            if (screen == DUPLICATES) screen = HOME;
            render();
        }
        if (a == 0) return;
        CancellationSignal signal = scan = new CancellationSignal();
        List<MediaItem> before = media;
        boolean loaded = stats != null;
        worker.execute(
                () -> {
                    try {
                        List<MediaItem> items = MediaLibrary.load(this, signal);
                        MediaStats snapshot = new MediaStats(items);
                        boolean same = loaded && items.size() == before.size();
                        if (same)
                            for (int i = 0; i < items.size(); i++) {
                                if (!items.get(i).matches(before.get(i))) {
                                    same = false;
                                    break;
                                }
                            }
                        boolean changed = !same;
                        main.post(
                                () -> {
                                    if (signal != scan || signal.isCanceled() || isDestroyed())
                                        return;
                                    scan = null;
                                    if (changed) {
                                        // The initial media query can finish while the user is
                                        // choosing storage access.
                                        if (loaded && sheet != null) sheet.dismiss();
                                        media = items;
                                        stats = snapshot;
                                        copies = null;
                                        chosen.clear();
                                        if (screen == DUPLICATES) {
                                            screen = HOME;
                                            report(getString(R.string.media_scan_again));
                                        }
                                    }
                                    if (screen != APPS && (changed || manual || screen == HOME))
                                        render();
                                    if (manual) report(getString(R.string.media_updated));
                                });
                    } catch (Exception e) {
                        main.post(
                                () -> {
                                    if (signal != scan || signal.isCanceled() || isDestroyed())
                                        return;
                                    scan = null;
                                    problem = getString(R.string.media_refresh_error);
                                    if (screen != APPS) {
                                        if (stats == null) render();
                                        else report(problem);
                                    }
                                });
                    }
                });
    }

    private void go(int target) {
        navigate(target, 0, null);
    }

    private void navigate(int target, int category, MediaStats.Album album) {
        if (removing() || (apps != null && apps.pending())) return;
        if (target == DUPLICATES && scan != null) {
            scan.cancel();
            scan = null;
        }
        if (hashes != null) {
            hashes.cancel();
            hashes = null;
        }
        if (apps != null) {
            apps.close();
            apps = null;
        }
        if (sheet != null) sheet.dismiss();
        hideKeyboard();
        int old = screen;
        previous = old;
        screen = target;
        query = "";
        filter = category;
        sort = 0;
        albumPath = album == null ? null : album.folder;
        albumVolume = album == null ? null : album.volume;
        chosen.clear();
        render();
        if (target == HOME) {
            storagePanel.refresh(false);
            folders.refresh();
        }
        if (old == APPS && target != APPS) refresh(false);
    }

    void albums() {
        go(ALBUMS);
    }

    void gallery(int category) {
        navigate(GALLERY, category, null);
    }

    void openAlbum(MediaStats.Album album) {
        navigate(GALLERY, 0, album);
    }

    private void render() {
        generation++;
        if (filtering != null) filtering.cancel(true);
        grid = null;
        search = null;
        tally = null;
        folders.detach();
        storagePanel.detach();
        body.removeAllViews();
        navigation();
        updateSelection();
        if (screen == HOME) new Overview(this);
        else if (screen == APPS) apps = new AppPanel(this, ui, body);
        else if (access() == 0) {
            LinearLayout p = ui.put(body, ui.col());
            ui.pad(p, 16, 12);
            permissionCard(p);
        } else if (stats == null) loading(body);
        else if (screen == DUPLICATES && copies == null) hashScreen();
        else library();
    }

    private void navigation() {
        boolean compact = ui.compactHeight();
        header.removeAllViews();
        nav.removeAllViews();
        ui.pad(header, 11, compact ? 0 : 7);
        boolean sub = albumPath != null || screen == DUPLICATES;
        if (sub)
            ui.add(
                    header,
                    ui.action(R.drawable.ic_back, getString(R.string.screen_back), this::back),
                    44,
                    44);
        else if (screen == HOME
                && (access() == 0 || getResources().getConfiguration().screenWidthDp >= 360)) {
            ImageView logo = ui.add(header, new ImageView(this), 39, 39);
            logo.setImageResource(R.drawable.launcher);
            logo.setBackground(ui.shape(PANEL, 11));
            logo.setClipToOutline(true);
            ui.gap(header, 9);
        } else ui.gap(header, 7);
        String title =
                screen == HOME
                        ? getString(R.string.screen_app_name)
                        : screen == DUPLICATES
                                ? getString(R.string.media_duplicates)
                                : albumPath != null
                                        ? albumPath.substring(albumPath.lastIndexOf('/') + 1)
                                        : getString(TABS[screen]);
        ui.add(header, ui.fitted(title, 16, 22, WHITE, true), 0, 46, 1);
        if (screen == HOME) ui.add(header, Language.button(this), 42, 44);
        if (screen != APPS && screen != DUPLICATES && access() != 0)
            ui.add(
                    header,
                    ui.action(
                            R.drawable.ic_search,
                            getString(R.string.screen_search),
                            () -> {
                                if (screen == HOME) gallery(0);
                                if (search != null)
                                    showSearch(search.getVisibility() != View.VISIBLE);
                            }),
                    46,
                    44);
        if (screen != DUPLICATES)
            ui.add(
                    header,
                    ui.action(
                            R.drawable.ic_refresh,
                            getString(R.string.screen_refresh),
                            () -> refresh(true)),
                    46,
                    44);
        nav.setBackgroundColor(0xff14191f);
        ui.pad(nav, 4, compact ? 3 : 6);
        for (int i = 0; i < TABS.length; i++) {
            int next = i;
            boolean selected = screen == i || (screen == DUPLICATES && i == HOME);
            LinearLayout button =
                    ui.add(nav, compact ? ui.row() : ui.col(), 0, compact ? 44 : 56, 1);
            ui.tap(
                    button,
                    selected ? 0xff1d3532 : 0,
                    16,
                    () -> {
                        if (next != screen || sub) go(next);
                    });
            button.setGravity(Gravity.CENTER);
            int color = selected ? MINT : MUTED;
            ui.add(button, ui.icon(ICONS[i], color), 22, 22);
            ui.gap(button, 4);
            TextView label =
                    ui.add(
                            button,
                            ui.fitted(getString(TABS[i]), 9, 11, color, selected),
                            compact ? WRAP : MATCH,
                            18);
            label.setGravity(Gravity.CENTER);
        }
    }

    private void hideKeyboard() {
        if (getCurrentFocus() != null)
            getSystemService(InputMethodManager.class)
                    .hideSoftInputFromWindow(getCurrentFocus().getWindowToken(), 0);
    }

    private void showSearch(boolean visible) {
        search.setVisibility(visible ? View.VISIBLE : View.GONE);
        if (visible) {
            search.requestFocus();
            search.post(
                    () -> {
                        if (search != null)
                            getSystemService(InputMethodManager.class).showSoftInput(search, 0);
                    });
        } else {
            hideKeyboard();
            search.setText("");
        }
    }

    private void library() {
        LinearLayout tools = ui.put(body, ui.col());
        ui.pad(tools, 14, 0);
        if (screen != DUPLICATES) {
            search = ui.add(tools, new EditText(this), MATCH, 46);
            search.setSingleLine();
            search.setBackground(ui.shape(PANEL, 13));
            search.setTextColor(WHITE);
            search.setHintTextColor(MUTED);
            search.setTextSize(15);
            ui.pad(search, 15, 0);
            search.setHint(screen == ALBUMS ? R.string.media_find_album : R.string.media_find_file);
            search.setText(query);
            search.setVisibility(query.isEmpty() ? View.GONE : View.VISIBLE);
            search.addTextChangedListener(
                    new TextWatcher() {
                        public void beforeTextChanged(CharSequence s, int a, int b, int c) {}

                        public void onTextChanged(CharSequence s, int a, int b, int c) {}

                        public void afterTextChanged(Editable s) {
                            query = s.toString();
                            refilter();
                        }
                    });
            if (partial()) {
                ui.gap(tools, 6);
                ui.put(
                        tools,
                        ui.button(
                                getString(R.string.media_partial_access),
                                SOFT,
                                ORANGE,
                                this::permissions));
            }
        }
        if (screen == GALLERY) {
            ui.gap(tools, ui.compactHeight() ? 2 : 8);
            HorizontalScrollView bar = ui.put(tools, new HorizontalScrollView(this));
            bar.setHorizontalScrollBarEnabled(false);
            LinearLayout choices = ui.row();
            bar.addView(choices);
            for (int i = 0; i < KINDS.length; i++) {
                int category = i;
                TextView chip =
                        ui.button(
                                getString(KINDS[i]),
                                i == filter ? MINT : PANEL,
                                i == filter ? BG : MUTED,
                                () -> {
                                    if (category == filter) return;
                                    filter = category;
                                    render();
                                });
                if (getResources().getConfiguration().screenWidthDp < 360) ui.pad(chip, 9, 7);
                ui.add(choices, chip, WRAP, 40);
                ui.gap(choices, 6);
                if (i == filter)
                    bar.post(() -> bar.scrollTo(Math.max(0, chip.getRight() - bar.getWidth()), 0));
            }
        }
        if (screen == DUPLICATES) {
            ui.put(
                    tools,
                    ui.text(
                            getString(R.string.media_extra_copies, bytes(copies.extraBytes)),
                            18,
                            MINT,
                            true));
            if (!ui.compactHeight() || copies.skipped > 0) {
                ui.gap(tools, 7);
                ui.put(
                        tools,
                        ui.text(
                                getString(R.string.media_group_description)
                                        + (copies.skipped > 0
                                                ? " "
                                                        + getString(
                                                                R.string.media_skipped,
                                                                count(copies.skipped))
                                                : ""),
                                13,
                                MUTED,
                                false));
            }
            if (!copies.groups.isEmpty()) {
                ui.gap(tools, 10);
                ui.put(
                        tools,
                        ui.button(
                                getString(R.string.media_select_duplicates),
                                SOFT,
                                MINT,
                                () -> {
                                    if (removing() || screen != DUPLICATES || copies == null)
                                        return;
                                    chosen.clear();
                                    for (List<MediaItem> group : copies.groups)
                                        for (int i = 1; i < group.size(); i++) {
                                            if (chosen.size() >= 500) {
                                                report(getString(R.string.media_first_duplicates));
                                                updateSelection();
                                                return;
                                            }
                                            MediaItem m = group.get(i);
                                            chosen.put(m.uri, m);
                                        }
                                    updateSelection();
                                }));
            }
        }
        LinearLayout info = ui.add(tools, ui.row(), MATCH, ui.compactHeight() ? 38 : 48);
        tally = ui.add(info, ui.single("", 13, MUTED, false), 0, WRAP, 1);
        if (screen == GALLERY) {
            int[] order = {R.string.media_by_size, R.string.media_newest, R.string.media_oldest};
            TextView orderBtn =
                    ui.button(
                            getString(order[sort]),
                            0,
                            MINT,
                            () -> {
                                sort = (sort + 1) % 3;
                                render();
                            });
            ui.pad(orderBtn, 5, 4);
            ui.add(info, orderBtn, WRAP, ui.compactHeight() ? 38 : 46);
        }
        grid = ui.add(body, new RecyclerView(this), MATCH, 0, 1);
        grid.setItemAnimator(null);
        grid.setClipToPadding(false);
        ui.pad(grid, 12, 2);
        refilter();
    }

    private void refilter() {
        if (grid == null) return;
        final int request = ++generation, page = screen, category = filter, order = sort;
        final String needle = query.trim().toLowerCase(Locale.ROOT),
                path = albumPath,
                volume = albumVolume;
        final List<MediaItem> snapshot = media;
        final MediaStats summary = stats;
        final Duplicates.Result groups = copies;
        if (filtering != null) filtering.cancel(true);
        filtering =
                worker.submit(
                        () -> {
                            List<Object> rows = new ArrayList<>();
                            long bytes = 0;
                            if (page == DUPLICATES) {
                                for (List<MediaItem> g : groups.groups) {
                                    rows.add(
                                            getString(
                                                    R.string.media_duplicate_caption,
                                                    count(g.size()),
                                                    bytes(g.get(0).size)));
                                    rows.addAll(g);
                                }
                            } else if (page == ALBUMS) {
                                for (MediaStats.Album a : summary.albums) {
                                    if (!needle.isEmpty()
                                            && !a.folder.toLowerCase(Locale.ROOT).contains(needle))
                                        continue;
                                    rows.add(a);
                                    bytes += a.bytes;
                                }
                            } else {
                                for (MediaItem m : snapshot) {
                                    if (Thread.currentThread().isInterrupted()) return;
                                    if (path != null
                                            && (!path.equals(m.folder) || !volume.equals(m.volume)))
                                        continue;
                                    if (category == 1 && !m.video
                                            || category == 2 && m.video
                                            || category == 3 && !m.screenshot) continue;
                                    if (!needle.isEmpty()
                                            && !m.name.toLowerCase(Locale.ROOT).contains(needle)
                                            && !m.folder.toLowerCase(Locale.ROOT).contains(needle))
                                        continue;
                                    rows.add(m);
                                    bytes += m.size;
                                }
                                if (order != 0)
                                    rows.sort(
                                            (a, b) ->
                                                    Long.compare(
                                                                    ((MediaItem) a).modified,
                                                                    ((MediaItem) b).modified)
                                                            * (order == 1 ? -1 : 1));
                            }
                            String label =
                                    page == DUPLICATES
                                            ? getString(
                                                    R.string.media_duplicate_count,
                                                    count(groups.groups.size()))
                                            : getResources()
                                                    .getQuantityString(
                                                            R.plurals.media_summary,
                                                            rows.size(),
                                                            count(rows.size()),
                                                            bytes(bytes));
                            if (rows.isEmpty())
                                rows.add(
                                        page == DUPLICATES
                                                ? getString(R.string.media_no_duplicates)
                                                : getString(R.string.media_no_matches));
                            main.post(
                                    () -> {
                                        if (request != generation || grid == null || isDestroyed())
                                            return;
                                        tally.setText(label);
                                        Configuration cfg = getResources().getConfiguration();
                                        int min =
                                                cfg.screenWidthDp < 355 && cfg.fontScale > 1.1f
                                                        ? 2
                                                        : 3;
                                        int cols =
                                                page == ALBUMS
                                                        ? 1
                                                        : Math.max(
                                                                min,
                                                                Math.min(
                                                                        8,
                                                                        cfg.screenWidthDp
                                                                                / (ui
                                                                                                .compactHeight()
                                                                                        ? 105
                                                                                        : 125)));
                                        int width =
                                                (getResources().getDisplayMetrics().widthPixels
                                                                - ui.dp(24))
                                                        / cols;
                                        if (grid.getWidth() > 0)
                                            width = (grid.getWidth() - ui.dp(24)) / cols;
                                        LibraryAdapter adapter =
                                                new LibraryAdapter(
                                                        this, rows, width, summary.bytes);
                                        GridLayoutManager layout =
                                                new GridLayoutManager(this, cols);
                                        layout.setSpanSizeLookup(
                                                new GridLayoutManager.SpanSizeLookup() {
                                                    public int getSpanSize(int pos) {
                                                        return adapter.isTile(pos) ? 1 : cols;
                                                    }
                                                });
                                        grid.setLayoutManager(layout);
                                        grid.setAdapter(adapter);
                                    });
                        });
    }

    String location(MediaItem m) {
        return ("external_primary".equals(m.volume) ? "" : m.volume + " / ")
                + (m.folder.isEmpty() ? "/" : m.folder);
    }

    void duplicates() {
        go(DUPLICATES);
    }

    private Duplicates.Progress comparisonProgress(
            CancellationSignal signal, ProgressBar bar, TextView status) {
        return (done, total) ->
                main.post(
                        () -> {
                            if (hashes != signal || isDestroyed()) return;
                            bar.setIndeterminate(false);
                            bar.setMax(Math.max(1, total));
                            bar.setProgress(done);
                            status.setText(
                                    getString(
                                            R.string.comparison_progress,
                                            count(done),
                                            count(total)));
                        });
    }

    private void hashScreen() {
        LinearLayout p = ui.put(body, ui.col());
        ui.pad(p, 20, 16);
        TextView status = ui.put(p, ui.text(getString(R.string.media_comparing), 19, WHITE, true));
        ui.gap(p, 15);
        ProgressBar bar =
                ui.add(
                        p,
                        new ProgressBar(this, null, android.R.attr.progressBarStyleHorizontal),
                        MATCH,
                        14);
        bar.setIndeterminate(true);
        ui.gap(p, 10);
        ui.put(p, ui.text(getString(R.string.media_comparison_info), 14, MUTED, false));
        ui.gap(p, 16);
        ui.put(p, ui.button(getString(R.string.media_stop), SOFT, WHITE, () -> go(HOME)));
        CancellationSignal signal = hashes = new CancellationSignal();
        List<MediaItem> items = media;
        worker.execute(
                () -> {
                    try {
                        Duplicates.Result result =
                                Duplicates.find(
                                        this,
                                        items,
                                        signal,
                                        comparisonProgress(signal, bar, status));
                        main.post(
                                () -> {
                                    if (signal != hashes || isDestroyed()) return;
                                    copies = result;
                                    hashes = null;
                                    render();
                                });
                    } catch (RuntimeException e) {
                        main.post(
                                () -> {
                                    if (signal != hashes || isDestroyed()) return;
                                    hashes = null;
                                    go(HOME);
                                    report(getString(R.string.media_stopped));
                                });
                    }
                });
    }

    private boolean removing() {
        return validation != null || awaitingRemoval;
    }

    void toggle(MediaItem item) {
        if (removing()) return;
        if (chosen.containsKey(item.uri)) chosen.remove(item.uri);
        else if (chosen.size() < 500) chosen.put(item.uri, item);
        else report(getString(R.string.media_selection_limit));
        updateSelection();
    }

    private void updateSelection() {
        boolean active = !chosen.isEmpty();
        selection.removeAllViews();
        selection.setVisibility(active ? View.VISIBLE : View.GONE);
        nav.setVisibility(active ? View.GONE : View.VISIBLE);
        if (grid != null && grid.getAdapter() instanceof LibraryAdapter a) a.refreshSelection(grid);
        if (!active) return;
        selection.setBackgroundColor(PANEL);
        ui.pad(selection, 6, 9);
        ui.add(
                selection,
                ui.action(
                        R.drawable.ic_close,
                        getString(R.string.media_clear_selection),
                        () -> {
                            if (!removing()) {
                                chosen.clear();
                                updateSelection();
                            }
                        }),
                44,
                44);
        long total = 0;
        for (MediaItem m : chosen.values()) total += m.size;
        LinearLayout details = ui.add(selection, ui.col(), 0, WRAP, 1);
        ui.put(details, ui.single(bytes(total), 16, WHITE, true));
        ui.put(
                details,
                ui.single(
                        getString(R.string.media_selected, count(chosen.size())),
                        12,
                        MUTED,
                        false));
        ui.add(
                selection,
                ui.button(
                        getString(removing() ? R.string.media_checking : R.string.media_cleanup),
                        MINT,
                        BG,
                        this::review),
                WRAP,
                46);
        ui.gap(selection, 9);
    }

    Dialog panel(LinearLayout content) {
        Dialog d = new Dialog(this);
        d.requestWindowFeature(Window.FEATURE_NO_TITLE);
        ScrollView scroll = new ScrollView(this);
        ui.pad(content, 20, 20);
        scroll.addView(content);
        d.setContentView(scroll);
        Window w = d.getWindow();
        w.setBackgroundDrawable(ui.shape(PANEL, 22));
        w.setDimAmount(.64f);
        w.setGravity(Gravity.CENTER);
        w.setLayout(Math.min(ui.dp(490), root.getWidth() - ui.dp(24)), WRAP);
        d.setOnDismissListener(
                ignored -> {
                    if (sheet == d) sheet = null;
                });
        sheet = d;
        return d;
    }

    void preview(MediaItem item) {
        LinearLayout p = ui.col();
        Dialog d = panel(p);
        ImageView image = ui.add(p, new ImageView(this), MATCH, 230);
        image.setScaleType(ImageView.ScaleType.FIT_CENTER);
        image.setBackground(ui.shape(BG, 15));
        image.setClipToOutline(true);
        thumbs.show(image, item, 1000);
        d.setOnDismissListener(
                x -> {
                    thumbs.clear(image);
                    if (sheet == d) sheet = null;
                });
        ui.gap(p, 15);
        ui.put(p, ui.text(item.name, 18, WHITE, true));
        ui.gap(p, 7);
        ui.put(p, ui.text(location(item), 13, MUTED, false));
        ui.gap(p, 10);
        ui.put(
                p,
                ui.text(
                        bytes(item.size)
                                + (item.width > 0 ? "  ·  " + item.width + " × " + item.height : "")
                                + (item.video ? "  ·  " + duration(item.duration) : ""),
                        14,
                        MINT,
                        true));
        ui.gap(p, 18);
        LinearLayout actions = ui.put(p, ui.row());
        ui.add(
                actions,
                ui.button(
                        getString(item.video ? R.string.media_watch : R.string.media_open),
                        SOFT,
                        WHITE,
                        () -> {
                            try {
                                Intent open =
                                        new Intent(Intent.ACTION_VIEW)
                                                .setDataAndType(item.uri, item.mime)
                                                .addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
                                startActivity(open);
                                d.dismiss();
                            } catch (RuntimeException e) {
                                report(getString(R.string.media_no_viewer));
                            }
                        }),
                0,
                46,
                1);
        ui.gap(actions, 10);
        ui.add(
                actions,
                ui.button(
                        getString(R.string.media_select),
                        MINT,
                        BG,
                        () -> {
                            d.dismiss();
                            if (screen == HOME) gallery(0);
                            toggle(item);
                        }),
                0,
                46,
                1);
        d.show();
    }

    private void review() {
        if (chosen.isEmpty() || removing() || (sheet != null && sheet.isShowing())) return;
        List<MediaItem> items = new ArrayList<>(chosen.values());
        if (screen == DUPLICATES && copies != null) {
            for (List<MediaItem> group : copies.groups) {
                if (group.stream().allMatch(m -> chosen.containsKey(m.uri))) {
                    report(getString(R.string.media_keep_original));
                    return;
                }
            }
        }
        LinearLayout p = ui.col();
        Dialog d = panel(p);
        long total = 0;
        for (MediaItem m : items) total += m.size;
        ui.put(p, ui.text(getString(R.string.media_cleanup_size, bytes(total)), 21, WHITE, true));
        ui.gap(p, 6);
        ui.put(
                p,
                ui.text(
                        getString(R.string.media_cleanup_count, count(items.size())),
                        14,
                        MUTED,
                        false));
        ui.gap(p, 14);
        ListView list = ui.add(p, new ListView(this), MATCH, Math.min(190, items.size() * 58));
        list.setAdapter(
                new BaseAdapter() {
                    public int getCount() {
                        return items.size();
                    }

                    public Object getItem(int i) {
                        return items.get(i);
                    }

                    public long getItemId(int i) {
                        return i;
                    }

                    public View getView(int i, View old, ViewGroup parent) {
                        MediaItem m = items.get(i);
                        LinearLayout line = ui.col();
                        ui.pad(line, 0, 9);
                        ui.put(line, ui.single(m.name, 14, WHITE, true));
                        ui.put(
                                line,
                                ui.single(bytes(m.size) + "  ·  " + location(m), 12, MUTED, false));
                        return line;
                    }
                });
        list.setNestedScrollingEnabled(true);
        ui.gap(p, 12);
        ui.put(p, ui.text(getString(R.string.media_trash_info), 14, MUTED, false));
        ui.gap(p, 14);
        ui.put(
                p,
                ui.button(
                        getString(R.string.media_trash), MINT, BG, () -> submit(d, items, false)));
        ui.gap(p, 8);
        ui.put(
                p,
                ui.button(
                        getString(R.string.media_delete_permanently),
                        0xff41232d,
                        RED,
                        () -> submit(d, items, true)));
        ui.gap(p, 5);
        ui.put(p, ui.button(getString(R.string.screen_cancel), 0, MUTED, d::dismiss));
        d.show();
    }

    private void submit(Dialog review, List<MediaItem> items, boolean permanent) {
        if (review != sheet || !review.isShowing() || removing()) return;
        review.dismiss();
        // A refresh may have discarded the selection while the dialog was open.
        // Accept this review only once, for the exact snapshots that were shown.
        if (!resumed
                || isFinishing()
                || isDestroyed()
                || items.isEmpty()
                || chosen.size() != items.size()
                || items.stream().anyMatch(item -> chosen.get(item.uri) != item)) return;
        if (scan != null) {
            scan.cancel();
            scan = null;
        }
        CancellationSignal signal = validation = new CancellationSignal();
        Duplicates.Result groups = screen == DUPLICATES ? copies : null;
        updateSelection();
        worker.execute(
                () -> {
                    try {
                        // Include retained originals in the freshness check, never in the delete
                        // request.
                        List<MediaItem> check = new ArrayList<>(items);
                        if (groups != null) {
                            java.util.Set<Uri> selected = new java.util.HashSet<>();
                            for (MediaItem m : items) selected.add(m.uri);
                            for (List<MediaItem> group : groups.groups) {
                                if (group.stream().anyMatch(m -> selected.contains(m.uri))) {
                                    for (MediaItem m : group)
                                        if (!selected.contains(m.uri)) check.add(m);
                                }
                            }
                        }
                        MediaLibrary.validate(this, check, signal);
                        ArrayList<Uri> uris = new ArrayList<>();
                        for (MediaItem m : items) uris.add(m.uri);
                        PendingIntent confirmation =
                                permanent
                                        ? MediaStore.createDeleteRequest(getContentResolver(), uris)
                                        : MediaStore.createTrashRequest(
                                                getContentResolver(), uris, true);
                        main.post(
                                () -> {
                                    if (signal != validation || isDestroyed()) return;
                                    validation = null;
                                    if (!resumed || isFinishing()) {
                                        updateSelection();
                                        report(getString(R.string.media_retry));
                                        return;
                                    }
                                    try {
                                        awaitingRemoval = true;
                                        startIntentSenderForResult(
                                                confirmation.getIntentSender(),
                                                permanent ? PERMANENT : TRASH,
                                                null,
                                                0,
                                                0,
                                                0);
                                    } catch (Exception e) {
                                        awaitingRemoval = false;
                                        updateSelection();
                                        report(getString(R.string.media_confirmation_failed));
                                    }
                                });
                    } catch (Exception e) {
                        main.post(
                                () -> {
                                    if (signal != validation || isDestroyed()) return;
                                    validation = null;
                                    updateSelection();
                                    report(getString(R.string.media_validation_failed));
                                    refresh(true);
                                });
                    }
                });
    }

    @Override
    protected void onActivityResult(int request, int result, Intent data) {
        super.onActivityResult(request, result, data);
        if (request == TRASH || request == PERMANENT) {
            awaitingRemoval = false;
            if (result == RESULT_OK) {
                chosen.clear();
                copies = null;
                storagePanel.invalidate();
                if (screen == DUPLICATES) go(HOME);
                report(
                        getString(
                                request == TRASH
                                        ? R.string.media_trashed
                                        : R.string.media_deleted));
            } else report(getString(R.string.media_cancelled));
            updateSelection();
        }
    }
}
