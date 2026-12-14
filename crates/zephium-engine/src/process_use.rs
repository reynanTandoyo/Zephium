//! Fork (T-837): how much of the computer Zephium's processes use.
//!
//! Plain types and the pure arithmetic live here so they are tested on every
//! host. The Windows sampler that reads the counters sits in
//! `platform/windows/process_counters.rs` and is re-exported below. Nothing is
//! measured unless a caller asks for a sample.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use zephium_core::ids::ItemId;

/// What one process uses right now. `None` means the counter was not read
/// (the first CPU sample has nothing to compare with, GPU counters may be
/// missing), never "zero".
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct PidUse {
    /// Share of the whole machine's processor time, like Task Manager.
    pub cpu_percent: Option<f32>,
    /// Private working set, the "Memory" column of Task Manager.
    pub memory_bytes: u64,
    /// Busiest GPU engine of the process, as a share of that engine.
    pub gpu_percent: Option<f32>,
    pub gpu_memory_bytes: Option<u64>,
}

/// One reading of every asked process.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CounterSample {
    pub per_pid: HashMap<u32, PidUse>,
    /// Whether the GPU counters could be opened on this system.
    pub gpu_available: bool,
}

/// The process id and engine type named by a GPU counter instance, for
/// example `pid_1234_luid_0x00000000_0x0000abcd_phys_0_eng_0_engtype_3D`.
/// Memory instances carry no engine type, which comes back as an empty
/// string. The engine type is lower-cased so Windows' spelling does not
/// matter.
pub fn parse_gpu_instance(name: &str) -> Option<(u32, String)> {
    let rest = name.strip_prefix("pid_")?;
    let digits = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    if digits == 0 || digits > 10 {
        return None;
    }
    let pid = rest[..digits].parse::<u32>().ok()?;
    let engine = rest
        .find("_engtype_")
        .map(|at| rest[at + "_engtype_".len()..].to_ascii_lowercase())
        .unwrap_or_default();
    Some((pid, engine))
}

/// Processor share of the whole machine over `elapsed`, from two readings of
/// a process's kernel + user time in 100 ns units. Clamped to 0..=100. `None`
/// when no time passed, when the counter went back (a reused process id) or
/// when the machine has no processors to divide by.
pub fn cpu_percent(
    previous_100ns: u64,
    now_100ns: u64,
    elapsed: Duration,
    logical_cpus: usize,
) -> Option<f32> {
    if elapsed.is_zero() || logical_cpus == 0 || now_100ns < previous_100ns {
        return None;
    }
    let busy = (now_100ns - previous_100ns) as f64 * 100e-9;
    let share = busy / (elapsed.as_secs_f64() * logical_cpus as f64) * 100.0;
    Some(share.clamp(0.0, 100.0) as f32)
}

/// GPU use per process from `GPU Engine` utilization rows: the rows of one
/// process and engine type are summed (a process has several engines of the
/// same type), then the busiest engine type counts, clamped to 0..=100.
/// Unreadable names and non-finite or negative values are skipped.
pub fn gpu_by_pid(rows: &[(String, f64)]) -> HashMap<u32, f32> {
    let mut sums: HashMap<(u32, String), f64> = HashMap::new();
    for (name, value) in rows {
        let Some((pid, engine)) = parse_gpu_instance(name) else {
            continue;
        };
        if !value.is_finite() || *value < 0.0 {
            continue;
        }
        *sums.entry((pid, engine)).or_default() += value;
    }
    let mut busiest: HashMap<u32, f64> = HashMap::new();
    for ((pid, _), sum) in sums {
        let best = busiest.entry(pid).or_default();
        *best = best.max(sum);
    }
    busiest
        .into_iter()
        .map(|(pid, value)| (pid, value.clamp(0.0, 100.0) as f32))
        .collect()
}

/// Dedicated GPU memory per process from `GPU Process Memory` rows, summed
/// over adapters. Unreadable names and non-finite or negative values are
/// skipped.
pub fn gpu_memory_by_pid(rows: &[(String, f64)]) -> HashMap<u32, u64> {
    let mut memory: HashMap<u32, u64> = HashMap::new();
    for (name, value) in rows {
        let Some((pid, _)) = parse_gpu_instance(name) else {
            continue;
        };
        if !value.is_finite() || *value < 0.0 {
            continue;
        }
        let bytes = memory.entry(pid).or_default();
        *bytes = bytes.saturating_add(*value as u64);
    }
    memory
}

