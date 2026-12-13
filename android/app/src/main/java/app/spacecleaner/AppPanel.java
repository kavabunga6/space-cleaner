package app.spacecleaner;

import static app.spacecleaner.Ui.*;

import android.app.Activity;
import android.app.Dialog;
import android.content.*;
import android.graphics.Color;
import android.graphics.drawable.ColorDrawable;
import android.graphics.drawable.Drawable;
import android.net.Uri;
import android.os.Build;
import android.provider.Settings;
import android.text.*;
import android.util.LruCache;
import android.view.*;
import android.view.inputmethod.InputMethodManager;
import android.widget.*;

import androidx.recyclerview.widget.LinearLayoutManager;
import androidx.recyclerview.widget.RecyclerView;

import app.spacecleaner.Applications.Entry;

import java.io.IOException;
import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.concurrent.*;

/** Installed applications for the active Android profile. Root is opt-in per visit. */
final class AppPanel {
    private final Activity host;
    private final Ui ui;
    private final EditText search;
    private final LinearLayout controls, top, bar;
    private final TextView rootButton, summary, total;
    private final TextView[] tabs = new TextView[3];
    private final LinearLayoutManager layout;
    private final RecyclerView list;
    private final Rows rows = new Rows();
    private final ExecutorService work = Executors.newSingleThreadExecutor();
    private final ExecutorService icons = Executors.newFixedThreadPool(2);
    private final LruCache<String, Drawable.ConstantState> cache = new LruCache<>(48);
    private final List<Entry> visible = new ArrayList<>();
    private List<Entry> apps = new ArrayList<>();
    private int filter;
    private boolean closed, loading, again, busy, root, registered;
    private Dialog dialog;
    private final BroadcastReceiver changes =
            new BroadcastReceiver() {
                @Override
                public void onReceive(Context context, Intent intent) {
                    reload();
                }
            };

    AppPanel(Activity host, Ui ui, LinearLayout body) {
        this.host = host;
        this.ui = ui;
        LinearLayout tools = ui.put(body, ui.col());
        ui.pad(tools, 16, 6);
        controls = ui.put(tools, ui.col());
        top = ui.put(controls, ui.row());
        LinearLayout field = ui.add(top, ui.row(), 0, 48, 1);
        field.setBackground(ui.shape(PANEL, 15));
        ImageView glass = ui.add(field, ui.icon(R.drawable.ic_search, MUTED), 40, 40);
        ui.pad(glass, 10, 10);
        search = ui.add(field, input(host.getString(R.string.apps_search)), 0, MATCH, 1);
        ImageView clear =
                ui.add(
                        field,
                        ui.action(
                                R.drawable.ic_close,
                                host.getString(R.string.apps_clear_search),
                                () -> search.setText("")),
                        44,
                        44);
        clear.setVisibility(View.GONE);
        ui.gap(top, 10);
        rootButton =
                ui.add(
                        top,
                        ui.button(
                                host.getString(R.string.apps_root), SOFT, MUTED, this::toggleRoot),
                        WRAP,
                        48);
        ui.add(controls, new View(host), 10, 12);
        bar = ui.put(controls, ui.row());
        int[] names = {R.string.screen_all, R.string.apps_personal, R.string.apps_system};
        for (int i = 0; i < tabs.length; i++) {
            if (i != 0) ui.gap(bar, 6);
            int position = i;
            TextView tab =
                    ui.add(
                            bar,
                            ui.button(
                                    host.getString(names[i]),
                                    PANEL,
                                    MUTED,
                                    () -> {
                                        filter = position;
                                        display(false);
                                    }),
                            0,
                            44,
                            1);
            ui.pad(tab, 4, 0);
            tabs[i] = tab;
        }
        resize();
        LinearLayout counts = ui.put(tools, ui.row());
        summary = ui.add(counts, ui.single("", 13, MUTED, false), 0, 24, 1);
        total = ui.add(counts, ui.single("", 13, MINT, true), WRAP, 24);
        list = ui.add(body, new RecyclerView(host), MATCH, 0, 1);
        layout = new LinearLayoutManager(host);
        list.setLayoutManager(layout);
        list.setAdapter(rows);
        list.setItemAnimator(null);
        watch(
                search,
                () -> {
                    clear.setVisibility(search.length() > 0 ? View.VISIBLE : View.GONE);
                    display(false);
                });
        IntentFilter events = new IntentFilter();
        events.addAction(Intent.ACTION_PACKAGE_ADDED);
        events.addAction(Intent.ACTION_PACKAGE_REMOVED);
        events.addAction(Intent.ACTION_PACKAGE_REPLACED);
        events.addDataScheme("package");
        try {
            if (Build.VERSION.SDK_INT >= 33)
                host.registerReceiver(changes, events, Context.RECEIVER_NOT_EXPORTED);
            else host.registerReceiver(changes, events);
            registered = true;
        } catch (SecurityException unavailable) {
            // Host also refreshes on resume.
        }
        reload();
    }

