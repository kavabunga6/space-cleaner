package app.spacecleaner;

import static app.spacecleaner.Ui.*;

import android.app.Activity;
import android.app.Dialog;
import android.app.LocaleManager;
import android.content.Context;
import android.content.res.Configuration;
import android.content.res.Resources;
import android.graphics.Color;
import android.graphics.drawable.ColorDrawable;
import android.os.Build;
import android.os.LocaleList;
import android.view.View;
import android.view.Window;
import android.widget.LinearLayout;
import android.widget.ScrollView;

import java.util.Locale;

final class Language {
    private static volatile Resources active;
    private static final String PREFERENCES = "language";
    private static final String TAG = "tag";

    private Language() {}

    // Android 13+ persists the app locale and also offers the choice in system settings.
    static Context attach(Context base) {
        if (Build.VERSION.SDK_INT < 33) {
            String tag = selection(base);
            if (!tag.isEmpty()) {
                Configuration override = new Configuration();
                override.setLocales(LocaleList.forLanguageTags(tag));
                base = base.createConfigurationContext(override);
            }
        }
        active = base.getResources();
        return base;
    }

    static Resources resources() {
        return active;
    }

    static boolean russian() {
        return "ru".equals(resources().getString(R.string.language_tag));
    }

    static Locale locale() {
        return russian() ? Locale.forLanguageTag("ru-RU") : Locale.US;
    }

    private static String selection(Context context) {
        if (Build.VERSION.SDK_INT >= 33) {
            LocaleList locales =
                    context.getSystemService(LocaleManager.class).getApplicationLocales();
            return locales.isEmpty() ? "" : locales.get(0).getLanguage();
        }
        return context.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE).getString(TAG, "");
    }

    private static void change(Activity host, String tag) {
        if (tag.equals(selection(host))) return;
        if (Build.VERSION.SDK_INT >= 33) {
            host.getSystemService(LocaleManager.class)
                    .setApplicationLocales(LocaleList.forLanguageTags(tag));
        } else {
            host.getSharedPreferences(PREFERENCES, Context.MODE_PRIVATE)
                    .edit()
                    .putString(TAG, tag)
                    .apply();
            host.recreate();
        }
    }

    static View button(Activity host) {
        Ui ui = new Ui(host);
        String title = host.getString(R.string.language_title);
        View button = ui.action(R.drawable.ic_language, title, () -> show(host, ui, title));
        button.setTooltipText(title);
        return button;
    }

    private static void show(Activity host, Ui ui, String title) {
        Dialog dialog = new Dialog(host);
        dialog.requestWindowFeature(Window.FEATURE_NO_TITLE);
        LinearLayout body = ui.col();
        body.setBackground(ui.shape(PANEL, 22));
        ui.pad(body, 16, 16);
        ui.pad(ui.put(body, ui.text(title, 19, WHITE, true)), 10, 4);
        ui.gap(body, 10);
        String selected = selection(host);
        String[] tags = {"", "en", "ru"};
        int[] labels = {
            R.string.language_system, R.string.language_english, R.string.language_russian
        };
        for (int i = 0; i < tags.length; i++) {
            String tag = tags[i];
            boolean current = selected.equals(tag);
            LinearLayout option = ui.put(body, ui.row());
            ui.pad(option, 10, 8);
            option.setMinimumHeight(ui.dp(50));
            option.setSelected(current);
            ui.add(
                    option,
                    ui.text(host.getString(labels[i]), 16, current ? MINT : WHITE, current),
                    0,
                    WRAP,
                    1);
            if (current) ui.add(option, ui.icon(R.drawable.ic_tick, MINT), 22, 22);
            ui.tap(
                    option,
                    current ? 0xff193b37 : Color.TRANSPARENT,
                    12,
                    () -> {
                        dialog.dismiss();
                        change(host, tag);
                    });
        }
        ScrollView scroll = new ScrollView(host);
        scroll.addView(body);
        dialog.setContentView(scroll);
        dialog.getWindow().setBackgroundDrawable(new ColorDrawable(Color.TRANSPARENT));
        dialog.show();
        int width = Math.min(ui.dp(380), host.getWindow().getDecorView().getWidth() - ui.dp(32));
        dialog.getWindow().setLayout(width, WRAP);
    }
}
