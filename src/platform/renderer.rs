//! Native identity bridge for the pinned wgpu DX12 backend.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AdapterLuid(u32, i32);

/// Use the same full PCI identity as native routing discovery, not a name or
/// vendor/device pair. A LUID is only used to deduplicate within this enumeration;
/// it is never persisted (Windows can change it across boots).
pub fn dx12_identity(adapter: &wgpu::Adapter, expected_id: &str) -> Option<(AdapterLuid, bool)> {
    // SAFETY: The callback borrows the HAL adapter only to read its DXGI
    // descriptor. It does not destroy the handle or enter wgpu while locked.
    unsafe {
        adapter.as_hal::<wgpu::hal::api::Dx12, _, _>(|hal| {
            let raw = hal?.raw_adapter();
            let desc = raw.GetDesc1().ok()?;
            let id = format!(
                "{:04X}&{:04X}&{:08X}",
                desc.VendorId, desc.DeviceId, desc.SubSysId
            );
            if !id.eq_ignore_ascii_case(expected_id) {
                return None;
            }
            let desktop = (0..)
                .map(|index| raw.EnumOutputs(index))
                .map_while(Result::ok)
                .any(|output| {
                    output
                        .GetDesc()
                        .is_ok_and(|d| d.AttachedToDesktop.as_bool())
                });
            Some((
                AdapterLuid(desc.AdapterLuid.LowPart, desc.AdapterLuid.HighPart),
                desktop,
            ))
        })
    }
}

pub fn unique_adapter<T>(
    matches: impl IntoIterator<Item = (T, AdapterLuid, bool)>,
) -> Result<T, &'static str> {
    let mut distinct = Vec::new();
    for (adapter, luid, desktop) in matches {
        if !distinct.iter().any(|(_, existing, _)| *existing == luid) {
            distinct.push((adapter, luid, desktop));
        }
    }
    if distinct.len() == 1 {
        return Ok(distinct.pop().unwrap().0);
    }
    if distinct.is_empty() {
        return Err("no compatible DX12 adapter");
    }
    // Some hosts expose multiple LUIDs for the same full PCI identity. The
    // settings selection represents that exact ID, not a particular boot LUID.
    // Prefer its sole desktop-attached adapter; never guess between headless or
    // multiple desktop adapters, and never switch to a different PCI identity.
    let mut desktop = distinct.into_iter().filter(|(_, _, attached)| *attached);
    match (desktop.next(), desktop.next()) {
        (Some((adapter, _, _)), None) => Ok(adapter),
        _ => Err("duplicate full PCI identity without a unique desktop-attached DX12 adapter"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn duplicate_full_id_requires_one_desktop_adapter_if_luids_differ() {
        let a = AdapterLuid(1, 0);
        let b = AdapterLuid(2, 0);
        assert_eq!(unique_adapter([(0, a, false), (1, a, false)]), Ok(0));
        assert_eq!(unique_adapter([(0, a, false), (1, b, true)]), Ok(1));
        assert!(unique_adapter([(0, a, false), (1, b, false)]).is_err());
        assert!(unique_adapter([(0, a, true), (1, b, true)]).is_err());
        assert!(unique_adapter::<usize>([]).is_err());
    }
}
