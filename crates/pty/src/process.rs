use std::path::PathBuf;

/// The short name of process `pid`, as `ps -o comm` shows it.
pub fn name(pid: u32) -> Option<String> {
    platform::name(pid).filter(|name| !name.is_empty())
}

/// The processes in process group `group`, sorted.
pub fn group_members(group: u32) -> Vec<u32> {
    let mut members = platform::group_members(group);
    members.sort_unstable();
    members
}

pub fn working_directory(pid: u32) -> Option<PathBuf> {
    platform::working_directory(pid).filter(|path| !path.as_os_str().is_empty())
}

#[cfg(target_os = "macos")]
#[expect(unsafe_code, reason = "libproc has no safe binding")]
mod platform {
    use std::ffi::{CStr, OsStr};
    use std::mem::MaybeUninit;
    use std::os::unix::ffi::OsStrExt;
    use std::path::PathBuf;

    const PROC_PGRP_ONLY: u32 = 2;

    pub(super) fn name(pid: u32) -> Option<String> {
        let mut buffer = [0u8; 64];
        // SAFETY: the buffer is valid for the length passed.
        let length = unsafe { libc::proc_name(pid as i32, buffer.as_mut_ptr().cast(), buffer.len() as u32) };
        (length > 0).then(|| String::from_utf8_lossy(&buffer[..length as usize]).into_owned())
    }

    pub(super) fn group_members(group: u32) -> Vec<u32> {
        // SAFETY: a null buffer asks for the size only.
        let bytes = unsafe { libc::proc_listpids(PROC_PGRP_ONLY, group, std::ptr::null_mut(), 0) };
        if bytes <= 0 {
            return Vec::new();
        }
        let mut pids = vec![0i32; bytes as usize / size_of::<i32>() + 16];
        let size = (pids.len() * size_of::<i32>()) as i32;
        // SAFETY: the buffer is valid for `size` bytes.
        let read = unsafe { libc::proc_listpids(PROC_PGRP_ONLY, group, pids.as_mut_ptr().cast(), size) };
        pids.truncate(read.max(0) as usize / size_of::<i32>());
        pids.into_iter().filter(|&pid| pid > 0).map(|pid| pid as u32).collect()
    }

    pub(super) fn working_directory(pid: u32) -> Option<PathBuf> {
        let mut info = MaybeUninit::<libc::proc_vnodepathinfo>::zeroed();
        let size = size_of::<libc::proc_vnodepathinfo>() as i32;
        // SAFETY: the buffer is valid for `size` bytes.
        let read =
            unsafe { libc::proc_pidinfo(pid as i32, libc::PROC_PIDVNODEPATHINFO, 0, info.as_mut_ptr().cast(), size) };
        if read != size {
            return None;
        }
        // SAFETY: the kernel filled the whole structure.
        let info = unsafe { info.assume_init() };
        let path: Vec<u8> = info.pvi_cdir.vip_path.as_flattened().iter().map(|&c| c as u8).collect();
        let path = CStr::from_bytes_until_nul(&path).ok()?;
        Some(PathBuf::from(OsStr::from_bytes(path.to_bytes())))
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::path::PathBuf;

    pub(super) fn name(pid: u32) -> Option<String> {
        std::fs::read_to_string(format!("/proc/{pid}/comm")).ok().map(|name| name.trim().to_owned())
    }

    pub(super) fn group_members(group: u32) -> Vec<u32> {
        let Ok(entries) = std::fs::read_dir("/proc") else { return Vec::new() };
        entries
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.parse::<u32>().ok())
            .filter(|&pid| {
                rustix::process::Pid::from_raw(pid as i32)
                    .and_then(|pid| rustix::process::getpgid(Some(pid)).ok())
                    .is_some_and(|pgid| pgid.as_raw_nonzero().get() as u32 == group)
            })
            .collect()
    }

    pub(super) fn working_directory(pid: u32) -> Option<PathBuf> {
        std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
    }
}
