package app.spacecleaner;

import static org.junit.Assert.assertEquals;
import static org.junit.Assert.assertFalse;
import static org.junit.Assert.assertTrue;
import static org.junit.Assert.fail;

import android.content.pm.ApplicationInfo;

import app.spacecleaner.Applications.Identity;

import org.junit.Test;

import java.io.IOException;

/** Pure selection and command validation. No shell or device is involved. */
public class ApplicationsTest {
    private static final String SELF = "app.spacecleaner";
    private static final String APP = "com.example.editor_v2";

    private static Identity entry(String name, int uid, long version) {
        return new Identity(name, uid, 0, version, 100, 200);
    }

    @Test
    public void restrictsToOneExplicitProfile() throws Exception {
        assertEquals(
                "/system/bin/pm uninstall --user 10 --versionCode 5000000000 com.example.editor_v2",
                Applications.uninstallCommand(10, entry(APP, 1012345, 5_000_000_000L), SELF));
        assertEquals(
                "/system/bin/pm uninstall --user 0 --versionCode 42 com.example.tools",
                Applications.uninstallCommand(0, entry("com.example.tools", 12345, 42), SELF));
    }

    @Test
    public void rejectsUnsafeNamesAndProfiles() {
        for (String name :
                new String[] {
                    null,
                    "",
                    "-a",
                    ".app",
                    "com..test",
                    "com.example ",
                    "a\nb",
                    "other;app",
                    "test.app --user all",
                    "com.app|x",
                    "com.\u202eapp",
                    "com.$(name)",
                    "com.app/side",
                    "com.app\u0000",
                    SELF
                }) {
            rejected(0, entry(name, 12345, 1));
        }
        rejected(-1, entry(APP, 12345, 1));
        rejected(Integer.MAX_VALUE, entry(APP, 12345, 1));
        rejected(10, entry(APP, 12345, 1));
        rejected(0, entry(APP, 1012345, 1));
        rejected(0, entry(APP, -1, 1));
        rejected(0, entry(APP, 12345, -1));
        rejected(0, entry(APP, 12345, Long.MAX_VALUE));
        assertFalse(Applications.allowedName(SELF, APP, "different.app"));
        assertFalse(Applications.allowedName(SELF, APP, null));
    }

    @Test
    public void rejectsReplacementAndChangedSystemStatus() {
        Identity old = entry(APP, 12345, 4);
        assertTrue(old.matches(entry(APP, 12345, 4)));
        assertFalse(old.matches(entry("com.example.other", 12345, 4)));
        assertFalse(old.matches(entry(APP, 12346, 4)));
        assertFalse(old.matches(entry(APP, 12345, 5)));
        assertFalse(old.matches(new Identity(APP, 12345, 0, 4, 101, 200)));
        assertFalse(old.matches(new Identity(APP, 12345, 0, 4, 100, 201)));
        assertFalse(
                old.matches(new Identity(APP, 12345, ApplicationInfo.FLAG_SYSTEM, 4, 100, 200)));
        assertFalse(
                old.matches(
                        new Identity(
                                APP, 12345, ApplicationInfo.FLAG_UPDATED_SYSTEM_APP, 4, 100, 200)));
    }

    @Test
    public void limitsUntrustedLabelsInConfirmation() {
        assertEquals("Test Tool", Applications.displayName("Test\n\u202eTool\u2069", APP));
        assertEquals(APP, Applications.displayName("\u202e\u2028\u200d", APP));
        assertEquals(120, Applications.displayName("A".repeat(150), APP).length());
    }

    private static void rejected(int profile, Identity selected) {
        try {
            Applications.uninstallCommand(profile, selected, SELF);
            fail("Invalid selection should fail");
        } catch (IOException expected) {
            // Rejected before execution.
        }
    }
}
