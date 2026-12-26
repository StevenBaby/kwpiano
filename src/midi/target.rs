use super::*;

pub(super) fn list_ports() -> Result<Vec<PortInfo>, String> {
    let input = MidiInput::new("kwpiano-scan").map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for p in input.ports() {
        let name = input
            .port_name(&p)
            .unwrap_or_else(|_| "Unknown MIDI device".to_string());
        out.push(PortInfo { id: p.id(), name });
    }
    Ok(out)
}

/// Priority: explicitly requested port → saved port → first available port.
/// A saved/preferred port that is currently unavailable falls back to the first
/// available input; an explicit "None" is handled by the caller before this.
pub(super) fn choose_target(
    ports: &[PortInfo],
    prefer: Option<&str>,
    saved: Option<&str>,
) -> Option<usize> {
    let find = |key: &str| ports.iter().position(|p| p.name == key || p.id == key);
    if let Some(key) = prefer {
        if let Some(i) = find(key) {
            return Some(i);
        }
    }
    if let Some(key) = saved {
        if let Some(i) = find(key) {
            return Some(i);
        }
    }
    (!ports.is_empty()).then_some(0)
}
