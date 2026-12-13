//! Unix mount discovery. The scanner needs every mount boundary, even the
//! network, bind and virtual mounts that aren't offered as disks in the UI.
use serde_json::{json, Value};
use std::{collections::HashSet, ffi::CString, mem::MaybeUninit};

struct Mount {
    path: String,
    fs: String,
    visible: bool,
    #[cfg(target_os = "linux")]
    identity: String,
}

pub(crate) fn mount_points() -> HashSet<String> {
    mounts().into_iter().map(|m| m.path).collect()
}

#[cfg(target_os = "linux")]
fn mounts() -> Vec<Mount> {
    let Ok(data) = std::fs::read("/proc/self/mountinfo") else {
        return Vec::new();
    };
    data.split(|&byte| byte == b'\n')
        .filter_map(parse_mount)
        .collect()
}

#[cfg(target_os = "linux")]
fn parse_mount(line: &[u8]) -> Option<Mount> {
    // Field 5 is the mount point. Optional fields end at the "-" separator.
    // Parse bytes so that an unrelated non-UTF-8 source name doesn't hide it.
    let mut fields = line.split(|&byte| byte == b' ');
    let device = std::str::from_utf8(fields.nth(2)?).ok()?;
    let root = fields.next()?;
    let path = std::str::from_utf8(fields.next()?).ok()?;
    if !path.starts_with('/') {
        return None;
    }
    // Backslash last: the literal name "\040" is encoded as "\134040".
    let path = path
        .replace(r"\040", " ")
        .replace(r"\011", "\t")
        .replace(r"\012", "\n")
        .replace(r"\134", "\\");
    fields.find(|field| *field == b"-")?;
    let fs = std::str::from_utf8(fields.next()?).ok()?;
    let source = fields.next()?;
    let local = match fs {
        "ext2" | "ext3" | "ext4" | "xfs" | "btrfs" | "f2fs" | "bcachefs" | "jfs" | "nilfs2"
        | "reiserfs" | "zfs" | "vfat" | "msdos" | "exfat" | "ntfs" | "ntfs3" | "hfs"
        | "hfsplus" | "udf" | "iso9660" => true,
        "fuseblk" => source.starts_with(b"/dev/"),
        "overlay" | "overlayfs" | "aufs" | "rootfs" | "lxfs" | "tmpfs" | "ramfs" => path == "/",
        _ => false,
    };
    // A non-root subtree is usually a bind mount. Btrfs uses subvolume
    // roots such as /@ and /@home for ordinary system and home partitions.
    let visible = local && (path == "/" || root == b"/" || fs == "btrfs");
    Some(Mount {
        path,
        fs: fs.to_owned(),
        visible,
        identity: format!("{device}:{}", String::from_utf8_lossy(root)),
    })
}

#[cfg(target_os = "macos")]
fn mounts() -> Vec<Mount> {
    // getfsstat writes to caller-owned storage, unlike getmntinfo's shared
    // static buffer. MNT_NOWAIT avoids refreshing remote filesystems.
    let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT) };
    if count <= 0 {
        return Vec::new();
    }
    let mut capacity = count as usize + 8;
    loop {
        let mut records = Vec::<libc::statfs>::with_capacity(capacity);
        let Ok(bytes) = i32::try_from(capacity * std::mem::size_of::<libc::statfs>()) else {
            return Vec::new();
        };
        // SAFETY: the allocated buffer holds 'bytes' and getfsstat returns
        // the number of initialized records. Retry if the list has grown.
        let written = unsafe { libc::getfsstat(records.as_mut_ptr(), bytes, libc::MNT_NOWAIT) };
        if written < 0 {
            return Vec::new();
        }
        if written as usize >= capacity {
            capacity *= 2;
            continue;
        }
        unsafe { records.set_len(written as usize) };
        return records.iter().filter_map(parse_mount).collect();
    }
}

#[cfg(target_os = "macos")]
fn parse_mount(entry: &libc::statfs) -> Option<Mount> {
    fn decode(buf: &[libc::c_char]) -> Option<String> {
        let len = buf.iter().position(|&b| b == 0)?;
        String::from_utf8(buf[..len].iter().map(|&b| b as u8).collect()).ok()
    }
    let path = decode(&entry.f_mntonname)?;
    let fs = decode(&entry.f_fstypename)?;
    let flags = entry.f_flags as i32;
    // The writable APFS Data volume is usually marked DONTBROWSE.
    let visible = flags & libc::MNT_LOCAL != 0
        && (path == "/"
            || path == "/System/Volumes/Data"
            || (flags & libc::MNT_DONTBROWSE == 0 && path.starts_with("/Volumes/")));
    Some(Mount { path, fs, visible })
}