/// What a WebView2 process does for the pages of one profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProcessRole {
    Browser,
    Renderer,
    Gpu,
    Utility,
    Other,
}

/// A tab a renderer hosts a frame of.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnedPage {
    pub tab: ItemId,
    pub title: String,
}

/// One process of a page environment, with the tabs it hosts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProcessOwner {
    pub pid: u32,
    pub role: ProcessRole,
    pub pages: Vec<OwnedPage>,
}

const OWNER_LIMIT: usize = 1_024;
const PAGES_PER_OWNER_LIMIT: usize = 256;
const TITLE_LIMIT: usize = 200;

/// The listed processes (id, role, main frames they host) with the main
/// frames turned into tabs. A process listed twice counts once; frames that
/// belong to no known tab are dropped, and a tab appears once per process.
/// At most 1024 owners and 256 pages each; titles are cut to 200 characters.
pub fn owners_from(
    listed: Vec<(u32, ProcessRole, Vec<u32>)>,
    pages: &HashMap<u32, (ItemId, String)>,
) -> Vec<ProcessOwner> {
    let mut seen = HashSet::new();
    let mut owners = Vec::new();
    for (pid, role, frames) in listed {
        if owners.len() >= OWNER_LIMIT {
            break;
        }
        if !seen.insert(pid) {
            continue;
        }
        let mut hosted: Vec<OwnedPage> = Vec::new();
        for frame in frames {
            let Some((tab, title)) = pages.get(&frame) else {
                continue;
            };
            if hosted.len() >= PAGES_PER_OWNER_LIMIT {
                break;
            }
            if hosted.iter().any(|page| page.tab == *tab) {
                continue;
            }
            hosted.push(OwnedPage {
                tab: *tab,
                title: title.chars().take(TITLE_LIMIT).collect(),
            });
        }
        owners.push(ProcessOwner {
            pid,
            role,
            pages: hosted,
        });
    }
    owners
}

