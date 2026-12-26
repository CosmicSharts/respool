//! What differs between a Mac, Windows and Linux: folders, free space, staying awake, showing a file.

use std::path::{Path, PathBuf};
#[cfg(target_os = "linux")]
use std::process::Child;
use std::process::{Command, Stdio};

/// Where the list of tapes and what was found out about them is kept.
pub fn home() -> PathBuf {
    if let Some(p) = std::env::var_os("RESTORER_HOME") {
        return p.into();
    }
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else if cfg!(windows) {
        env("APPDATA")
    } else {
        env("XDG_CONFIG_HOME").or_else(|| env("HOME").map(|h| h.join(".config")))
    };
    base.unwrap_or_else(std::env::temp_dir).join("Respool")
}

/// Never leaves half a file behind.
pub fn write_safely(p: &Path, b: &[u8]) {
    if let Some(d) = p.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let t = p.with_extension("new");
    if std::fs::write(&t, b).is_ok() {
        let _ = std::fs::rename(&t, p);
    }
}

/// Whether films can be put into this folder: a DVD or somebody else's disk may not let us.
pub fn can_write(d: &Path) -> bool {
    let p = d.join(format!(".restorer-{}", std::process::id()));
    let ok = std::fs::OpenOptions::new().write(true).create_new(true).open(&p).is_ok();
    if ok {
        let _ = std::fs::remove_file(&p);
    }
    ok
}

/// Where a person keeps films.
pub fn films() -> PathBuf {
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let d = home.join(if cfg!(target_os = "macos") { "Movies" } else { "Videos" });
    if d.is_dir() { d } else { home }
}

/// Free bytes on the disk that holds this folder.
pub fn free_space(p: &Path) -> Option<u64> {
    let mut d = p;
    while !d.exists() {
        d = d.parent()?;
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        let c = std::ffi::CString::new(d.as_os_str().as_bytes()).ok()?;
        let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
        if unsafe { libc::statvfs(c.as_ptr(), &mut s) } != 0 {
            return None;
        }
        #[allow(clippy::unnecessary_cast)]
        Some(s.f_bavail as u64 * s.f_frsize as u64)
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        let w: Vec<u16> = d.as_os_str().encode_wide().chain([0]).collect();
        let mut free = 0u64;
        let ok = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(w.as_ptr(), &mut free, std::ptr::null_mut(), std::ptr::null_mut()) };
        (ok != 0).then_some(free)
    }
}

/// Keeps the computer from falling asleep for as long as this is held, and a Mac from slowing this program down while
/// its window is covered.
pub struct Awake {
    #[cfg(target_os = "macos")]
    activity: objc2::rc::Retained<objc2::runtime::ProtocolObject<dyn objc2::runtime::NSObjectProtocol>>,
    #[cfg(target_os = "linux")]
    helper: Option<Child>,
}

impl Awake {
    pub fn new() -> Self {
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Power::{ES_CONTINUOUS, ES_SYSTEM_REQUIRED, SetThreadExecutionState};
            SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED);
        }
        Self {
            #[cfg(target_os = "macos")]
            activity: {
                use objc2_foundation::{NSActivityOptions, NSProcessInfo, NSString};
                NSProcessInfo::processInfo().beginActivityWithOptions_reason(NSActivityOptions::UserInitiated, &NSString::from_str("Restoring tapes"))
            },
            #[cfg(target_os = "linux")]
            helper: Command::new("systemd-inhibit").args(["--what=idle:sleep", "--why=Restoring tapes", "sleep", "infinity"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok(),
        }
    }
}

impl Default for Awake {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        #[cfg(target_os = "macos")]
        // SAFETY: this is what `beginActivityWithOptions` gave back.
        unsafe {
            objc2_foundation::NSProcessInfo::processInfo().endActivity(&self.activity);
        }
        #[cfg(target_os = "linux")]
        if let Some(mut c) = self.helper.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        #[cfg(windows)]
        unsafe {
            use windows_sys::Win32::System::Power::{ES_CONTINUOUS, SetThreadExecutionState};
            SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
}

fn start(c: &mut Command) {
    // Tests must never open anything on the screen.
    if std::env::var_os("RESTORER_QUIET").is_some() {
        return;
    }
    let _ = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

/// Shows the file in its folder.
#[cfg(windows)]
pub fn reveal(p: &Path) {
    use std::os::windows::process::CommandExt;
    // Explorer wants the quotes around the name only, not around everything it is told.
    start(Command::new("explorer").raw_arg(format!("/select,\"{}\"", p.display())));
}

/// Shows the file in its folder.
#[cfg(not(windows))]
pub fn reveal(p: &Path) {
    if cfg!(target_os = "macos") {
        start(Command::new("/usr/bin/open").arg("-R").arg(p));
    } else if let Some(d) = p.parent() {
        start(Command::new("xdg-open").arg(d));
    }
}

/// Plays the file with whatever the person uses for films.
pub fn open(p: &Path) {
    if cfg!(target_os = "macos") {
        start(Command::new("/usr/bin/open").arg(p));
    } else if cfg!(windows) {
        start(Command::new("explorer").arg(p));
    } else {
        start(Command::new("xdg-open").arg(p));
    }
}
