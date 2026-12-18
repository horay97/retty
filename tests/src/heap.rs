//! Heap accounting for leak checks: a counting global allocator and, on
//! macOS, the process's whole malloc heap and physical footprint.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};

/// The system allocator, counting what is live. Install it with
/// `#[global_allocator] static HEAP: Counting = Counting;`.
#[derive(Debug)]
pub struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static BLOCKS: AtomicUsize = AtomicUsize::new(0);
static ALLOCATIONS: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            added(layout.size());
        }
        ptr
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            added(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) };
        LIVE.fetch_sub(layout.size(), Relaxed);
        BLOCKS.fetch_sub(1, Relaxed);
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let new = unsafe { System.realloc(ptr, layout, size) };
        if !new.is_null() {
            LIVE.fetch_add(size, Relaxed);
            LIVE.fetch_sub(layout.size(), Relaxed);
            ALLOCATIONS.fetch_add(1, Relaxed);
        }
        new
    }
}

fn added(size: usize) {
    LIVE.fetch_add(size, Relaxed);
    BLOCKS.fetch_add(1, Relaxed);
    ALLOCATIONS.fetch_add(1, Relaxed);
}

/// What the Rust heap holds, in bytes and blocks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Live {
    pub bytes: usize,
    pub blocks: usize,
}

pub fn live() -> Live {
    Live { bytes: LIVE.load(Relaxed), blocks: BLOCKS.load(Relaxed) }
}

/// Allocations made so far, reallocations included.
pub fn allocations() -> u64 {
    ALLOCATIONS.load(Relaxed)
}

/// The bytes every malloc zone of the process holds: Rust's heap and the
/// system frameworks' alike.
#[cfg(target_os = "macos")]
pub fn malloc_in_use() -> usize {
    let mut stats =
        libc::malloc_statistics_t { blocks_in_use: 0, size_in_use: 0, max_size_in_use: 0, size_allocated: 0 };
    // SAFETY: a null zone sums every zone into the struct it is given.
    unsafe { libc::malloc_zone_statistics(std::ptr::null_mut(), &raw mut stats) };
    stats.size_in_use
}

/// Returns the free pages malloc keeps to the system, as it does under
/// memory pressure, so the footprint shows what is in use.
#[cfg(target_os = "macos")]
pub fn release_free_pages() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut libc::malloc_zone_t, goal: usize) -> usize;
    }
    // SAFETY: a null zone and goal relieve every zone as far as it can.
    unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
}

/// The process's physical footprint, as Activity Monitor's Memory column
/// shows it: GPU and IOSurface memory included.
#[cfg(target_os = "macos")]
pub fn footprint() -> u64 {
    let mut info = std::mem::MaybeUninit::<libc::rusage_info_v2>::zeroed();
    // SAFETY: the flavor matches the struct it fills.
    let result =
        unsafe { libc::proc_pid_rusage(std::process::id() as i32, libc::RUSAGE_INFO_V2, info.as_mut_ptr().cast()) };
    assert_eq!(result, 0, "proc_pid_rusage failed");
    // SAFETY: filled above.
    unsafe { info.assume_init() }.ri_phys_footprint
}

/// The threads the process runs.
#[cfg(target_os = "macos")]
pub fn threads() -> usize {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::zeroed();
    let size = size_of::<libc::proc_taskinfo>() as i32;
    // SAFETY: the flavor matches the struct it fills, of `size` bytes.
    let filled = unsafe {
        libc::proc_pidinfo(std::process::id() as i32, libc::PROC_PIDTASKINFO, 0, info.as_mut_ptr().cast(), size)
    };
    assert_eq!(filled, size, "proc_pidinfo failed");
    // SAFETY: filled above.
    unsafe { info.assume_init() }.pti_threadnum as usize
}

#[cfg(target_os = "linux")]
pub fn threads() -> usize {
    std::fs::read_dir("/proc/self/task").expect("/proc/self/task").count()
}
