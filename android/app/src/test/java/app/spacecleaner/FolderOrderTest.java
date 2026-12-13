package app.spacecleaner;

import static org.junit.Assert.assertEquals;

import org.junit.Test;

import java.util.ArrayList;
import java.util.Arrays;
import java.util.List;

public class FolderOrderTest {
    private record Row(String sortId, String sortName, long sortSize, long sortModified)
            implements FolderOrder.Item {}

    private static List<String> sorted(FolderOrder order, boolean descending, Row... rows) {
        List<Row> entries = new ArrayList<>(Arrays.asList(rows));
        entries.sort(order.comparator(descending));
        List<String> ids = new ArrayList<>();
        for (Row row : entries) ids.add(row.sortId());
        return ids;
    }

    @Test
    public void zeroBytesAndVeryLargeSizesAreKnownInBothDirections() {
        Row[] entries = {
            new Row("folder", "Camera", 0, 0),
            new Row("unknown", "Z", -1, 0),
            new Row("other", "A", Long.MIN_VALUE, 0),
            new Row("file", "clip.mp4", 1L << 33, 0),
            new Row("full", "Archives", Long.MAX_VALUE, 0)
        };
        assertEquals(
                List.of("folder", "file", "full", "other", "unknown"),
                sorted(FolderOrder.SIZE, false, entries));
        assertEquals(
                List.of("full", "file", "folder", "other", "unknown"),
                sorted(FolderOrder.SIZE, true, entries));
    }

    @Test
    public void modificationSortMixesFilesAndFoldersAndKeepsUnknownDatesLast() {
        Row[] entries = {
            new Row("zero", "B", 3, 0),
            new Row("old", "Archive", 0, 1),
            new Row("unknown", "A", 0, -1),
            new Row("new", "Photo.jpg", 1, 1_800_000_000_000L)
        };
        assertEquals(
                List.of("old", "new", "unknown", "zero"),
                sorted(FolderOrder.MODIFIED, false, entries));
        assertEquals(
                List.of("new", "old", "unknown", "zero"),
                sorted(FolderOrder.MODIFIED, true, entries));
    }

    @Test
    public void naturalNamesHandleMultipleRunsCaseAndHugeNumbers() {
        Row[] entries = {
            new Row("d", "ФОТО10_2", 0, 0),
            new Row("c", "фото2_10", 0, 0),
            new Row("b", "Фото0002_2", 0, 0),
            new Row("a", "Фото0", 0, 0),
            new Row("e", "Фото" + "9".repeat(80), 0, 0),
            new Row("f", "Фото1" + "0".repeat(80), 0, 0)
        };
        assertEquals(
                List.of("a", "b", "c", "d", "e", "f"), sorted(FolderOrder.NAME, false, entries));
        assertEquals(
                List.of("f", "e", "d", "c", "b", "a"), sorted(FolderOrder.NAME, true, entries));
    }

    @Test
    public void identicalPrimaryKeysUseNameThenStableIdRegardlessOfDirection() {
        Row[] entries = {
            new Row("x", "file10", 90, 50),
            new Row("b", "File2", 90, 50),
            new Row("a", "FILE2", 90, 50)
        };
        for (FolderOrder order : new FolderOrder[] {FolderOrder.SIZE, FolderOrder.MODIFIED}) {
            assertEquals(List.of("a", "b", "x"), sorted(order, false, entries));
            assertEquals(List.of("a", "b", "x"), sorted(order, true, entries));
        }
        assertEquals(List.of("a", "b", "x"), sorted(FolderOrder.NAME, false, entries));
        assertEquals(List.of("x", "a", "b"), sorted(FolderOrder.NAME, true, entries));
    }
}
