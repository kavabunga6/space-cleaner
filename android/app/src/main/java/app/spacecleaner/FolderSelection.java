package app.spacecleaner;

import java.util.ArrayList;
import java.util.LinkedHashMap;
import java.util.List;

final class FolderSelection<T extends FolderSelection.Item> {
    interface Item {
        long selectionBytes();

        boolean removable();
    }

    // Keep the original contribution even if a folder's totals change before deselection.
    private static final class Contribution {
        final long bytes;
        final boolean removable;

        Contribution(long bytes, boolean removable) {
            this.bytes = Math.max(0L, bytes);
            this.removable = removable;
        }
    }

    private final LinkedHashMap<T, Contribution> selected = new LinkedHashMap<>();
    private long bytes;
    private int blocked;

    boolean isEmpty() {
        return selected.isEmpty();
    }

    boolean contains(T item) {
        return selected.containsKey(item);
    }

    int size() {
        return selected.size();
    }

    long bytes() {
        return bytes;
    }

    boolean canRemove() {
        return !isEmpty() && blocked == 0;
    }

    List<T> snapshot() {
        return new ArrayList<>(selected.keySet());
    }

    void toggle(T item) {
        Contribution previous = selected.remove(item);
        if (previous == null) {
            add(item, item.removable());
        } else {
            bytes -= previous.bytes;
            if (!previous.removable) blocked--;
        }
    }

    private void add(T item, boolean removable) {
        Contribution value = new Contribution(item.selectionBytes(), removable);
        selected.put(item, value);
        bytes += value.bytes;
        if (!removable) blocked++;
    }

    void clear() {
        selected.clear();
        bytes = 0;
        blocked = 0;
    }

    void selectFiles(List<T> items) {
        clear();
        for (T item : items) {
            if (item.removable() && !contains(item)) add(item, true);
        }
    }
}
