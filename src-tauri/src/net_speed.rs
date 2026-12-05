use hqu_core::NetSpeed;
use std::time::Instant;

pub struct NetSpeedSampler {
    last_in: u64,
    last_out: u64,
    last_at: Option<Instant>,
}

impl NetSpeedSampler {
    pub fn new() -> Self {
        Self {
            last_in: 0,
            last_out: 0,
            last_at: None,
        }
    }

    pub fn sample(&mut self) -> NetSpeed {
        let Some((curr_in, curr_out)) = read_total_nic_bytes() else {
            return NetSpeed::default();
        };
        let now = Instant::now();
        let speed = match self.last_at {
            Some(prev) => {
                let dt = now.duration_since(prev).as_secs_f64();
                if dt > 0.1 {
                    let din = curr_in.wrapping_sub(self.last_in);
                    let dout = curr_out.wrapping_sub(self.last_out);
                    // Guard against unreasonable spikes on interface reset
                    let dl = if din < 10_000_000_000 {
                        (din as f64 / dt) as u64
                    } else {
                        0
                    };
                    let ul = if dout < 10_000_000_000 {
                        (dout as f64 / dt) as u64
                    } else {
                        0
                    };
                    NetSpeed {
                        download_bps: dl,
                        upload_bps: ul,
                    }
                } else {
                    NetSpeed::default()
                }
            }
            None => NetSpeed::default(),
        };
        self.last_in = curr_in;
        self.last_out = curr_out;
        self.last_at = Some(now);
        speed
    }
}

#[cfg(target_os = "windows")]
fn read_total_nic_bytes() -> Option<(u64, u64)> {
    use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows::Win32::NetworkManagement::IpHelper::{
        GetIfTable, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, MIB_IFROW, MIB_IFTABLE,
    };

    unsafe {
        let mut size: u32 = 0;
        let st = GetIfTable(None, &mut size, false);
        if st != ERROR_INSUFFICIENT_BUFFER.0 && st != 0 {
            return None;
        }
        if size == 0 {
            return None;
        }

        let mut buf = vec![0u8; size as usize];
        let table = buf.as_mut_ptr() as *mut MIB_IFTABLE;
        if GetIfTable(Some(table), &mut size, false) != 0 {
            return None;
        }

        let count = (*table).dwNumEntries as usize;
        let rows_ptr = (*table).table.as_ptr();
        let rows = std::slice::from_raw_parts::<MIB_IFROW>(rows_ptr, count);

        let mut total_in: u64 = 0;
        let mut total_out: u64 = 0;
        for row in rows {
            // Only count physical Ethernet & Wi-Fi interfaces (skip loopback & virtual tunnels)
            if row.dwType == IF_TYPE_ETHERNET_CSMACD || row.dwType == IF_TYPE_IEEE80211 {
                total_in = total_in.wrapping_add(row.dwInOctets as u64);
                total_out = total_out.wrapping_add(row.dwOutOctets as u64);
            }
        }
        Some((total_in, total_out))
    }
}

#[cfg(not(target_os = "windows"))]
fn read_total_nic_bytes() -> Option<(u64, u64)> {
    None
}
