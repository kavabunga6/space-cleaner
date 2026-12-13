# Space Cleaner for Android

[Русский](README.md) · **English**

Version 0.1.4 runs on Android 11 and later. The home screen shows free space, the largest media folders and previews of the largest files. Analysis runs locally.

> **GitHub Actions and releases provide a Debug APK only.** `SpaceCleaner-android-debug.apk` is a test build with debugging enabled. The Android SDK generates a temporary signing key on each workflow run. If signatures differ, you must uninstall the previous app before installing the new APK. This resets settings and folder permissions. To keep the same signature across updates, build locally and retain your test key.

<p align="center">
  <img src="docs/en/overview.png" width="23%" alt="Overview">
  <img src="docs/en/library.png" width="23%" alt="Gallery">
  <img src="docs/en/duplicates.png" width="23%" alt="Duplicates">
  <img src="docs/en/applications.png" width="23%" alt="Apps">
</p>

The screenshots show the English interface with sample files on an Android 16 emulator.

## Interface language

Space Cleaner follows your system language by default. It supports English and Russian and uses English if neither language is available.

On **Overview**, tap the globe to the left of the search icon to open the [language menu](docs/en/language.png). Choose **System default**, **English** or **Русский**. The app remembers your choice. On Android 13 and later, you can also change the [app language in Android settings](https://support.google.com/android/answer/12395118?hl=en).

## First launch

Android asks for access to photos and videos once on first launch. Space Cleaner reads the [MediaStore](https://developer.android.com/training/data-storage/shared/media) index in the background. The three largest media folders appear on the home screen. Tap a folder to browse its files or **All albums** to see all albums.

- With [limited access](https://developer.android.com/about/versions/14/changes/partial-photo-video-access), totals reflect only selected media. Change the selection on the home screen. If you decline, the app leaves the prompt closed on subsequent launches. You can still manage apps or select individual folders.
- The storage chart covers internal storage. Other usage includes files outside the app’s access. The gallery can include media on removable volumes. Screenshots count towards the photo total.

## Shared storage and Downloads

If Android says “Choose another folder”, return to Space Cleaner. The [system folder picker](https://developer.android.com/training/data-storage/shared/documents-files) blocks the volume root and the Download directory itself, even with broader permissions.

1. On **Overview**, tap **Allow folder access** → **Open settings**.
2. Enable [all-files access](https://developer.android.com/training/data-storage/manage-all-files) for Space Cleaner. This optional permission grants read and write access to shared storage without root. To revoke access, tap **Access** next to **Shared storage**.
3. Return to the app to start scanning mounted volumes in the background. Tap **Phone storage**, then **Download**, **Documents** or another directory. Use the [pin icon](docs/en/pin.png) to keep it on **Overview**. Tap the icon again to unpin.

The scan includes accessible files in shared storage, including `Android/media`. It skips restricted directories such as `Android/data`, `Android/obb` and `Android/sandbox`. Accessible folder totals will typically be smaller than the used space on the device chart.

Refresh inside a folder recalculates its branch and updates parent totals. Refresh on **Overview** rescans mounted storage, the media library and saved folders. Their sizes can overlap and are shown separately.

For limited access, tap **Add folder** → **Choose one folder**. With all-files access enabled, the document picker is under **Add folder** → [**System picker**](docs/en/add-folder.png). If the provider allows persistent access, the [selected directory](docs/en/folder.png) will appear under **My folders** and be scanned on startup. The × button disconnects it without deleting files.

### Sort and select files in a folder

Tap [**Size ↓**](docs/en/sort.png) below the folder totals to sort by size, name or modification date in either direction. The app remembers the order and keeps your selection when you change it.

Long press a row to [start selecting files](docs/en/selection.png). Tap other rows to select or deselect them. The toolbar shows the count and total size. Tap **All files** to select all deletable files directly in this folder. Use × or Back to clear your selection.

Tap **Delete…** to review file names and total size. Confirm with **Delete permanently**. Deletion in the folder browser **bypasses the trash**. Subfolders and their contents are excluded. Deselect any folders or protected files to enable deletion. The app refreshes the totals and reports how many files it deleted.

Before deleting from shared storage, Space Cleaner rechecks the file and its parent folder. Storage that cannot identify both items or delete files through an open directory handle is read-only in this view. For folders added through the system picker, the available checks depend on the document provider. Avoid moving or replacing files in other apps during cleanup.

## Media cleanup

1. Search the gallery by file or folder name. Filter by type and sort by size or date. Tap a thumbnail to preview an item. Long press or use the selector in the corner to select up to 500 items.
2. Tap **Duplicates** to look for exact copies. The scanner compares sizes and the first 64 KiB before computing SHA-256 over all readable bytes of matching candidates. You can stop the scan. Tap **Select all but one in each group** to mark the extra copies. Before submitting a request, the app rechecks the metadata of selected files and retained copies.
3. Tap **Clean up…** and review the list and total size. Choose **Move to trash** or **Delete permanently**, then confirm with Android. Trashed items occupy space until the trash is emptied.

## Apps

Search by label or package name. Apps are sorted by the combined size of their base and split APKs. Data and caches are excluded. The list refreshes automatically after an uninstall.

| Mode | Behavior |
| --- | --- |
| Standard | For user apps, Android asks for uninstall confirmation. The lock next to a system app opens its Android settings. |
| Root | Tap **Root** to request access through an existing `su` manager. Confirm each uninstall separately. For a system app, enter the exact package name. Leaving the **Apps** tab switches off root mode. |

**Removing a system component can prevent Android from working or booting.** Space Cleaner verifies package identity and version and sends an uninstall request to the [Android package manager](https://developer.android.com/tools/adb) for the current user. Device policies may block the request or extend it to linked profiles. The factory APK remains on the system partition. The list excludes APEX modules and Space Cleaner itself.

## Build

The mobile project uses Java 17 and native Android APIs. Open the directory containing this README in Android Studio or install JDK 17 and Android SDK Platform 36, set `ANDROID_HOME` and run the command in this directory.

```powershell
.\gradlew.bat :app:testDebugUnitTest :app:lintDebug :app:assembleDebug
```

On macOS or Linux, run `./gradlew :app:testDebugUnitTest :app:lintDebug :app:assembleDebug`. The output is `app/build/outputs/apk/debug/app-debug.apk`. [GitHub Actions](../.github/workflows/release.yml) verifies the signature and the debuggable flag before uploading the **build-Android-Debug** artifact. GitHub stores no permanent signing key.

For local testing with debugging disabled, run `:app:assemblePreview`. This variant uses the same local test key. Google Play distribution requires [release signing](https://developer.android.com/studio/publish/app-signing).

The app does not request internet access. `MANAGE_EXTERNAL_STORAGE` enables shared storage browsing. `QUERY_ALL_PACKAGES` supports listing apps without launcher icons. Before distributing via Google Play, review the [all-files access policy](https://developer.android.com/training/data-storage/manage-all-files#google-play-notice), [package visibility policy](https://support.google.com/googleplay/android-developer/answer/10158779) and media permission requirements.
