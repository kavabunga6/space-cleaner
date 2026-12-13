package app.spacecleaner;

import static app.spacecleaner.Ui.*;

import android.graphics.Color;
import android.graphics.drawable.GradientDrawable;
import android.view.*;
import android.widget.*;

import androidx.recyclerview.widget.RecyclerView;

import java.util.*;

final class LibraryAdapter extends RecyclerView.Adapter<LibraryAdapter.Cell> {
    private static final int MEDIA = 1, ALBUM = 2, CAPTION = 3;
    private final MainActivity host;
    private final Ui ui;
    private final int width;
    private final List<Object> rows;
    final long total;

    LibraryAdapter(MainActivity host, List<Object> rows, int width, long total) {
        this.host = host;
        this.ui = host.ui;
        this.rows = rows;
        this.width = width;
        this.total = total;
    }

    boolean isTile(int i) {
        return i >= 0 && i < rows.size() && rows.get(i) instanceof MediaItem;
    }

    public int getItemCount() {
        return rows.size();
    }

    public int getItemViewType(int i) {
        return isTile(i) ? MEDIA : rows.get(i) instanceof MediaStats.Album ? ALBUM : CAPTION;
    }

    static class Cell extends RecyclerView.ViewHolder {
        ImageView image, check;
        TextView heading, sub, amount;
        View bar;

        Cell(View v) {
            super(v);
        }
    }

    static void frame(FrameLayout p, View v, int w, int h, int gravity, int margin) {
        FrameLayout.LayoutParams lp = new FrameLayout.LayoutParams(w, h, gravity);
        lp.setMargins(margin, margin, margin, margin);
        p.addView(v, lp);
    }

    private static void rounded(View view, GradientDrawable shape) {
        view.setBackground(shape);
        view.setClipToOutline(true);
    }

    @Override
    public Cell onCreateViewHolder(ViewGroup parent, int type) {
        if (type == MEDIA) {
            FrameLayout box = new FrameLayout(host);
            box.setLayoutParams(new RecyclerView.LayoutParams(MATCH, width));
            FrameLayout inner = new FrameLayout(host);
            frame(box, inner, MATCH, MATCH, Gravity.CENTER, ui.dp(2));
            rounded(inner, ui.shape(PANEL, 11));
            Cell h = new Cell(box);
            h.image = new ImageView(host);
            h.image.setScaleType(ImageView.ScaleType.CENTER_CROP);
            frame(inner, h.image, MATCH, MATCH, Gravity.CENTER, 0);
            View shade = new View(host);
            shade.setBackground(
                    new GradientDrawable(
                            GradientDrawable.Orientation.TOP_BOTTOM,
                            new int[] {Color.TRANSPARENT, 0xb8000000}));
            frame(inner, shade, MATCH, ui.dp(60), Gravity.BOTTOM, 0);
            h.amount = ui.single("", 13, WHITE, true);
            frame(inner, h.amount, WRAP, WRAP, Gravity.BOTTOM | Gravity.START, ui.dp(8));
            h.sub = ui.single("", 11, WHITE, true);
            h.sub.setBackground(ui.shape(0x9a080b11, 6));
            ui.pad(h.sub, 5, 3);
            frame(inner, h.sub, WRAP, WRAP, Gravity.TOP | Gravity.START, ui.dp(6));
            h.check = ui.icon(R.drawable.ic_tick, BG);
            h.check.setScaleType(ImageView.ScaleType.CENTER_INSIDE);
            ui.pad(h.check, 12, 12);
            frame(inner, h.check, ui.dp(44), ui.dp(44), Gravity.TOP | Gravity.END, 0);
            return h;
        }
        if (type == ALBUM) {
            LinearLayout row = ui.row();
            ui.pad(row, 4, 10);
            Cell h = new Cell(row);
            h.image = ui.add(row, new ImageView(host), 58, 58);
            h.image.setScaleType(ImageView.ScaleType.CENTER_CROP);
            rounded(h.image, ui.shape(SOFT, 13));
            ui.gap(row, 13);
            LinearLayout col = ui.add(row, ui.col(), 0, WRAP, 1);
            LinearLayout top = ui.put(col, ui.row());
            h.heading = ui.add(top, ui.single("", 16, WHITE, true), 0, WRAP, 1);
            ui.gap(top, 6);
            h.amount = ui.add(top, ui.single("", 14, MINT, true), WRAP, WRAP);
            ui.gap(col, 5);
            h.sub = ui.put(col, ui.single("", 12, MUTED, false));
            ui.gap(col, 9);
            FrameLayout track = ui.add(col, new FrameLayout(host), MATCH, 4);
            track.setBackground(ui.shape(SOFT, 2));
            h.bar = new View(host);
            h.bar.setBackground(ui.shape(MINT, 2));
            track.addView(h.bar, new FrameLayout.LayoutParams(MATCH, MATCH));
            h.bar.setPivotX(0);
            ui.gap(row, 8);
            ui.add(row, ui.icon(R.drawable.ic_arrow, MUTED), 16, 16);
            return h;
        }
        TextView title = ui.text("", 14, WHITE, true);
        ui.pad(title, 5, 12);
        return new Cell(title);
    }

