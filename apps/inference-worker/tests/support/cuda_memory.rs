use serde_json::{json, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

#[derive(Debug, Default)]
pub struct AllocationSummary {
    pub finished: bool,
    pub device_peak: u64,
    pub host_peak: u64,
    pub managed_peak: u64,
    pub device_live: u64,
    pub host_live: u64,
    pub managed_live: u64,
    pub allocations: u64,
    pub vmm_allocations: u64,
    pub events: u64,
}

impl AllocationSummary {
    pub fn json(&self) -> Value {
        json!({
            "maximumRequestedDeviceBytes": self.device_peak,
            "maximumRequestedPinnedHostBytes": self.host_peak,
            "maximumRequestedManagedBytes": self.managed_peak,
            "liveRequestedDeviceBytes": self.device_live,
            "liveRequestedPinnedHostBytes": self.host_live,
            "liveRequestedManagedBytes": self.managed_live,
            "allocations": self.allocations, "vmmAllocations": self.vmm_allocations,
            "events": self.events,
            "finished": self.finished,
            "limits": "CUPTI public allocation API accounting, not physical residency or hidden CUDA driver/context/module overhead. Per-worker cumulative peaks, not independent resident-job peaks."
        })
    }

    fn add(&mut self, kind: &str, bytes: u64) -> Result<(), String> {
        if bytes == 0 {
            return Err("zero-sized CUDA allocation".to_owned());
        }
        let (live, peak) = match kind {
            "device" => (&mut self.device_live, &mut self.device_peak),
            "host" => (&mut self.host_live, &mut self.host_peak),
            "managed" => (&mut self.managed_live, &mut self.managed_peak),
            _ => return Err(format!("unknown CUDA allocation kind: {kind}")),
        };
        *live = live.checked_add(bytes).ok_or("CUDA allocation overflow")?;
        *peak = (*peak).max(*live);
        self.allocations += 1;
        Ok(())
    }

    fn remove(&mut self, kind: &str, bytes: u64) -> Result<(), String> {
        let live = match kind {
            "device" => &mut self.device_live,
            "host" => &mut self.host_live,
            "managed" => &mut self.managed_live,
            _ => return Err(format!("unknown CUDA release kind: {kind}")),
        };
        *live = live.checked_sub(bytes).ok_or("CUDA release underflow")?;
        Ok(())
    }
}

struct PhysicalAllocation {
    bytes: u64,
    handle_live: bool,
    mapped: bool,
}

fn number(row: &Value, field: &str) -> Result<u64, String> {
    row[field]
        .as_u64()
        .ok_or_else(|| format!("missing/invalid trace field {field}"))
}

fn text<'a>(row: &'a Value, field: &str) -> Result<&'a str, String> {
    row[field]
        .as_str()
        .ok_or_else(|| format!("missing/invalid trace field {field}"))
}

pub fn read_trace(path: &Path, pid: u32) -> Result<AllocationSummary, String> {
    parse_trace(
        &std::fs::read_to_string(path).map_err(|error| format!("{}: {error}", path.display()))?,
        pid,
    )
}

