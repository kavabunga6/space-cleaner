package app.spacecleaner;

import java.util.Comparator;

/** Shared ordering for files and directories within the current folder. */
enum FolderOrder {
    SIZE,
    NAME,
    MODIFIED;

    public interface Item {
        String sortName();

        String sortId();

        long sortSize();

        long sortModified();
    }

    Comparator<Item> comparator(boolean descending) {
        return (left, right) -> {
            if (this != NAME) {
                long a = this == SIZE ? left.sortSize() : left.sortModified();
                long b = this == SIZE ? right.sortSize() : right.sortModified();
                // A zero-byte file is valid. Zero timestamps mean "unknown".
                boolean knownA = this == SIZE ? a >= 0 : a > 0;
                boolean knownB = this == SIZE ? b >= 0 : b > 0;
                if (knownA != knownB) return knownA ? -1 : 1;
                if (knownA && a != b) return descending ? Long.compare(b, a) : Long.compare(a, b);
            }
            int names = natural(left.sortName(), right.sortName());
            if (names != 0) return this == NAME && descending ? -names : names;
            return left.sortId().compareTo(right.sortId());
        };
    }

    private static boolean digit(char c) {
        return c >= '0' && c <= '9';
    }

    // Compare digit runs by significant length, then digit by digit. No substring
    // allocation, regex, or integer overflow, even for long camera sequence IDs.
    private static int natural(String a, String b) {
        int i = 0, j = 0;
        while (i < a.length() && j < b.length()) {
            if (digit(a.charAt(i)) && digit(b.charAt(j))) {
                while (i < a.length() && a.charAt(i) == '0') i++;
                while (j < b.length() && b.charAt(j) == '0') j++;
                int startA = i, startB = j;
                while (i < a.length() && digit(a.charAt(i))) i++;
                while (j < b.length() && digit(b.charAt(j))) j++;
                int length = Integer.compare(i - startA, j - startB);
                if (length != 0) return length;
                while (startA < i) {
                    int cmp = Character.compare(a.charAt(startA++), b.charAt(startB++));
                    if (cmp != 0) return cmp;
                }
            } else {
                int x = a.codePointAt(i), y = b.codePointAt(j);
                if (x != y) {
                    int cmp =
                            Integer.compare(
                                    Character.toLowerCase(Character.toUpperCase(x)),
                                    Character.toLowerCase(Character.toUpperCase(y)));
                    if (cmp != 0) return cmp;
                }
                i += Character.charCount(x);
                j += Character.charCount(y);
            }
        }
        return Integer.compare(a.length() - i, b.length() - j);
    }
}