fn label(path: &str) -> &str {
    match path {
        "/" => tr!("Системный диск", "System drive"),
        #[cfg(target_os = "macos")]
        "/System/Volumes/Data" => tr!("Данные", "Data"),
        #[cfg(target_os = "linux")]
        "/home" => tr!("Домашние папки", "Home folders"),
        _ => path.rsplit('/').next().unwrap_or(path),
    }
}

#[allow(clippy::unnecessary_cast)] // fsblkcnt_t and unsigned long vary by target.
fn describe(mount: Mount) -> Option<Value> {
    let path = CString::new(mount.path.as_str()).ok()?;
    let mut info = MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: path is NUL terminated, statvfs writes a complete structure on success.
    if unsafe { libc::statvfs(path.as_ptr(), info.as_mut_ptr()) } != 0 {
        return None;
    }
    let info = unsafe { info.assume_init() };
    let unit = if info.f_frsize == 0 {
        info.f_bsize
    } else {
        info.f_frsize
    } as u64;
    let total = unit.saturating_mul(info.f_blocks as u64);
    if total == 0 {
        return None;
    }
    // Available blocks reflect the current user's access, not root's
    // reservation. Some kernels expose a negative count via this unsigned field.
    let free = if info.f_bavail > info.f_blocks {
        0
    } else {
        unit.saturating_mul(info.f_bavail as u64)
    };
    Some(json!({
        "path": mount.path,
        "label": label(&mount.path),
        "system": mount.path == "/",
        "fs": mount.fs.to_ascii_uppercase(),
        "total": total,
        "free": free,
    }))
}

pub fn drives() -> Vec<Value> {
    let mut list = mounts();
    // A stack can hide a local mount behind a remote one at the same path.
    // Do not call statvfs there just because the older entry was local.
    let hidden: HashSet<_> = list
        .iter()
        .filter(|m| !m.visible)
        .map(|m| m.path.clone())
        .collect();
    list.retain(|m| m.visible && !hidden.contains(&m.path));
    list.sort_by(|a, b| {
        a.path
            .len()
            .cmp(&b.path.len())
            .then_with(|| a.path.cmp(&b.path))
    });
    list.dedup_by(|a, b| a.path == b.path);
    let mut seen = HashSet::new();
    let mut drives = Vec::new();
    for m in list {
        #[cfg(target_os = "linux")]
        let key = m.identity.clone();
        #[cfg(target_os = "macos")]
        let key = m.path.clone();
        if !seen.contains(&key) {
            if let Some(disk) = describe(m) {
                seen.insert(key);
                drives.push(disk);
            }
        }
    }
    drives
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_disk_has_usable_capacity() {
        let boundaries = mount_points();
        assert!(boundaries.contains("/"));
        let mut paths = HashSet::new();
        let disks = drives();
        let root = disks.iter().find(|d| d["path"] == "/").unwrap();
        assert_eq!(root["system"], true);
        for disk in disks {
            let path = disk["path"].as_str().unwrap();
            assert!(boundaries.contains(path));
            assert!(paths.insert(path.to_owned()));
            assert!(path.starts_with('/') && (path == "/" || !path.ends_with('/')));
            assert_eq!(disk["system"], path == "/");
            let total = disk["total"].as_u64().unwrap();
            assert!(total > 0 && disk["free"].as_u64().unwrap() <= total);
        }
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn apfs_data_is_visible_even_when_hidden_from_finder() {
        // SAFETY: Darwin's statfs consists of integer fields and arrays.
        let mut record = unsafe { std::mem::zeroed::<libc::statfs>() };
        for (byte, field) in b"/System/Volumes/Data".iter().zip(&mut record.f_mntonname) {
            *field = *byte as libc::c_char;
        }
        record.f_flags = (libc::MNT_LOCAL | libc::MNT_DONTBROWSE) as u32;
        assert!(parse_mount(&record).unwrap().visible);
        record.f_flags = 0;
        assert!(!parse_mount(&record).unwrap().visible);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn mountinfo_preserves_subvolumes_and_decodes_names_once() {
        let m = parse_mount(br"44 1 8:2 /@home /home rw shared:2 - btrfs /dev/sda2 rw").unwrap();
        assert!(m.visible);
        assert_eq!(m.path, "/home");
        let m = parse_mount(br"52 1 8:4 / /media/A\040B\134040 rw - ext4 /dev/sda4 rw").unwrap();
        assert!(m.visible);
        assert_eq!(m.path, r"/media/A B\040");
        assert!(parse_mount(b"malformed").is_none());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn hidden_mounts_still_provide_scan_boundaries() {
        for row in [
            "33 1 8:2 /var/www /bind rw - ext4 /dev/sda2 rw",
            "44 1 0:4 / /proc rw - proc proc rw",
            "45 1 0:5 / /share rw - nfs4 example:/share rw",
            "46 1 0:6 / /remote rw - fuse.sshfs example:/ rw",
        ] {
            assert!(!parse_mount(row.as_bytes()).unwrap().visible);
        }
    }
}
