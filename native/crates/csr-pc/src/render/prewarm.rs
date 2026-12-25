//! NVIDIA's command memory taken ahead (`LARP_COMMAND_MEMORY_AHEAD`, a port of larp's, from tequila v0.6.0 eed2bc6, its prewarm part).
//!
//! NVIDIA's driver has one pool of command memory for all allocators, in the PC's memory: it asks the graphics kernel for 1 MiB more, enough for
//! five lists, whenever a list is opened and nothing is free in it, gets an allocator's share back at its reset, and gives none of it up (driver
//! 621.14, measured by tequila). So each time a scene has more lists on their way than any before, a thread that records one waits for the kernel
//! (43 waits of 3 ms or more in 283 s there, the longest 54 ms). Here, on a thread of its own while the game starts, as many lists are opened at once
//! as a busy scene may have, and the driver has their memory from then on. Nothing is sent and nothing drawn: the picture is the same.
//!
//! NVIDIA's cards only, and only with 12 GiB of the PC's memory or more free; `LARP_COMMAND_MEMORY_AHEAD=0` leaves it to the scenes.
use windows::Win32::Graphics::Direct3D12::*;

/// The lists each allocator opens.
const EACH: u32 = 5;

/// Lists whose command memory is taken ahead, by the PC's memory free (bytes): 0.2 MiB each.
pub(super) fn lists_ahead(free: Option<u64>) -> u32 {
    match free.map_or(0, |free| free >> 30) {
        0..12 => 0,
        12..24 => 800,
        _ => 3_000,
    }
}

/// `LARP_COMMAND_MEMORY_AHEAD`: on unless `0`, `off`, `false` or `no`.
pub(super) fn asked(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

fn free_memory() -> Option<u64> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    // SAFETY: a structure of noughts, of the size it says.
    unsafe {
        let mut status: MEMORYSTATUSEX = std::mem::zeroed();
        status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        (GlobalMemoryStatusEx(&mut status) != 0).then_some(status.ullAvailPhys)
    }
}

/// Takes the memory ahead on a thread of its own, on a card of `vendor`'s.
pub(super) fn command_memory(device: &ID3D12Device, vendor: u32) {
    if vendor != super::driver_profile::NVIDIA || !asked(std::env::var("LARP_COMMAND_MEMORY_AHEAD").ok().as_deref()) {
        return;
    }
    let lists = lists_ahead(free_memory());
    if lists == 0 {
        tracing::info!("PC renderer: no command memory is taken ahead: less than 12 GiB of the PC's memory is free (LARP_COMMAND_MEMORY_AHEAD)");
        return;
    }
    let device = device.clone();
    let work = move || {
        let began = std::time::Instant::now();
        // SAFETY: objects of this thread's own. No list is ever sent, and each is closed before its allocator takes the next one or is reset.
        let made = unsafe {
            (|| -> windows::core::Result<u32> {
                let kind = D3D12_COMMAND_LIST_TYPE_DIRECT;
                let first: ID3D12CommandAllocator = device.CreateCommandAllocator(kind)?;
                let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, kind, &first, None)?;
                list.Close()?;
                let (mut held, mut opened) = (vec![first], 0);
                while opened < lists {
                    let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(kind)?;
                    for _ in 0..EACH {
                        list.Reset(&allocator, None)?;
                        list.Close()?;
                    }
                    opened += EACH;
                    held.push(allocator);
                }
                held.iter().try_for_each(|a| a.Reset())?;
                Ok(opened)
            })()
        };
        match made {
            Ok(lists) => tracing::info!(
                "PC renderer: the driver has command memory for {lists} lists ahead, taken in {} ms (NVIDIA; LARP_COMMAND_MEMORY_AHEAD=0 leaves it \
                 to the scenes)",
                began.elapsed().as_millis()
            ),
            Err(why) => tracing::info!("PC renderer: no command memory is taken ahead: {why}"),
        }
    };
    if let Err(why) = std::thread::Builder::new().name("pc-command-memory".into()).spawn(work) {
        tracing::info!("PC renderer: no command memory is taken ahead (no thread: {why})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_memory_ahead_is_for_pcs_with_memory_to_spare() {
        let of = |gib: u64| lists_ahead(Some(gib << 30));
        assert_eq!((lists_ahead(None), of(4), of(11)), (0, 0, 0));
        assert_eq!((of(12), of(23), of(24), of(100)), (800, 800, 3_000, 3_000));
        assert!([800, 3_000].iter().all(|n: &u32| n.is_multiple_of(EACH)));
        assert!(asked(None) && asked(Some("1")) && !asked(Some(" Off ")) && !asked(Some("0")));
    }
}
