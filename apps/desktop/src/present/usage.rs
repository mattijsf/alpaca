// SPDX-License-Identifier: GPL-3.0-or-later

//! What the process has cost so far, as each system counts it: for `--bench`.

/// The processor time and the memory of the process.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Usage {
    /// Seconds of processor time in the program's code.
    pub(crate) user: f64,
    /// Seconds of processor time in the system for it.
    pub(crate) system: f64,
    /// The memory it has now, in bytes, as the system's own monitor counts it.
    pub(crate) memory_bytes: u64,
    /// Seconds since the process started, where the system says when that was.
    pub(crate) age: Option<f64>,
}

/// What the process has cost so far.
#[cfg(target_os = "macos")]
pub(crate) fn usage() -> Usage {
    use std::time::{SystemTime, UNIX_EPOCH};

    let seconds = |time: libc::timeval| time.tv_sec as f64 + f64::from(time.tv_usec) / 1e6;
    // SAFETY: the structs are plain numbers, for which all zeros is a value, and each call
    // writes into the struct it is handed: one of the kind its flavor names, or no more
    // than the size it is given.
    let (spent, memory, info, got) = unsafe {
        let mut spent: libc::rusage = std::mem::zeroed();
        libc::getrusage(libc::RUSAGE_SELF, &raw mut spent);
        let mut memory: libc::rusage_info_v2 = std::mem::zeroed();
        libc::proc_pid_rusage(
            libc::getpid(),
            libc::RUSAGE_INFO_V2,
            (&raw mut memory).cast(),
        );
        let mut info: libc::proc_bsdinfo = std::mem::zeroed();
        let size = size_of::<libc::proc_bsdinfo>() as libc::c_int;
        let got = libc::proc_pidinfo(
            libc::getpid(),
            libc::PROC_PIDTBSDINFO,
            0,
            (&raw mut info).cast(),
            size,
        );
        (spent, memory.ri_phys_footprint, info, got == size)
    };
    let age = got.then(|| {
        let started = info.pbi_start_tvsec as f64 + info.pbi_start_tvusec as f64 / 1e6;
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        now.map_or(0.0, |now| now.as_secs_f64() - started)
    });
    Usage {
        user: seconds(spent.ru_utime),
        system: seconds(spent.ru_stime),
        memory_bytes: memory,
        age,
    }
}

/// What the process has cost so far.
#[cfg(windows)]
pub(crate) fn usage() -> Usage {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
    };
    use windows_sys::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    // a FILETIME counts tenths of a microsecond
    let seconds = |time: FILETIME| {
        ((u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)) as f64 / 1e7
    };
    let none = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user, mut now) = (none, none, none, none, none);
    // SAFETY: the structs are plain numbers, for which all zeros is a value; the handle is
    // the process itself and needs no closing; each call writes into the struct it is
    // handed, the last no more than the size it is told.
    let memory = unsafe {
        let mut memory: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        let process = GetCurrentProcess();
        GetProcessTimes(
            process,
            &raw mut created,
            &raw mut exited,
            &raw mut kernel,
            &raw mut user,
        );
        GetSystemTimeAsFileTime(&raw mut now);
        let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        K32GetProcessMemoryInfo(process, &raw mut memory, size);
        memory
    };
    Usage {
        user: seconds(user),
        system: seconds(kernel),
        memory_bytes: memory.WorkingSetSize as u64,
        age: Some(seconds(now) - seconds(created)),
    }
}

/// What the process has cost so far, from `/proc` where there is one.
#[cfg(not(any(windows, target_os = "macos")))]
pub(crate) fn usage() -> Usage {
    let read = |file: &str| std::fs::read_to_string(file).unwrap_or_default();
    let stat = read("/proc/self/stat");
    // the program's name, in brackets, can hold spaces: the numbers come after it
    let numbers: Vec<f64> = stat
        .rsplit_once(')')
        .map_or("", |(_, rest)| rest)
        .split_whitespace()
        .map(|word| word.parse().unwrap_or(0.0))
        .collect();
    let field = |n: usize| numbers.get(n).copied().unwrap_or(0.0);
    let status = read("/proc/self/status");
    let memory_kb = status
        .lines()
        .find_map(|line| line.strip_prefix("VmRSS:"))
        .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok());
    let up = read("/proc/uptime");
    let up: Option<f64> = up.split_whitespace().next().and_then(|s| s.parse().ok());
    Usage {
        // the 14th, 15th and 22nd numbers of the line, in ticks
        user: field(11) / TICKS,
        system: field(12) / TICKS,
        memory_bytes: memory_kb.unwrap_or(0) * 1024,
        age: up.map(|up| up - field(19) / TICKS),
    }
}

/// The ticks in a second that `/proc` counts in.
#[cfg(not(any(windows, target_os = "macos")))]
const TICKS: f64 = 100.0;
