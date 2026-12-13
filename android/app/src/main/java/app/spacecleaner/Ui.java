package app.spacecleaner;

import android.content.Context;
import android.content.res.ColorStateList;
import android.graphics.*;
import android.graphics.drawable.*;
import android.text.TextUtils;
import android.view.*;
import android.widget.*;

final class Ui {
    static final int BG = 0xff0e1116,
            PANEL = 0xff191e26,
            SOFT = 0xff232a34,
            LINE = 0xff2b333f,
            WHITE = 0xfff0f3f8,
            MUTED = 0xffa4afc1,
            MINT = 0xff50e0b8,
            PURPLE = 0xffa397ff,
            BLUE = 0xff65b5ff,
            ORANGE = 0xffffbd74,
            RED = 0xffff8995;
    static final int MATCH = -1, WRAP = -2;
    private static final int[] UNITS = {
        R.string.media_byte,
        R.string.media_kb,
        R.string.media_mb,
        R.string.media_gb,
        R.string.media_tb
    };
    final Context c;

    Ui(Context c) {
        this.c = c;
    }

    int dp(int n) {
        return Math.round(c.getResources().getDisplayMetrics().density * n);
    }

    int dim(int n) {
        return n < 0 ? n : dp(n);
    }

    LinearLayout line(boolean horizontal) {
        LinearLayout l = new LinearLayout(c);
        l.setOrientation(horizontal ? LinearLayout.HORIZONTAL : LinearLayout.VERTICAL);
        l.setGravity(horizontal ? Gravity.CENTER_VERTICAL : Gravity.START);
        return l;
    }

    boolean compactHeight() {
        android.content.res.Configuration cfg = c.getResources().getConfiguration();
        return cfg.screenWidthDp >= 550 && cfg.screenHeightDp < 480;
    }

    LinearLayout row() {
        return line(true);
    }

    LinearLayout col() {
        return line(false);
    }

    <T extends View> T add(LinearLayout parent, T v, int w, int h, float weight) {
        parent.addView(v, new LinearLayout.LayoutParams(dim(w), dim(h), weight));
        return v;
    }

    <T extends View> T add(LinearLayout parent, T v, int w, int h) {
        return add(parent, v, w, h, 0);
    }

    <T extends View> T put(LinearLayout parent, T v) {
        return add(parent, v, MATCH, WRAP);
    }

    void gap(LinearLayout p, int n) {
        if (p.getOrientation() == LinearLayout.HORIZONTAL) add(p, new Space(c), n, 1);
        else add(p, new Space(c), 1, n);
    }

    void pad(View v, int x, int y) {
        v.setPadding(dp(x), dp(y), dp(x), dp(y));
    }

    GradientDrawable shape(int color, int r) {
        GradientDrawable g = new GradientDrawable();
        g.setColor(color);
        g.setCornerRadius(dp(r));
        return g;
    }

    void tap(View v, int color, int r, Runnable run) {
        v.setBackground(
                new RippleDrawable(
                        ColorStateList.valueOf(0x24ffffff), shape(color, r), shape(WHITE, r)));
        v.setOnClickListener(t -> run.run());
        v.setFocusable(true);
    }

    TextView text(String s, int sp, int color, boolean bold) {
        TextView t = new TextView(c);
        t.setText(s);
        t.setTextColor(color);
        t.setTextSize(sp);
        t.setTypeface(Typeface.create(bold ? "sans-serif-medium" : "sans-serif", Typeface.NORMAL));
        t.setIncludeFontPadding(false);
        t.setGravity(Gravity.CENTER_VERTICAL);
        return t;
    }

    TextView single(String s, int sp, int color, boolean bold) {
        TextView t = text(s, sp, color, bold);
        t.setSingleLine();
        t.setEllipsize(TextUtils.TruncateAt.END);
        return t;
    }

    TextView fitted(String s, int min, int max, int color, boolean bold) {
        TextView t = single(s, max, color, bold);
        t.setHorizontallyScrolling(false);
        t.setAutoSizeTextTypeUniformWithConfiguration(
                min, max, 1, android.util.TypedValue.COMPLEX_UNIT_SP);
        return t;
    }

    ImageView icon(int res, int color) {
        ImageView v = new ImageView(c);
        v.setImageResource(res);
        v.setColorFilter(color);
        return v;
    }

    ImageView action(int res, String desc, Runnable run) {
        ImageView v = icon(res, WHITE);
        pad(v, 12, 12);
        v.setContentDescription(desc);
        tap(v, 0, 20, run);
        return v;
    }

    TextView button(String label, int bg, int color, Runnable run) {
        TextView b = single(label, 14, color, true);
        b.setGravity(Gravity.CENTER);
        pad(b, 14, 9);
        b.setMinHeight(dp(44));
        tap(b, bg, 13, run);
        return b;
    }

    static String bytes(long n) {
        double v = n;
        int k = 0;
        while (v >= 1024 && k < UNITS.length - 1) {
            v /= 1024;
            k++;
        }
        return String.format(
                Language.locale(),
                v >= 100 || k == 0 ? "%.0f %s" : "%.1f %s",
                v,
                Language.resources().getString(UNITS[k]));
    }

    static String count(int n) {
        return String.format(Language.locale(), "%,d", n);
    }

    static String duration(long ms) {
        long s = ms / 1000;
        return s < 3600
                ? String.format(Language.locale(), "%d:%02d", s / 60, s % 60)
                : String.format(Language.locale(), "%d:%02d:%02d", s / 3600, s / 60 % 60, s % 60);
    }

    static final class Ring extends View {
        private final Paint p = new Paint(Paint.ANTI_ALIAS_FLAG);
        private final float[] portions;
        private final int[] colors = {PURPLE, MINT, 0xff556379, 0xff2e3743};
        private final RectF rect = new RectF();
        private android.animation.ValueAnimator animation;
        private float fraction = 1f;

        public Ring(Context c) {
            this(c, 1, 1, 0, 0);
        }

        Ring(Context c, long total, long free, long video, long photos) {
            super(c);
            long used = Math.max(0, total - free);
            float div = Math.max(1, total);
            portions =
                    new float[] {
                        Math.min(used, video) / div,
                        Math.min(photos, Math.max(0, used - video)) / div,
                        Math.max(0, used - video - photos) / div,
                        free / div
                    };
            p.setStyle(Paint.Style.STROKE);
        }

        @Override
        protected void onAttachedToWindow() {
            super.onAttachedToWindow();
            if (!android.animation.ValueAnimator.areAnimatorsEnabled()) return;
            animation = android.animation.ValueAnimator.ofFloat(0, 1);
            animation.setDuration(440);
            animation.setInterpolator(new android.view.animation.DecelerateInterpolator());
            animation.addUpdateListener(
                    a -> {
                        fraction = (Float) a.getAnimatedValue();
                        invalidate();
                    });
            animation.start();
        }

        @Override
        protected void onDetachedFromWindow() {
            if (animation != null) animation.cancel();
            fraction = 1f;
            super.onDetachedFromWindow();
        }

        protected void onDraw(Canvas canvas) {
            float stroke = getWidth() * .099f, angle = -90f;
            float margin = stroke / 2 + 1;
            p.setStrokeWidth(stroke);
            rect.set(margin, margin, getWidth() - margin, getHeight() - margin);
            for (int i = 0; i < portions.length; i++) {
                float degrees = 360 * portions[i] * fraction;
                p.setColor(colors[i]);
                if (degrees > 0)
                    canvas.drawArc(
                            rect, angle, Math.max(degrees - 2, Math.min(.7f, degrees)), false, p);
                angle += degrees;
            }
        }
    }
}
