//! The memory of the process, as Linux counts it.

use std::fs::read_to_string;

/// The memory that is this process's own and in physical memory right now,
/// in bytes: `Private_Dirty`, the pages it wrote to and shares with nobody.
///
/// The figures of the other systems, the private working set of Windows and
/// the footprint of macOS, leave out what is only read from a file: the code
/// of the client and of its libraries. `Private_Clean` is such pages, so it
/// is not added, and the resident set and the proportional one count them as
/// well. What the system moved to the swap is left out, as on Windows.
///
/// `None` when the system does not say: it does from Linux 4.14 on.
#[must_use]
pub fn private_memory() -> Option<u64> {
    private_dirty(&read_to_string("/proc/self/smaps_rollup").ok()?)
}

/// The figure in the text of `smaps_rollup`, which has a line per figure,
/// in kilobytes of 1024.
fn private_dirty(rollup: &str) -> Option<u64> {
    let figure = rollup
        .lines()
        .find_map(|line| line.strip_prefix("Private_Dirty:"))?;
    let kilobytes: u64 = figure.trim().strip_suffix("kB")?.trim().parse().ok()?;
    kilobytes.checked_mul(1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_figure_is_found_among_the_others() {
        let rollup = "55d0c0000000-7ffd0a1f9000 ---p 00000000 00:00 0    [rollup]\n\
                      Rss:              123456 kB\n\
                      Shared_Dirty:          8 kB\n\
                      Private_Clean:      9999 kB\n\
                      Private_Dirty:     70016 kB\n\
                      Swap:                  4 kB\n";
        assert_eq!(private_dirty(rollup), Some(70016 * 1024));
        for unknown in [
            "",
            "Rss: 1 kB",
            "Private_Dirty: 12",
            "Private_Dirty: many kB",
            "Private_Dirty: 18446744073709551615 kB",
        ] {
            assert_eq!(private_dirty(unknown), None, "{unknown}");
        }
    }

    #[test]
    fn the_figure_follows_what_the_process_takes() {
        const MIB: u64 = 1024 * 1024;
        let before = private_memory().expect("the system says");
        // Every page is written to. Other tests take and give back memory
        // meanwhile, so half of it is asked for.
        let block = std::hint::black_box(vec![1_u8; 64 * MIB as usize]);
        let with_block = private_memory().expect("the system says");
        assert!(
            with_block >= before + 32 * MIB,
            "64 MiB more, and it went from {before} to {with_block}"
        );
        drop(block);
    }
}