fn parse_trace(trace: &str, pid: u32) -> Result<AllocationSummary, String> {
    if !trace.ends_with('\n') {
        return Err("incomplete CUDA trace record".to_owned());
    }
    let mut lines = trace.lines();
    let header: Value = serde_json::from_str(lines.next().ok_or("empty CUDA trace")?)
        .map_err(|error| error.to_string())?;
    if header["event"] != "initialized" || header["schemaVersion"] != 1 || header["pid"] != pid {
        return Err("CUDA trace schema/PID/initialization mismatch".to_owned());
    }
    let mut summary = AllocationSummary::default();
    let mut ready = false;
    let mut pointers = HashMap::<(String, u64), (String, u64)>::new();
    let mut handles = HashMap::<u64, u64>::new();
    let mut physical = HashMap::<u64, PhysicalAllocation>::new();
    let mut mappings = BTreeMap::<u64, u64>::new();
    for line in lines {
        let row: Value = serde_json::from_str(line).map_err(|error| error.to_string())?;
        let sequence = number(&row, "sequence")?;
        if sequence != summary.events + 1 {
            return Err("missing/reordered CUDA trace events".to_owned());
        }
        summary.events = sequence;
        let event = text(&row, "event")?;
        if event == "ready" && !ready && sequence == 1 {
            ready = true;
            continue;
        }
        if !ready || number(&row, "status")? != 0 {
            return Err(format!("CUDA tracing not ready or API failed: {row}"));
        }
        if summary.finished {
            return Err("CUDA trace continues after unsubscribe".to_owned());
        }
        let id = number(&row, "id")?;
        let bytes = number(&row, "bytes")?;
        let kind = text(&row, "kind")?;
        match event {
            "finished" => summary.finished = true,
            "alloc" => {
                if id == 0 {
                    return Err("CUDA allocated a null pointer".to_owned());
                }
                let namespace = if kind == "host" { "host" } else { "device" };
                let key = (namespace.to_owned(), id);
                if pointers.insert(key, (kind.to_owned(), bytes)).is_some() {
                    return Err("duplicate live CUDA allocation".to_owned());
                }
                summary.add(kind, bytes)?;
            }
            "free" => {
                if id == 0 {
                    continue;
                }
                let namespace = match kind {
                    "host" => "host",
                    "device_or_managed" => "device",
                    _ => return Err("invalid CUDA free kind".to_owned()),
                };
                let (allocated_kind, allocated_bytes) = pointers
                    .remove(&(namespace.to_owned(), id))
                    .ok_or_else(|| format!("CUDA free without observed allocation: {row}"))?;
                summary.remove(&allocated_kind, allocated_bytes)?;
            }
            "vmm_create" => {
                if id == 0 || handles.insert(id, sequence).is_some() {
                    return Err("null/duplicate VMM allocation handle".to_owned());
                }
                physical.insert(
                    sequence,
                    PhysicalAllocation {
                        bytes,
                        handle_live: true,
                        mapped: false,
                    },
                );
                summary.add("device", bytes)?;
                summary.vmm_allocations += 1;
            }
            "vmm_map" => {
                let object = *handles.get(&id).ok_or("VMM map has no live handle")?;
                let allocation = physical.get_mut(&object).ok_or("missing VMM backing")?;
                let address = number(&row, "address")?;
                let end = address.checked_add(bytes).ok_or("VMM address overflow")?;
                if number(&row, "offset")? != 0
                    || bytes != allocation.bytes
                    || allocation.mapped
                    || address == 0
                {
                    return Err("unsupported partial/aliased VMM mapping".to_owned());
                }
                for (&base, &existing) in &mappings {
                    let old_end = base
                        .checked_add(physical[&existing].bytes)
                        .ok_or("VMM address overflow")?;
                    if address < old_end && base < end {
                        return Err("overlapping VMM mapping".to_owned());
                    }
                }
                physical.get_mut(&object).unwrap().mapped = true;
                mappings.insert(address, object);
            }
            "vmm_release" => {
                let object = handles
                    .remove(&id)
                    .ok_or("VMM release has no live handle")?;
                let allocation = physical.get_mut(&object).ok_or("missing VMM backing")?;
                allocation.handle_live = false;
                if !allocation.mapped {
                    let allocation = physical.remove(&object).unwrap();
                    summary.remove("device", allocation.bytes)?;
                }
            }
            "vmm_unmap" => {
                let address = number(&row, "address")?;
                let end = address.checked_add(bytes).ok_or("VMM address overflow")?;
                let selected: Vec<_> = mappings
                    .range(address..end)
                    .map(|(&a, &o)| (a, o))
                    .collect();
                let mut expected = address;
                for (base, object) in selected {
                    let allocation = physical.get_mut(&object).ok_or("missing VMM backing")?;
                    if base != expected {
                        return Err("VMM unmap has gaps or partial mappings".to_owned());
                    }
                    expected = base.checked_add(allocation.bytes).ok_or("VMM overflow")?;
                    if expected > end {
                        return Err("partial VMM unmap is unsupported".to_owned());
                    }
                    allocation.mapped = false;
                    mappings.remove(&base);
                    if !allocation.handle_live {
                        let allocation = physical.remove(&object).unwrap();
                        summary.remove("device", allocation.bytes)?;
                    }
                }
                if bytes == 0 || expected != end {
                    return Err("unobserved VMM unmap range".to_owned());
                }
            }
            _ => return Err(format!("unsupported/invalid CUDA trace event: {row}")),
        }
    }
    if !ready || summary.device_peak == 0 || summary.host_peak == 0 {
        return Err("missing device/host CUDA allocation evidence".to_owned());
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trace(events: &[(&str, &str, u64, u64, u64)]) -> String {
        let mut lines = vec![
            json!({"event": "initialized", "schemaVersion": 1, "pid": 42}).to_string(),
            json!({"event": "ready", "sequence": 1}).to_string(),
        ];
        for (index, (event, kind, id, bytes, address)) in events.iter().enumerate() {
            lines.push(
                json!({
                    "event": event, "kind": kind, "id": id, "bytes": bytes,
                    "address": address, "offset": 0, "status": 0, "sequence": index + 2
                })
                .to_string(),
            );
        }
        format!("{}\n", lines.join("\n"))
    }

    #[test]
    fn separates_device_host_and_managed_and_tracks_lifetime_high_water() {
        let input = trace(&[
            ("alloc", "host", 10, 800, 0),
            ("alloc", "device", 10, 400, 0),
            ("alloc", "managed", 20, 200, 0),
            ("free", "device_or_managed", 10, 0, 0),
            ("alloc", "device", 10, 300, 0),
            ("free", "host", 10, 0, 0),
            ("free", "device_or_managed", 10, 0, 0),
            ("free", "device_or_managed", 20, 0, 0),
        ]);
        let summary = parse_trace(&input, 42).unwrap();
        assert_eq!(
            (summary.device_peak, summary.host_peak, summary.managed_peak),
            (400, 800, 200)
        );
        assert_eq!(
            (summary.device_live, summary.host_live, summary.managed_live),
            (0, 0, 0)
        );
    }

    #[test]
    fn counts_vmm_backing_until_last_mapping_and_handle_are_released() {
        let input = trace(&[
            ("alloc", "host", 10, 800, 0),
            ("vmm_create", "device", 1, 100, 0),
            ("vmm_map", "device", 1, 100, 1000),
            ("vmm_release", "device", 1, 0, 0),
            // Handle reuse must not alias the still-mapped earlier physical allocation.
            ("vmm_create", "device", 1, 100, 0),
            ("vmm_map", "device", 1, 100, 1100),
            ("vmm_release", "device", 1, 0, 0),
            ("vmm_unmap", "device", 0, 200, 1000),
        ]);
        let summary = parse_trace(&input, 42).unwrap();
        assert_eq!(summary.device_peak, 200);
        assert_eq!(summary.device_live, 0);
        assert_eq!(summary.vmm_allocations, 2);
    }

    #[test]
    fn rejects_missing_truncated_wrong_pid_or_unsupported_allocation_evidence() {
        let valid = trace(&[
            ("alloc", "host", 10, 800, 0),
            ("alloc", "device", 20, 400, 0),
        ]);
        assert!(parse_trace(&valid, 42).is_ok());
        assert!(parse_trace("", 42).is_err());
        assert!(parse_trace(valid.trim_end(), 42).is_err());
        assert!(parse_trace(&valid, 43).is_err());
        for extra in [
            ("unsupported", "", 0, 0, 0),
            ("free", "device_or_managed", 99, 0, 0),
            ("alloc", "device", 20, 100, 0),
            ("vmm_unmap", "device", 0, 100, 1000),
        ] {
            let input = trace(&[
                ("alloc", "host", 10, 800, 0),
                ("alloc", "device", 20, 400, 0),
                extra,
            ]);
            assert!(parse_trace(&input, 42).is_err(), "{input}");
        }
        assert!(parse_trace(&valid.replace("\"sequence\":2", "\"sequence\":8"), 42).is_err());
        let finished = trace(&[
            ("alloc", "host", 10, 800, 0),
            ("alloc", "device", 20, 400, 0),
            ("finished", "", 0, 0, 0),
        ]);
        assert!(parse_trace(&finished, 42).unwrap().finished);
        let continued = trace(&[
            ("alloc", "host", 10, 800, 0),
            ("alloc", "device", 20, 400, 0),
            ("finished", "", 0, 0, 0),
            ("alloc", "device", 30, 100, 0),
        ]);
        assert!(parse_trace(&continued, 42).is_err());
    }

    #[test]
    fn rejects_partial_aliased_overlapping_and_unobserved_vmm_ranges() {
        let prefix = [
            ("alloc", "host", 10, 800, 0),
            ("vmm_create", "device", 1, 100, 0),
            ("vmm_map", "device", 1, 100, 1000),
        ];
        for tail in [
            vec![("vmm_map", "device", 1, 100, 1200)],
            vec![("vmm_unmap", "device", 0, 50, 1000)],
            vec![("vmm_unmap", "device", 0, 100, 1050)],
            vec![("vmm_map", "device", 99, 100, 1200)],
            vec![
                ("vmm_create", "device", 2, 100, 0),
                ("vmm_map", "device", 2, 100, 1050),
            ],
        ] {
            let mut events = prefix.to_vec();
            events.extend(tail);
            assert!(parse_trace(&trace(&events), 42).is_err());
        }
        let mut events = prefix.to_vec();
        events.extend([
            ("vmm_unmap", "device", 0, 100, 1000),
            ("vmm_release", "device", 1, 0, 0),
        ]);
        assert_eq!(parse_trace(&trace(&events), 42).unwrap().device_live, 0);
    }
}