#[cfg(target_os = "windows")]
pub use crate::platform::imp::{process_tree, ProcessCounters};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instances_name_their_process_and_engine() {
        assert_eq!(
            parse_gpu_instance("pid_1234_luid_0x00000000_0x0000abcd_phys_0_eng_0_engtype_3D"),
            Some((1234, "3d".to_string()))
        );
        assert_eq!(
            parse_gpu_instance("pid_7_luid_0x0_0x1_phys_0_eng_2_engtype_VideoDecode"),
            Some((7, "videodecode".to_string()))
        );
        assert_eq!(
            parse_gpu_instance("pid_42_luid_0x00000000_0x000129d9_phys_0"),
            Some((42, String::new()))
        );
        for bad in [
            "",
            "pid_",
            "pid__luid",
            "pid_x_luid",
            "process_1",
            "pid_99999999999_luid",
        ] {
            assert_eq!(parse_gpu_instance(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn cpu_is_a_share_of_the_whole_machine() {
        // One second of processor time over one second on 4 cpus is 25 %.
        let one_second = 10_000_000;
        let share = cpu_percent(0, one_second, Duration::from_secs(1), 4).unwrap();
        assert!((share - 25.0).abs() < 0.01, "{share}");
        // Never above 100, never below 0.
        assert_eq!(
            cpu_percent(0, 100 * one_second, Duration::from_secs(1), 1),
            Some(100.0)
        );
        assert_eq!(cpu_percent(5, 5, Duration::from_secs(1), 4), Some(0.0));
    }

    #[test]
    fn cpu_refuses_what_cannot_be_compared() {
        assert_eq!(cpu_percent(0, 10, Duration::ZERO, 4), None);
        assert_eq!(cpu_percent(10, 5, Duration::from_secs(1), 4), None);
        assert_eq!(cpu_percent(0, 10, Duration::from_secs(1), 0), None);
    }

    fn rows(items: &[(&str, f64)]) -> Vec<(String, f64)> {
        items.iter().map(|(n, v)| (n.to_string(), *v)).collect()
    }

    #[test]
    fn gpu_sums_an_engine_type_and_keeps_the_busiest() {
        let found = gpu_by_pid(&rows(&[
            ("pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 10.0),
            ("pid_1_luid_0x0_0x1_phys_0_eng_5_engtype_3D", 15.5),
            ("pid_1_luid_0x0_0x1_phys_0_eng_1_engtype_Copy", 20.0),
            ("pid_2_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 0.0),
        ]));
        assert_eq!(found.get(&1), Some(&25.5));
        assert_eq!(found.get(&2), Some(&0.0));
        assert_eq!(found.len(), 2);
    }

    #[test]
    fn gpu_clamps_and_skips_what_is_not_a_reading() {
        let found = gpu_by_pid(&rows(&[
            ("pid_1_luid_0x0_0x1_phys_0_eng_0_engtype_3D", 80.0),
            ("pid_1_luid_0x0_0x1_phys_0_eng_1_engtype_3D", 70.0),
            ("pid_3_luid_0x0_0x1_phys_0_eng_0_engtype_3D", f64::NAN),
            ("pid_4_luid_0x0_0x1_phys_0_eng_0_engtype_3D", -1.0),
            ("garbage", 50.0),
        ]));
        assert_eq!(found.get(&1), Some(&100.0));
        assert_eq!(found.len(), 1);
    }

    fn tab(n: u128) -> ItemId {
        ItemId::from(n)
    }

    fn known() -> HashMap<u32, (ItemId, String)> {
        HashMap::from([
            (10, (tab(1), "One".to_string())),
            (11, (tab(2), "Two".to_string())),
        ])
    }

    #[test]
    fn owners_map_frames_to_tabs_and_drop_unknown_frames() {
        let owners = owners_from(
            vec![
                (100, ProcessRole::Renderer, vec![10, 11, 99]),
                (101, ProcessRole::Gpu, vec![]),
            ],
            &known(),
        );
        assert_eq!(owners.len(), 2);
        assert_eq!(owners[0].pid, 100);
        let titles: Vec<_> = owners[0].pages.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(titles, ["One", "Two"]);
        assert_eq!(owners[1].role, ProcessRole::Gpu);
        assert!(owners[1].pages.is_empty());
    }

    #[test]
    fn owners_count_a_pid_once_and_a_tab_once_per_process() {
        let owners = owners_from(
            vec![
                (100, ProcessRole::Renderer, vec![10, 10, 11]),
                (100, ProcessRole::Utility, vec![11]),
                (200, ProcessRole::Renderer, vec![10]),
            ],
            &known(),
        );
        assert_eq!(owners.len(), 2);
        assert_eq!(owners[0].role, ProcessRole::Renderer);
        assert_eq!(owners[0].pages.len(), 2);
        assert_eq!(owners[1].pages.len(), 1);
    }

    #[test]
    fn owners_are_bounded_and_titles_cut_on_a_character() {
        let long: String = "é".repeat(500);
        let pages = HashMap::from([(1, (tab(1), long))]);
        let owners = owners_from(vec![(5, ProcessRole::Renderer, vec![1])], &pages);
        assert_eq!(owners[0].pages[0].title.chars().count(), 200);
        let many: Vec<_> = (0..2_000_u32)
            .map(|pid| (pid, ProcessRole::Other, Vec::new()))
            .collect();
        assert_eq!(owners_from(many, &HashMap::new()).len(), 1_024);
        let frames: Vec<u32> = (0..400).collect();
        let pages: HashMap<u32, (ItemId, String)> = (0..400_u32)
            .map(|frame| (frame, (tab(u128::from(frame) + 1), String::new())))
            .collect();
        let owners = owners_from(vec![(1, ProcessRole::Renderer, frames)], &pages);
        assert_eq!(owners[0].pages.len(), 256);
    }

    #[test]
    fn gpu_memory_adds_adapters_per_process() {
        let found = gpu_memory_by_pid(&rows(&[
            ("pid_9_luid_0x0_0x1_phys_0", 1000.0),
            ("pid_9_luid_0x0_0x2_phys_0", 500.0),
            ("pid_10_luid_0x0_0x1_phys_0", 7.0),
            ("pid_11_luid_0x0_0x1_phys_0", f64::INFINITY),
            ("nope", 5.0),
        ]));
        assert_eq!(found.get(&9), Some(&1500));
        assert_eq!(found.get(&10), Some(&7));
        assert_eq!(found.len(), 2);
    }
}
