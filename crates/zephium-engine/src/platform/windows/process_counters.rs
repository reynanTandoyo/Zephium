//! Fork (T-837): per-process processor time, memory and GPU use for the
//! Resources tool. Everything here runs only when a sample is asked for.
//! The processor time and memory come from the process itself; GPU use and
//! GPU memory come from the performance counters Task Manager reads
//! (`GPU Engine` and `GPU Process Memory`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::time::Instant;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{CloseHandle, FILETIME};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Performance::{
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW, PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY,
    PDH_MORE_DATA,
};
use windows::Win32::System::ProcessStatus::{
    GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
};

use crate::process_use::{cpu_percent, gpu_by_pid, gpu_memory_by_pid, CounterSample, PidUse};

/// More processes than this are never followed.
const PROCESS_LIMIT: usize = 1_024;
/// PDH returns one row per process and engine; a machine with many
/// processes still stays far below this bound.
const GPU_ROW_LIMIT: u32 = 65_536;
const PDH_SUCCESS: u32 = 0;

/// `root` and every process descended from it, root first, at most
/// `PROCESS_LIMIT` of them. Empty when the process list cannot be read.
pub fn process_tree(root: u32) -> Vec<u32> {
    // SAFETY: a process snapshot; the handle is closed on every path below.
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return Vec::new();
    };
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    // SAFETY: the entry carries its size and the snapshot is live.
    let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
    while more {
        if entry.th32ProcessID != entry.th32ParentProcessID {
            children
                .entry(entry.th32ParentProcessID)
                .or_default()
                .push(entry.th32ProcessID);
        }
        // SAFETY: as above.
        more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
    }
    // SAFETY: the snapshot handle was returned above and is closed once.
    let _ = unsafe { CloseHandle(snapshot) };
    breadth_first(root, &children)
}

/// The walk of `process_tree`, apart from the system calls so a pid
/// that is its own ancestor cannot loop it.
fn breadth_first(root: u32, children: &HashMap<u32, Vec<u32>>) -> Vec<u32> {
    let mut order = vec![root];
    let mut seen = HashSet::from([root]);
    let mut queue = VecDeque::from([root]);
    while let Some(pid) = queue.pop_front() {
        for &child in children.get(&pid).into_iter().flatten() {
            if order.len() >= PROCESS_LIMIT {
                return order;
            }
            if seen.insert(child) {
                order.push(child);
                queue.push_back(child);
            }
        }
    }
    order
}

/// Reads counters for chosen processes. Keeps the last processor times so
/// the next sample can say how much each process used in between, and one
/// performance-counter query for the GPU.
pub struct ProcessCounters {
    cpu: HashMap<u32, u64>,
    at: Option<Instant>,
    gpu: Option<GpuQuery>,
    gpu_primed: bool,
}

impl Default for ProcessCounters {
    fn default() -> Self {
        Self::new()
    }
}

impl ProcessCounters {
    pub fn new() -> Self {
        Self {
            cpu: HashMap::new(),
            at: None,
            gpu: GpuQuery::open(),
            gpu_primed: false,
        }
    }

    /// One reading of `pids`. CPU and GPU use are `None` for the first one:
    /// both need two readings to say anything.
    pub fn sample(&mut self, pids: &[u32]) -> CounterSample {
        let now = Instant::now();
        let elapsed = self.at.map(|at| now.duration_since(at));
        let logical = std::thread::available_parallelism().map_or(0, usize::from);
        let gpu = self.read_gpu();
        let mut per_pid = HashMap::new();
        let mut times = HashMap::new();
        for &pid in pids {
            let Some((time, memory)) = read_process(pid) else {
                continue;
            };
            times.insert(pid, time);
            let cpu = match (elapsed, self.cpu.get(&pid)) {
                (Some(elapsed), Some(&before)) => cpu_percent(before, time, elapsed, logical),
                _ => None,
            };
            let (gpu_percent, gpu_memory_bytes) = match &gpu {
                Some((percent, memory)) => (
                    Some(percent.get(&pid).copied().unwrap_or(0.0)),
                    Some(memory.get(&pid).copied().unwrap_or(0)),
                ),
                None => (None, None),
            };
            per_pid.insert(
                pid,
                PidUse {
                    cpu_percent: cpu,
                    memory_bytes: memory,
                    gpu_percent,
                    gpu_memory_bytes,
                },
            );
        }
        // Processes that are gone are forgotten, and their ids may be reused.
        self.cpu = times;
        self.at = Some(now);
        CounterSample {
            per_pid,
            gpu_available: self.gpu.is_some(),
        }
    }

    /// GPU rows once the query has two collections to compare.
    fn read_gpu(&mut self) -> Option<(HashMap<u32, f32>, HashMap<u32, u64>)> {
        let query = self.gpu.as_mut()?;
        if !query.collect() {
            return None;
        }
        if !std::mem::replace(&mut self.gpu_primed, true) {
            return None;
        }
        let percent = query.rows(query.engines)?;
        let memory = query.rows(query.memory)?;
        Some((gpu_by_pid(&percent), gpu_memory_by_pid(&memory)))
    }
}