    void resize() {
        boolean compact = ui.compactHeight();
        controls.setOrientation(compact ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL);
        controls.setGravity(android.view.Gravity.CENTER_VERTICAL);
        for (View part : new View[] {top, bar}) {
            part.setLayoutParams(
                    new LinearLayout.LayoutParams(compact ? 0 : MATCH, WRAP, compact ? 1 : 0));
        }
        for (TextView tab : tabs) {
            tab.setLayoutParams(new LinearLayout.LayoutParams(0, ui.dp(compact ? 48 : 44), 1));
        }
        controls.setPadding(0, 0, 0, ui.dp(compact ? 3 : 12));
    }

    private EditText input(String hint) {
        EditText text = new EditText(host);
        text.setBackground(null);
        text.setTextSize(15);
        text.setTextColor(WHITE);
        text.setHintTextColor(MUTED);
        text.setHint(hint);
        text.setSingleLine();
        text.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        ui.pad(text, 0, 0);
        return text;
    }

    private static void watch(EditText field, Runnable update) {
        field.addTextChangedListener(
                new TextWatcher() {
                    public void beforeTextChanged(
                            CharSequence s, int start, int count, int after) {}

                    public void onTextChanged(CharSequence s, int start, int before, int count) {}

                    public void afterTextChanged(Editable s) {
                        update.run();
                    }
                });
    }

    void reload() {
        if (closed) return;
        if (loading || busy) {
            again = true;
            return;
        }
        loading = true;
        if (apps.isEmpty()) display(true);
        else summary.setText(host.getString(R.string.apps_refreshing));
        work.execute(
                () -> {
                    try {
                        List<Entry> fresh = Applications.list(host);
                        host.runOnUiThread(() -> refreshed(fresh));
                    } catch (RuntimeException error) {
                        host.runOnUiThread(() -> refreshed(null));
                    }
                });
    }

    private void refreshed(List<Entry> fresh) {
        if (closed) return;
        loading = false;
        if (fresh != null) apps = fresh;
        display(true);
        if (fresh == null) message(host.getString(R.string.apps_refresh_error));
        if (again && !busy) {
            again = false;
            reload();
        }
    }

    private void display(boolean preserve) {
        int first = layout.findFirstVisibleItemPosition();
        View anchor = first >= 0 ? layout.findViewByPosition(first) : null;
        int offset = anchor == null ? 0 : anchor.getTop();
        String key = first >= 0 && first < visible.size() ? visible.get(first).packageName : "";
        String q = search.getText().toString().trim().toLowerCase(Locale.ROOT);
        int position = Math.max(0, first);
        long bytes = 0;
        visible.clear();
        for (Entry e : apps) {
            if (filter != 0 && e.system != (filter == 2)) continue;
            if (!q.isEmpty()
                    && !e.name.toLowerCase(Locale.ROOT).contains(q)
                    && !e.packageName.toLowerCase(Locale.ROOT).contains(q)) continue;
            if (e.packageName.equals(key)) position = visible.size();
            visible.add(e);
            bytes += e.size;
        }
        for (int i = 0; i < tabs.length; i++) {
            boolean selected = i == filter;
            tabs[i].setSelected(selected);
            tabs[i].setTextColor(selected ? MINT : MUTED);
            tabs[i].setBackground(ui.shape(selected ? 0xff193931 : PANEL, 13));
        }
        summary.setText(
                busy
                        ? host.getString(R.string.apps_running)
                        : loading
                                ? host.getString(R.string.apps_refreshing)
                                : visible.isEmpty()
                                        ? host.getString(R.string.apps_empty)
                                        : host.getString(
                                                R.string.apps_count, count(visible.size())));
        total.setText(
                visible.isEmpty() ? "" : host.getString(R.string.apps_apk_size, bytes(bytes)));
        rootButton.setText(root ? R.string.apps_root_active : R.string.apps_root);
        rootButton.setTextColor(root ? ORANGE : MUTED);
        rootButton.setContentDescription(
                host.getString(root ? R.string.apps_root_disable : R.string.apps_root_enable));
        rootButton.setEnabled(!busy);
        rows.notifyDataSetChanged();
        if (!visible.isEmpty())
            layout.scrollToPositionWithOffset(
                    preserve ? Math.min(position, visible.size() - 1) : 0, preserve ? offset : 0);
    }

    private final class Holder extends RecyclerView.ViewHolder {
        final ImageView icon, action;
        final TextView title, subtitle, size;
        Future<?> task;
        Entry entry;

