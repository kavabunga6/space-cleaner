<p align="center">
  <img src="ui/space.png" width="72" height="72" alt="">
</p>

<h1 align="center">Space Cleaner</h1>

<p align="center">Find large files and free up space on Windows, macOS, Linux and Android</p>

<p align="center"><a href="README.md" lang="ru">Русский</a> · <strong>English</strong></p>

<p align="center">
  <a href="#installation">Installation</a> ·
  <a href="#overview">Overview</a> ·
  <a href="#cleanup">Cleanup</a> ·
  <a href="#windows-tools">Windows tools</a> ·
  <a href="android/README.en.md">Android 11+</a> ·
  <a href="#build-from-source">Build from source</a> ·
  <a href="#development">Development</a>
</p>

Space Cleaner shows which folders take up the most space. Expand a folder in the tree or click a segment on the disk map to find large files and review them before deleting anything. Scanning and search run locally. The index stays in memory until you start a new scan or close the window.

The app currently has a **Russian interface**. This guide includes the Russian labels for key controls so you can find them on screen.

![Disk usage tree with an expanded folder, file sizes, and a radial disk map](docs/screenshots/analysis.png)

*All screenshots use sample data. The file sizes and scan times are illustrative.*

## Installation

Choose a file under **Releases → Assets**. The accompanying `SHA256SUMS.txt` lists checksums for all four downloads. Before publication you can get test builds from a successful run under **Actions → Build and release → Artifacts**.

| Platform | File | How to run |
| --- | --- | --- |
| Windows x64 | `SpaceCleaner-windows-x64.exe` | Run the executable. Microsoft Edge WebView2 Runtime is required. |
| macOS 13+, Apple Silicon and Intel | `SpaceCleaner-macos-universal.zip` | Extract the archive and move `Space Cleaner.app` to Applications. |
| Linux x86_64 | `SpaceCleaner-linux-x86_64.tar.gz` | Extract the archive and run `./space-cleaner`. The binary is built on Ubuntu 24.04 and requires GTK 3 and WebKitGTK 4.1. |
| [Android 11+](android/README.en.md) | `SpaceCleaner-android-debug.apk` | Open the APK on your device. This is a **Debug** build with debugging enabled. |

