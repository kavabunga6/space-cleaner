package app.spacecleaner;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;

import org.junit.Test;

import java.util.List;

public class FolderSelectionTest {
    private static final class Row implements FolderSelection.Item {
        long bytes;
        final boolean removable;

        Row(long bytes, boolean removable) {
            this.bytes = bytes;
            this.removable = removable;
        }

        @Override
        public long selectionBytes() {
            return bytes;
        }

        @Override
        public boolean removable() {
            return removable;
        }
    }

    private final FolderSelection<Row> selection = new FolderSelection<>();

    @Test
    public void onlyNonemptySelectionsWithoutBlockedItemsCanBeRemoved() {
        Row file = new Row(1L << 33, true);
        Row folder = new Row(41, false);
        Row unknown = new Row(-1, false);
        assertTrue(selection.isEmpty());
        assertFalse(selection.canRemove());
        selection.toggle(file);
        assertTrue(selection.contains(file));
        assertTrue(selection.canRemove());
        selection.toggle(folder);
        selection.toggle(unknown);
        assertEquals(3, selection.size());
        assertEquals((1L << 33) + 41, selection.bytes());
        assertFalse(selection.canRemove());
        folder.bytes = 100;
        selection.toggle(folder);
        assertFalse(selection.contains(folder));
        assertEquals(1L << 33, selection.bytes());
        assertFalse(selection.canRemove());
        selection.toggle(unknown);
        assertTrue(selection.canRemove());
        selection.toggle(file);
        assertTrue(selection.isEmpty());
        assertEquals(0, selection.bytes());
        assertFalse(selection.canRemove());
    }

    @Test
    public void selectFilesReplacesSelectionAndCountsEachObjectOnce() {
        Row folder = new Row(200, false);
        Row old = new Row(100, true);
        Row a = new Row(20, true);
        Row b = new Row(20, true);
        selection.toggle(old);
        selection.toggle(folder);
        selection.selectFiles(List.of(b, folder, a, b));
        assertEquals(List.of(b, a), selection.snapshot());
        assertEquals(40, selection.bytes());
        assertTrue(selection.canRemove());
        selection.selectFiles(List.of(folder));
        assertTrue(selection.isEmpty());
        assertEquals(0, selection.bytes());
        assertFalse(selection.canRemove());
    }

    @Test
    public void snapshotAndSelectionCanBeClearedIndependently() {
        Row folder = new Row(500, false);
        Row emptyFile = new Row(0, true);
        selection.toggle(folder);
        selection.toggle(emptyFile);
        List<Row> copy = selection.snapshot();
        copy.remove(folder);
        assertEquals(2, selection.size());
        selection.clear();
        assertEquals(List.of(emptyFile), copy);
        assertEquals(0, selection.bytes());
        assertFalse(selection.canRemove());
        selection.toggle(emptyFile);
        assertTrue(selection.canRemove());
    }
}
