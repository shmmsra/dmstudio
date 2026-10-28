use std::io::Write;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Performance::*;
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_VM_READ,
};

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MemorySummary {
    pub samples: u64,
    pub gpu_samples: u64,
    pub maximum_gap_ms: u128,
    pub dedicated_bytes: u64,
    pub shared_bytes: u64,
    pub committed_gpu_bytes: u64,
    pub peak_working_set_bytes: u64,
    pub peak_private_commit_bytes: u64,
}

impl MemorySummary {
    pub fn json(&self) -> serde_json::Value {
        serde_json::json!({
            "samples": self.samples, "gpuSamples": self.gpu_samples,
            "maximumGapMs": self.maximum_gap_ms,
            "maximumSampledDedicatedBytes": self.dedicated_bytes,
            "maximumSampledSharedBytes": self.shared_bytes,
            "maximumSampledGpuCommitBytes": self.committed_gpu_bytes,
            "lifetimePeakWorkingSetBytes": self.peak_working_set_bytes,
            "lifetimePeakPrivateCommitBytes": self.peak_private_commit_bytes,
            "limits": "WDDM counters are sampled, not allocation high-water marks; RAM peaks are cumulative per worker, not resident-job peaks"
        })
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.samples < 2
            || self.gpu_samples < 2
            || self.dedicated_bytes == 0
            || self.committed_gpu_bytes == 0
            || self.peak_working_set_bytes == 0
            || self.peak_private_commit_bytes == 0
        {
            return Err(format!(
                "incomplete PID-attributed Windows measurements: {self:?}"
            ));
        }
        Ok(())
    }
}

pub struct MemorySampler {
    stop: mpsc::Sender<()>,
    thread: Option<JoinHandle<Result<MemorySummary, String>>>,
}

impl MemorySampler {
    pub fn start(pid: u32, trace: PathBuf) -> Result<Self, String> {
        let (stop, receiver) = mpsc::channel();
        let (ready, readiness) = mpsc::sync_channel(1);
        let thread = thread::spawn(move || {
            let setup = Counters::new(pid).and_then(|counters| {
                let file = std::fs::File::create(trace).map_err(|error| error.to_string())?;
                Ok((counters, file))
            });
            let (mut counters, mut file) = match setup {
                Ok(value) => {
                    ready.send(Ok(())).map_err(|error| error.to_string())?;
                    value
                }
                Err(error) => {
                    let _ = ready.send(Err(error.clone()));
                    return Err(error);
                }
            };
            let start = Instant::now();
            let mut last = start;
            let mut summary = MemorySummary::default();
            let mut stopping = false;
            loop {
                let now = Instant::now();
                let sample = counters.sample()?;
                summary.samples += 1;
                summary.gpu_samples += u64::from(sample.gpu_present);
                summary.maximum_gap_ms = summary
                    .maximum_gap_ms
                    .max(now.duration_since(last).as_millis());
                summary.dedicated_bytes = summary.dedicated_bytes.max(sample.dedicated);
                summary.shared_bytes = summary.shared_bytes.max(sample.shared);
                summary.committed_gpu_bytes = summary.committed_gpu_bytes.max(sample.committed);
                summary.peak_working_set_bytes =
                    summary.peak_working_set_bytes.max(sample.peak_working_set);
                summary.peak_private_commit_bytes =
                    summary.peak_private_commit_bytes.max(sample.peak_commit);
                let row = serde_json::json!({
                    "elapsedMs": now.duration_since(start).as_millis(),
                    "pid": pid, "gpuPresent": sample.gpu_present,
                    "dedicatedBytes": sample.dedicated, "sharedBytes": sample.shared,
                    "gpuCommitBytes": sample.committed,
                    "workingSetBytes": sample.working_set,
                    "privateCommitBytes": sample.private_commit,
                    "lifetimePeakWorkingSetBytes": sample.peak_working_set,
                    "lifetimePeakPrivateCommitBytes": sample.peak_commit
                });
                writeln!(file, "{row}").map_err(|error| error.to_string())?;
                file.flush().map_err(|error| error.to_string())?;
                last = now;
                if stopping {
                    file.sync_all().map_err(|error| error.to_string())?;
                    return Ok(summary);
                }
                match receiver.recv_timeout(Duration::from_millis(20)) {
                    Ok(()) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                        stopping = true;
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                }
            }
        });
        let mut sampler = Self {
            stop,
            thread: Some(thread),
        };
        match readiness.recv_timeout(Duration::from_secs(30)) {
            Ok(Ok(())) => Ok(sampler),
            result => {
                let error = match result {
                    Ok(Err(error)) => error,
                    Err(error) => format!("memory sampler startup failed: {error}"),
                    Ok(Ok(())) => unreachable!(),
                };
                sampler.stop_and_join();
                Err(error)
            }
        }
    }