**First launch on macOS.** The app uses an ad hoc signature without Developer ID or Apple notarization. If macOS cannot verify the developer, try opening the app once. If you trust the source, go to **System Settings → Privacy & Security → Open Anyway** and confirm. Managed Macs may restrict this option. See [Apple’s instructions](https://support.apple.com/en-us/102445).

**On Android**, sort files by size, name or modification date. Long press a row to start selecting files, then tap other rows. Deleting files from the folder browser bypasses the trash after confirmation. See the [mobile guide](android/README.en.md) for screenshots and details.

> GitHub Actions signs Android Debug APKs with temporary test keys. Android blocks in-place updates when the signatures differ. Uninstalling the previous app to install another build resets app settings and saved permissions.

## Overview

By default, Space Cleaner scans the system drive on Windows and your home folder on macOS and Linux. You can turn off startup scans and animations in **Settings (Настройки)**.

| Task | How to do it |
| --- | --- |
| Find the largest folders | Select a drive or folder. The largest items appear first. |
| Explore a folder | Click the arrow to expand the folder in place. Click its name to open it. |
| Read the disk map | Each arc shows an item's share of the total. Each ring moving outward shows one more level of the folder tree. Click the center to go up one level. |
| Find a file | Press **Ctrl + F** or **⌘ + F** and type part of a name or path. Search covers the entire index. You can filter by file type, age, or size. |
| Rescan the current folder | Click **Refresh (Обновить)** or press **F5**, **Ctrl + R**, or **⌘ + R**. Space Cleaner rescans the current folder and its contents, then updates the totals for its parent folders. |
| Rescan another folder | Choose **… → Refresh folder (Обновить папку)** on that folder's row. Refreshing the scan root rescans everything under it. |

The tree shows logical file sizes and counts each hard link separately. Compression, reserved space, and access permissions can affect how the totals compare with disk usage reported by the operating system. The scanner may skip symbolic links, nested mounts, and inaccessible items.

## Cleanup

![Large files with their paths, sizes, and modification dates in the Cleanup view](docs/screenshots/cleanup.png)

- **Temporary files (Временные файлы)** include eligible cache and temporary files that have gone unchanged for more than seven days. Close the apps that use them before cleanup.
- **Large files (Крупные файлы)** are at least 100 MB each.
- **Old files (Старые файлы)** were last modified more than a year ago. The modification date does not tell you when the file was last opened.

Select up to 500 items and click **Clean up… (Очистить…)**. For a single item, right-click it or open its **…** menu. Select either a folder or individual files inside it.

| Mode | What happens |
| --- | --- |
| **Move to Recycle Bin / Trash (В Корзину)** | The entire folder moves to the Recycle Bin on Windows or Trash on macOS and Linux, including any contents the scan skipped. You usually reclaim space when you empty it. On Windows, Space Cleaner checks for an explicit Recycle Bin size limit on the drive. |
| **Delete permanently (Навсегда)** | Files bypass the Recycle Bin or Trash. Before deleting a folder, Space Cleaner checks its contents against the index. It skips folders with changes or items it could not verify. |

> [!WARNING]
> Permanent deletion cannot be undone. If a file becomes inaccessible during cleanup, some files may already have been deleted. If moving an item to the Recycle Bin or Trash fails, Space Cleaner never switches to permanent deletion automatically.

Space Cleaner protects system paths from cleanup. On Windows, cleanup is available on fixed local drives. On macOS and Linux, run the app as a regular user and select files you own. Cleanup is disabled when running as root.

## Windows tools

The Windows build includes two additional sections, **Programs (Программы)** and **Context menu (Контекстное меню)**.

### Installed programs

![Installed applications with search, sorting, and uninstall controls](docs/screenshots/programs.png)

Click an application's name to see its publisher, version, and uninstall method. The installer supplies the size estimate. Some uninstallers run without opening a separate window. For other applications, Space Cleaner opens Windows Settings.

The list refreshes automatically when Windows updates its program registrations and when you return to Space Cleaner. Your search, sort order, and scroll position stay in place. If a dialog is open, the list waits until you close it.

### File Explorer context menu

![File Explorer commands with status indicators and actions for selected entries](docs/screenshots/menu.png)

1. Open **Issues (Проблемы)** to find entries that point to missing programs. **Unverified (Не проверено)** means Space Cleaner could not determine the entry's status. Click the name to inspect its path and registry entry.
2. Select individual rows or use the checkbox in the header to select all eligible entries matching the current filter.
3. **Disable (Отключить)** hides a command. **Enable (Включить)** reverses a change made in Space Cleaner. Toggling a COM extension affects every menu that uses it for the current user.
4. **Remove (Удалить)** removes the listed File Explorer registrations. The application's files stay on disk. Space Cleaner saves a backup before removing any entries.
5. Choose **Removed → Restore (Удалённые → Вернуть)** to restore registry values and subkeys. Restoration stops if it encounters a conflicting registration. Restored keys inherit permissions from their parents.

Backups are stored in `%LOCALAPPDATA%\SpaceCleaner\MenuBackups`. Their checksums are stored under the `Software\SpaceCleaner\MenuBackups` registry key. Keep the backups if you plan to restore entries later.

Space Cleaner supports classic File Explorer commands and context menu handlers. Some Windows 11 extensions may be missing from the list. Essential system commands and restrictions set by other applications are protected. System-wide changes may require administrator privileges and a File Explorer restart. Some entries in a batch may succeed while others fail.

## Build from source

Install stable Rust with rustup and open a terminal in the project root. The executable includes the interface. You only need Node.js to run UI tests or generate screenshots.

### Windows x64

Install Visual Studio Build Tools with C++ support, the Windows SDK, and Microsoft Edge WebView2 Runtime.

```powershell
cargo build --release --locked
.\target\release\space-cleaner.exe
```

### Linux x86_64

You'll need GTK 3, WebKitGTK 4.1, and a graphical session. On Debian or Ubuntu, use the following commands to install the build dependencies, compile the app, and run it.

```sh
sudo apt install build-essential pkg-config libgtk-3-dev libwebkit2gtk-4.1-dev
cargo build --release --locked
./target/release/space-cleaner
```

### macOS 13 or later

Install the Xcode Command Line Tools and run the build script on a Mac.

```sh
bash scripts/build-macos.sh
```

The script builds `dist/SpaceCleaner-macos-universal.zip`, extracts the archive and verifies both architectures, executable permissions and the signature. macOS may request permission to scan protected folders.

### Android

Install JDK 17 and Android SDK Platform 36. The [Debug APK instructions](android/README.en.md#build) include commands for Windows, macOS and Linux.

## Releasing a version

The [GitHub Actions workflow](.github/workflows/release.yml) produces **Release** builds for Windows, Linux and macOS and a **Debug** APK for Android. It requires no permanent signing keys or repository secrets.

1. To test a build, choose **Actions → Build and release → Run workflow** on `main`. A successful run provides four artifacts and their checksums. Manual runs do not create releases.
2. Check the versions in [Cargo.toml](Cargo.toml) and [android/app/build.gradle](android/app/build.gradle). Increment `versionCode` for Android updates. The tag identifies the combined release and leaves the versions in the source files unchanged.
3. Push a tag in the form `vX.Y.Z` on the intended commit. For example, for version 1.2.3 run `git tag v1.2.3` followed by `git push origin v1.2.3`. After all checks pass, the workflow creates a **draft** containing the four assets and `SHA256SUMS.txt`.
4. Review the attachments and release notes under **Releases**, then click **Publish release**.

## Development

- The [scanner](src/scan.rs) walks directories in parallel. The [subtree refresh code](src/scan/refresh.rs) updates the index after changes.
- The [service](src/service.rs) connects the interface to Rust and checks that selected items are still current before acting on them.
- The [interface](ui) runs in the system WebView using Wry and Tao. The [Windows tools](src/system) are compiled only on Windows.
- The [mobile app](android) uses Java 17 and native Android APIs. Analysis runs on the device.

### Rust checks

```sh
cargo test --release --locked
cargo test --release million_names -- --ignored --nocapture
cargo clippy --all-targets --release -- -D warnings
```

The `million_names` benchmark measures in-memory search across one million synthetic names. File tests use temporary directories. On Windows, tests read available registrations and exercise changes in a separate temporary registry hive.

### UI tests and screenshots

Install Node.js and Microsoft Edge, then run the commands below. The Playwright scripts use sample data in place of system calls.

```sh
npm install --no-save --package-lock=false playwright
node tests/ui.cjs
node tests/screenshots.cjs
```

UI tests save screenshots in `test-results`. The separate README script generates four images in [docs/screenshots](docs/screenshots).