/// Kernel + user time in 100 ns units, and the private working set.
fn read_process(pid: u32) -> Option<(u64, u64)> {
    // SAFETY: limited query rights only, no memory reads; the handle is
    // closed on every path.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut created, mut exited, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        let times = GetProcessTimes(process, &mut created, &mut exited, &mut kernel, &mut user);
        let mut counters = PROCESS_MEMORY_COUNTERS_EX2 {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
            ..Default::default()
        };
        let memory = GetProcessMemoryInfo(
            process,
            (&mut counters as *mut PROCESS_MEMORY_COUNTERS_EX2).cast::<PROCESS_MEMORY_COUNTERS>(),
            counters.cb,
        );
        let _ = CloseHandle(process);
        times.ok()?;
        memory.ok()?;
        let time = filetime(kernel).saturating_add(filetime(user));
        Some((time, counters.PrivateWorkingSetSize as u64))
    }
}

fn filetime(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

/// The two wildcard counters Task Manager reads for the GPU, in one query.
struct GpuQuery {
    query: PDH_HQUERY,
    engines: PDH_HCOUNTER,
    memory: PDH_HCOUNTER,
}

// SAFETY: a PDH query and its counters are opaque handles that PDH lets any
// thread use, one at a time. The sampler lives behind a mutex in the caller, so
// no two threads use it together, and it is closed once on drop.
unsafe impl Send for GpuQuery {}

impl GpuQuery {
    /// `None` when this system has no such counters or PDH refuses them.
    fn open() -> Option<Self> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: a null data source is the live system; the out value is
        // initialized.
        if unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut query) } != PDH_SUCCESS {
            return None;
        }
        // The query is closed by Drop of `opened` from here on, on every path.
        let mut opened = Self {
            query,
            engines: PDH_HCOUNTER::default(),
            memory: PDH_HCOUNTER::default(),
        };
        // SAFETY: the query is live and the paths are NUL-terminated.
        let added = unsafe {
            PdhAddEnglishCounterW(
                opened.query,
                w!("\\GPU Engine(*)\\Utilization Percentage"),
                0,
                &mut opened.engines,
            ) == PDH_SUCCESS
                && PdhAddEnglishCounterW(
                    opened.query,
                    w!("\\GPU Process Memory(*)\\Dedicated Usage"),
                    0,
                    &mut opened.memory,
                ) == PDH_SUCCESS
        };
        added.then_some(opened)
    }

    fn collect(&mut self) -> bool {
        // SAFETY: the query is live and owned by this value.
        unsafe { PdhCollectQueryData(self.query) == PDH_SUCCESS }
    }

    /// Every instance of `counter` with its value, bounded.
    fn rows(&self, counter: PDH_HCOUNTER) -> Option<Vec<(String, f64)>> {
        let (mut size, mut count) = (0_u32, 0_u32);
        // SAFETY: a size query with no buffer; both out values are initialized.
        let status = unsafe {
            PdhGetFormattedCounterArrayW(counter, PDH_FMT_DOUBLE, &mut size, &mut count, None)
        };
        if status != PDH_MORE_DATA || count == 0 {
            // No instance is also a valid answer; an error is not.
            return (status == PDH_SUCCESS || status == PDH_MORE_DATA).then(Vec::new);
        }
        // The buffer holds the item array and the names after it. Allocate as
        // u64 words so the items are aligned.
        let words = (size as usize).div_ceil(8);
        let mut buffer = vec![0_u64; words.max(1)];
        let items = buffer.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
        // SAFETY: the buffer is at least `size` bytes and aligned for the
        // items; PDH fills `count` items and names inside it.
        let status = unsafe {
            PdhGetFormattedCounterArrayW(
                counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                Some(items),
            )
        };
        if status != PDH_SUCCESS {
            return None;
        }
        let mut rows = Vec::new();
        for index in 0..count.min(GPU_ROW_LIMIT) as usize {
            // SAFETY: `index` is below the count PDH wrote into the buffer.
            let item = unsafe { &*items.add(index) };
            if item.FmtValue.CStatus != PDH_SUCCESS {
                continue;
            }
            // SAFETY: a NUL-terminated name inside the buffer, which outlives
            // this read; the value is a double as requested.
            let (name, value) = unsafe {
                (
                    item.szName.to_string().ok(),
                    item.FmtValue.Anonymous.doubleValue,
                )
            };
            if let Some(name) = name {
                rows.push((name, value));
            }
        }
        Some(rows)
    }
}

impl Drop for GpuQuery {
    fn drop(&mut self) {
        // SAFETY: the query was opened by `open` and is closed once.
        let _ = unsafe { PdhCloseQuery(self.query) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_walk_visits_descendants_once_and_survives_cycles() {
        let children = HashMap::from([(1, vec![2, 3]), (2, vec![4, 1]), (4, vec![2])]);
        assert_eq!(breadth_first(1, &children), vec![1, 2, 3, 4]);
        assert_eq!(breadth_first(9, &children), vec![9]);
    }

    #[test]
    fn the_walk_is_bounded() {
        let children = HashMap::from([(0, (1..5_000).collect::<Vec<u32>>())]);
        assert_eq!(breadth_first(0, &children).len(), PROCESS_LIMIT);
    }

    #[test]
    fn this_process_is_its_own_tree_root_and_reads_its_counters() {
        let me = std::process::id();
        let tree = process_tree(me);
        assert_eq!(tree.first(), Some(&me));
        let mut counters = ProcessCounters::new();
        let first = counters.sample(&tree);
        let own = first.per_pid.get(&me).expect("own process is readable");
        assert!(own.memory_bytes > 0);
        assert_eq!(
            own.cpu_percent, None,
            "the first reading has nothing to compare"
        );
        let second = counters.sample(&tree);
        assert!(second.per_pid[&me].cpu_percent.is_some());
    }
}