        Holder(LinearLayout row) {
            super(row);
            row.setLayoutParams(new RecyclerView.LayoutParams(MATCH, WRAP));
            ui.pad(row, 16, 10);
            icon = ui.add(row, new ImageView(host), 40, 40);
            ui.gap(row, 12);
            LinearLayout labels = ui.add(row, ui.col(), 0, WRAP, 1);
            title = ui.put(labels, ui.single("", 15, WHITE, true));
            ui.gap(labels, 4);
            subtitle = ui.put(labels, ui.single("", 12, MUTED, false));
            ui.gap(row, 8);
            size = ui.add(row, ui.single("", 13, WHITE, true), WRAP, WRAP);
            ui.gap(row, 4);
            action = ui.add(row, new ImageView(host), 48, 48);
            ui.pad(action, 13, 13);
            ui.tap(row, 0, 12, () -> settings(entry));
            ui.tap(action, 0, 18, () -> choose(entry));
        }

        void bind(Entry app) {
            unbind();
            entry = app;
            title.setText(app.name);
            subtitle.setText(
                    app.system
                            ? host.getString(R.string.system_app_package, app.packageName)
                            : app.packageName);
            size.setText(app.size > 0 ? bytes(app.size) : "—");
            boolean lock = app.system && !root;
            action.setImageResource(lock ? R.drawable.ic_lock : R.drawable.ic_trash);
            action.setColorFilter(lock ? MUTED : root ? ORANGE : RED);
            action.setContentDescription(
                    host.getString(
                            lock
                                    ? R.string.apps_settings_for
                                    : root
                                            ? R.string.apps_uninstall_with_root
                                            : R.string.apps_uninstall_app,
                            app.name));
            String key = app.packageName + "|" + app.updated;
            Drawable.ConstantState hit = cache.get(key);
            if (hit != null) {
                icon.setImageDrawable(hit.newDrawable(host.getResources()));
                return;
            }
            icon.setImageResource(R.drawable.ic_apps);
            if (closed) return;
            task =
                    icons.submit(
                            () -> {
                                try {
                                    Drawable image = app.info.loadIcon(host.getPackageManager());
                                    host.runOnUiThread(
                                            () -> {
                                                if (closed || entry != app || image == null) return;
                                                if (image.getConstantState() != null)
                                                    cache.put(key, image.getConstantState());
                                                icon.setImageDrawable(image);
                                            });
                                } catch (RuntimeException unavailable) {
                                    // Keep the placeholder if the package disappears during
                                    // scrolling.
                                }
                            });
        }

        void unbind() {
            entry = null;
            if (task != null) task.cancel(true);
            task = null;
        }
    }

    private final class Rows extends RecyclerView.Adapter<Holder> {
        @Override
        public int getItemCount() {
            return visible.size();
        }

        @Override
        public Holder onCreateViewHolder(ViewGroup parent, int type) {
            return new Holder(ui.row());
        }

        @Override
        public void onBindViewHolder(Holder h, int index) {
            h.bind(visible.get(index));
        }

        @Override
        public void onViewRecycled(Holder holder) {
            holder.unbind();
        }
    }

    private void settings(Entry app) {
        if (app == null || busy || closed) return;
        try {
            host.startActivity(
                    new Intent(
                            Settings.ACTION_APPLICATION_DETAILS_SETTINGS,
                            Uri.fromParts("package", app.packageName, null)));
        } catch (RuntimeException unavailable) {
            message(host.getString(R.string.apps_settings_unavailable));
        }
    }

    private void choose(Entry app) {
        if (closed || busy || app == null) return;
        if (!Applications.stillInstalled(host, app)) {
            message(host.getString(R.string.apps_review_changes));
            reload();
            return;
        }
        if (root) {
            String note = host.getString(R.string.apps_root_question, app.name);
            if (app.system) note += "\n\n" + host.getString(R.string.apps_system_warning);
            confirm(
                    host.getString(R.string.apps_root_title),
                    note,
                    app,
                    host.getString(R.string.apps_uninstall),
                    () -> runRoot(app));
        } else if (app.system) {
            settings(app);
        } else {
            try {
                host.startActivity(
                        new Intent(
                                Intent.ACTION_DELETE,
                                Uri.fromParts("package", app.packageName, null)));
            } catch (RuntimeException unavailable) {
                settings(app);
            }
        }
    }

    private void toggleRoot() {
        if (closed || busy) return;
        if (root) {
            root = false;
            display(true);
            return;
        }
        confirm(
                host.getString(R.string.apps_root_access),
                host.getString(R.string.apps_root_info),
                null,
                host.getString(R.string.apps_request),
                () -> runRoot(null));
    }