    pub fn finish(mut self) -> Result<MemorySummary, String> {
        let _ = self.stop.send(());
        self.thread
            .take()
            .expect("sampler has one thread")
            .join()
            .map_err(|_| "Windows memory sampling thread panicked".to_owned())?
    }

    fn stop_and_join(&mut self) {
        let _ = self.stop.send(());
        if let Some(thread) = self.thread.take() {
            match thread.join() {
                Ok(Ok(_)) => {}
                result => eprintln!("Windows sampler cleanup: {result:?}"),
            }
        }
    }
}

impl Drop for MemorySampler {
    fn drop(&mut self) {
        self.stop_and_join();
    }
}

struct Sample {
    gpu_present: bool,
    dedicated: u64,
    shared: u64,
    committed: u64,
    working_set: u64,
    private_commit: u64,
    peak_working_set: u64,
    peak_commit: u64,
}

struct Counters {
    process: HANDLE,
    query: PDH_HQUERY,
    counters: [PDH_HCOUNTER; 3],
    prefix: String,
}

impl Counters {
    fn new(pid: u32) -> Result<Self, String> {
        let process = unsafe { OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid) };
        if process.is_null() {
            return Err(format!(
                "OpenProcess({pid}): {}",
                std::io::Error::last_os_error()
            ));
        }
        let mut counters = Self {
            process,
            query: null_mut(),
            counters: [null_mut(); 3],
            prefix: format!("pid_{pid}_"),
        };
        check("PdhOpenQueryW", unsafe {
            PdhOpenQueryW(null(), 0, &mut counters.query)
        })?;
        for (index, metric) in ["Dedicated Usage", "Shared Usage", "Total Committed"]
            .into_iter()
            .enumerate()
        {
            let path: Vec<u16> = format!("\\GPU Process Memory(*)\\{metric}")
                .encode_utf16()
                .chain(Some(0))
                .collect();
            check("PdhAddEnglishCounterW", unsafe {
                PdhAddEnglishCounterW(
                    counters.query,
                    path.as_ptr(),
                    0,
                    &mut counters.counters[index],
                )
            })?;
        }
        Ok(counters)
    }

    fn sample(&mut self) -> Result<Sample, String> {
        check("PdhCollectQueryData", unsafe {
            PdhCollectQueryData(self.query)
        })?;
        let dedicated = counter_value(self.counters[0], &self.prefix)?;
        let shared = counter_value(self.counters[1], &self.prefix)?;
        let committed = counter_value(self.counters[2], &self.prefix)?;
        if dedicated.is_some() != shared.is_some() || dedicated.is_some() != committed.is_some() {
            return Err("WDDM counters disagree on the presence of the measurement PID".to_owned());
        }
        let mut memory = PROCESS_MEMORY_COUNTERS_EX {
            cb: size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            ..Default::default()
        };
        if unsafe {
            GetProcessMemoryInfo(
                self.process,
                (&mut memory as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                memory.cb,
            )
        } == 0
        {
            return Err(format!(
                "GetProcessMemoryInfo: {}",
                std::io::Error::last_os_error()
            ));
        }
        Ok(Sample {
            gpu_present: dedicated.is_some(),
            dedicated: dedicated.unwrap_or(0),
            shared: shared.unwrap_or(0),
            committed: committed.unwrap_or(0),
            working_set: memory.WorkingSetSize as u64,
            private_commit: memory.PrivateUsage as u64,
            peak_working_set: memory.PeakWorkingSetSize as u64,
            peak_commit: memory.PeakPagefileUsage as u64,
        })
    }
}

impl Drop for Counters {
    fn drop(&mut self) {
        if !self.query.is_null() {
            let status = unsafe { PdhCloseQuery(self.query) };
            if status != 0 {
                eprintln!("PdhCloseQuery failed: {status:#x}");
            }
        }
        if !self.process.is_null() && unsafe { CloseHandle(self.process) } == 0 {
            eprintln!("CloseHandle failed: {}", std::io::Error::last_os_error());
        }
    }
}

fn check(operation: &str, status: u32) -> Result<(), String> {
    if status == 0 {
        Ok(())
    } else {
        Err(format!("{operation} failed with PDH status {status:#x}"))
    }
}