    void refreshSelection(RecyclerView grid) {
        // Selection changes only affect the checkmark and tint. Keep thumbnails in flight.
        if (!grid.isComputingLayout()) notifyItemRangeChanged(0, rows.size(), Boolean.TRUE);
        else
            grid.post(
                    () -> {
                        if (grid.getAdapter() == this) refreshSelection(grid);
                    });
    }

    @Override
    public void onBindViewHolder(Cell h, int pos, List<Object> payloads) {
        if (payloads.isEmpty()) onBindViewHolder(h, pos);
        else if (rows.get(pos) instanceof MediaItem m) bindSelection(h, m);
    }

    @Override
    public void onBindViewHolder(Cell h, int pos) {
        Object item = rows.get(pos);
        if (item instanceof String) {
            ((TextView) h.itemView).setText((String) item);
        } else if (item instanceof MediaStats.Album a) {
            h.heading.setText(a.name);
            h.amount.setText(bytes(a.bytes));
            h.sub.setText(
                    host.getResources()
                            .getQuantityString(
                                    R.plurals.media_summary,
                                    a.items.size(),
                                    count(a.items.size()),
                                    host.location(a.items.get(0))));
            h.bar.setScaleX(Math.max(.007f, (float) a.bytes / Math.max(1, total)));
            host.thumbs.show(h.image, a.items.get(0), ui.dp(120));
            ui.tap(h.itemView, 0, 12, () -> host.openAlbum(a));
        } else if (item instanceof MediaItem m) {
            host.thumbs.show(h.image, m, Math.min(width, 640));
            h.amount.setText(bytes(m.size));
            h.sub.setVisibility(m.video ? View.VISIBLE : View.GONE);
            if (m.video)
                h.sub.setText(host.getString(R.string.video_duration, duration(m.duration)));
            h.itemView.setContentDescription(
                    host.getString(R.string.media_item_description, m.name, bytes(m.size)));
            bindSelection(h, m);
            h.check.setOnClickListener(v -> host.toggle(m));
            h.itemView.setOnClickListener(
                    v -> {
                        if (host.chosen.isEmpty()) host.preview(m);
                        else host.toggle(m);
                    });
            h.itemView.setOnLongClickListener(
                    v -> {
                        host.toggle(m);
                        return true;
                    });
        }
    }

    private void bindSelection(Cell h, MediaItem m) {
        boolean picked = host.chosen.containsKey(m.uri);
        h.image.setAlpha(picked ? .60f : 1f);
        h.check.setImageResource(picked ? R.drawable.ic_tick : 0);
        h.check.setContentDescription(
                host.getString(
                        picked ? R.string.media_item_deselect : R.string.media_item_select,
                        m.name));
        GradientDrawable mark = ui.shape(picked ? MINT : 0x45000000, 16);
        if (!picked) mark.setStroke(ui.dp(2), 0xe6ffffff);
        h.check.setBackground(new android.graphics.drawable.InsetDrawable(mark, ui.dp(10)));
        ui.pad(h.check, 13, 13);
    }

    @Override
    public void onViewRecycled(Cell h) {
        if (h.image != null) host.thumbs.clear(h.image);
    }
}