    private void confirm(String caption, String note, Entry app, String label, Runnable run) {
        Dialog d = new Dialog(host);
        dialog = d;
        d.requestWindowFeature(Window.FEATURE_NO_TITLE);
        ScrollView scroll = new ScrollView(host);
        LinearLayout panel = ui.col();
        ui.pad(panel, 20, 20);
        scroll.setBackground(ui.shape(PANEL, 22));
        scroll.addView(panel);
        ui.put(panel, ui.text(caption, 20, WHITE, true));
        ui.gap(panel, 14);
        ui.put(panel, ui.text(note, 15, app != null && app.system ? RED : WHITE, false));
        EditText typed = null;
        if (app != null) {
            ui.gap(panel, 14);
            ui.put(panel, ui.text(app.packageName, 15, ORANGE, true));
            if (app.system) {
                ui.gap(panel, 10);
                ui.put(
                        panel,
                        ui.text(host.getString(R.string.apps_confirm_package), 14, MUTED, false));
                ui.gap(panel, 8);
                typed = ui.add(panel, input(host.getString(R.string.apps_package_name)), MATCH, 48);
                typed.setBackground(ui.shape(BG, 12));
                ui.pad(typed, 10, 0);
            }
        }
        ui.gap(panel, 20);
        LinearLayout buttons = ui.put(panel, ui.row());
        ui.add(
                buttons,
                ui.button(host.getString(R.string.screen_cancel), SOFT, WHITE, d::dismiss),
                0,
                48,
                1);
        ui.gap(buttons, 8);
        EditText check = typed;
        TextView ok =
                ui.add(
                        buttons,
                        ui.button(
                                label,
                                app == null ? MINT : RED,
                                BG,
                                () -> {
                                    if (closed
                                            || busy
                                            || (check != null
                                                    && !app.packageName.contentEquals(
                                                            check.getText()))) return;
                                    d.dismiss();
                                    run.run();
                                }),
                        0,
                        48,
                        1);
        ok.setFilterTouchesWhenObscured(true);
        if (check != null) {
            ok.setEnabled(false);
            ok.setAlpha(.4f);
            watch(
                    check,
                    () -> {
                        boolean valid = app.packageName.contentEquals(check.getText());
                        ok.setEnabled(valid);
                        ok.setAlpha(valid ? 1f : .4f);
                    });
        }
        d.setContentView(scroll);
        d.setOnDismissListener(
                ignored -> {
                    if (dialog == d) dialog = null;
                });
        Window window = d.getWindow();
        window.setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE);
        d.show();
        window.setLayout(
                Math.min(
                        host.getResources().getDisplayMetrics().widthPixels - ui.dp(32),
                        ui.dp(460)),
                WRAP);
    }

    private void runRoot(Entry app) {
        busy = true;
        display(true);
        work.execute(
                () -> {
                    boolean granted = false;
                    String outcome;
                    try {
                        if (app == null) {
                            granted = Applications.requestRoot();
                            outcome =
                                    host.getString(
                                            granted
                                                    ? R.string.apps_root_granted
                                                    : R.string.apps_root_denied);
                        } else {
                            Applications.uninstallRoot(host, app);
                            outcome = host.getString(R.string.apps_uninstalled);
                        }
                    } catch (Applications.OperationError error) {
                        outcome = host.getString(error.messageId);
                    } catch (IOException | RuntimeException error) {
                        outcome = host.getString(R.string.apps_root_failed);
                    }
                    String result = outcome;
                    boolean allowed = granted;
                    host.runOnUiThread(
                            () -> {
                                if (closed) return;
                                busy = false;
                                if (app == null) root = allowed;
                                message(result);
                                display(true);
                                if (app != null || again) {
                                    again = false;
                                    reload();
                                }
                            });
                });
    }

    private void message(String text) {
        Toast.makeText(host, text, Toast.LENGTH_LONG).show();
    }

    boolean pending() {
        if (busy) message(host.getString(R.string.apps_wait_root));
        return busy;
    }

    boolean back() {
        if (pending()) return true;
        if (dialog != null) {
            dialog.dismiss();
            return true;
        }
        if (!search.hasFocus() && search.length() == 0) return false;
        search.setText("");
        search.clearFocus();
        host.getSystemService(InputMethodManager.class)
                .hideSoftInputFromWindow(search.getWindowToken(), 0);
        return true;
    }

    void close() {
        closed = true;
        if (registered) {
            host.unregisterReceiver(changes);
            registered = false;
        }
        if (dialog != null) dialog.dismiss();
        list.setAdapter(null);
        work.shutdownNow();
        icons.shutdownNow();
        cache.evictAll();
    }
}