fn counter_value(counter: PDH_HCOUNTER, prefix: &str) -> Result<Option<u64>, String> {
    let mut bytes = 0;
    let mut count = 0;
    let status = unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut bytes, &mut count, null_mut())
    };
    if status != PDH_MORE_DATA {
        return Err(format!("PdhGetFormattedCounterArrayW size: {status:#x}"));
    }
    // PDH writes structures and UTF-16 names into one pointer-aligned buffer.
    let mut storage = vec![0usize; (bytes as usize).div_ceil(size_of::<usize>())];
    let items = storage.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
    check("PdhGetFormattedCounterArrayW", unsafe {
        PdhGetFormattedCounterArrayW(counter, PDH_FMT_LARGE, &mut bytes, &mut count, items)
    })?;
    let mut total = None;
    for item in unsafe { std::slice::from_raw_parts(items, count as usize) } {
        if item.szName.is_null() {
            return Err("PDH returned a null counter instance name".to_owned());
        }
        let mut length = 0;
        while unsafe { *item.szName.add(length) } != 0 {
            length += 1;
        }
        let name = String::from_utf16(unsafe { std::slice::from_raw_parts(item.szName, length) })
            .map_err(|error| error.to_string())?;
        if let Some(value) = matching_value(&name, prefix, item.FmtValue.CStatus, unsafe {
            item.FmtValue.Anonymous.largeValue
        })? {
            total = Some(
                total
                    .unwrap_or(0u64)
                    .checked_add(value)
                    .ok_or("WDDM counter sum overflow")?,
            );
        }
    }
    Ok(total)
}

fn matching_value(
    name: &str,
    prefix: &str,
    status: u32,
    value: i64,
) -> Result<Option<u64>, String> {
    if !name.starts_with(prefix) {
        return Ok(None);
    }
    if !matches!(status, PDH_CSTATUS_VALID_DATA | PDH_CSTATUS_NEW_DATA) {
        return Err(format!("invalid WDDM sample for {name}: {status:#x}"));
    }
    u64::try_from(value)
        .map(Some)
        .map_err(|_| "negative WDDM memory sample".to_owned())
}

#[test]
fn attributes_only_exact_pid_instances_and_rejects_invalid_values() {
    let prefix = "pid_123_";
    assert_eq!(
        matching_value(
            "pid_123_luid_0x0_phys_0",
            prefix,
            PDH_CSTATUS_VALID_DATA,
            1024
        ),
        Ok(Some(1024))
    );
    assert_eq!(
        matching_value(
            "pid_1234_luid_0x0_phys_0",
            prefix,
            PDH_CSTATUS_VALID_DATA,
            1024
        ),
        Ok(None)
    );
    assert_eq!(
        matching_value("pid_123_luid_0x0_phys_0", prefix, PDH_CSTATUS_NEW_DATA, 0),
        Ok(Some(0))
    );
    assert!(matching_value("pid_123_luid_0x0_phys_0", prefix, PDH_NO_DATA, 0).is_err());
    assert!(matching_value(
        "pid_123_luid_0x0_phys_0",
        prefix,
        PDH_CSTATUS_VALID_DATA,
        -1
    )
    .is_err());
}

#[test]
fn rejects_missing_gpu_or_worker_memory_evidence() {
    let valid = MemorySummary {
        samples: 3,
        gpu_samples: 2,
        dedicated_bytes: 4,
        committed_gpu_bytes: 5,
        peak_working_set_bytes: 6,
        peak_private_commit_bytes: 7,
        ..Default::default()
    };
    assert!(valid.validate().is_ok());
    let mut invalid = valid.clone();
    invalid.gpu_samples = 0;
    assert!(invalid.validate().is_err());
    invalid = valid;
    invalid.peak_private_commit_bytes = 0;
    assert!(invalid.validate().is_err());
}

#[test]
#[ignore = "requires native Windows WDDM GPU Process Memory counters, not a headless CI requirement"]
fn reads_native_counters_without_attributing_other_processes_to_this_pid() {
    let mut counters = Counters::new(std::process::id()).unwrap();
    let sample = counters.sample().unwrap();
    assert!(sample.working_set > 0);
    assert!(sample.peak_working_set >= sample.working_set);
    assert!(sample.peak_commit >= sample.private_commit);
    assert!(
        !sample.gpu_present,
        "the test runner does not initialize CUDA"
    );
}
