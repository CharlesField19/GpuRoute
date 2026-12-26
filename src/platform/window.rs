//! Physical window shape, separate from egui's content frames.
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{
        CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, MonitorFromWindow, SetWindowRgn, HRGN,
        MONITORINFO, MONITOR_DEFAULTTONEAREST,
    },
    UI::WindowsAndMessaging::GetWindowRect,
};

pub fn work_area<T: wgpu::rwh::HasWindowHandle>(
    window: &T,
    pixels_per_point: f32,
) -> Result<[f32; 2], String> {
    let handle = window.window_handle().map_err(|e| e.to_string())?;
    let wgpu::rwh::RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return Err("Expected a Windows window".into());
    };
    let hwnd = HWND(raw.hwnd.get() as *mut core::ffi::c_void);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: Borrowed live window and initialized, correctly sized output structure.
    unsafe {
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return Err("Unable to read monitor work area".into());
        }
    }
    let scale = pixels_per_point.max(0.1);
    Ok([
        (info.rcWork.right - info.rcWork.left) as f32 / scale,
        (info.rcWork.bottom - info.rcWork.top) as f32 / scale,
    ])
}

pub fn round_window<T: wgpu::rwh::HasWindowHandle>(window: &T, radius: i32) -> Result<(), String> {
    let handle = window.window_handle().map_err(|e| e.to_string())?;
    let wgpu::rwh::RawWindowHandle::Win32(raw) = handle.as_raw() else {
        return Err("Expected a Windows window".into());
    };
    let hwnd = HWND(raw.hwnd.get() as *mut core::ffi::c_void);
    // SAFETY: The borrowed native window handle stays valid for this synchronous call.
    unsafe {
        if radius == 0 {
            return if SetWindowRgn(hwnd, HRGN::default(), true) != 0 {
                Ok(())
            } else {
                Err("Unable to restore maximized window region".into())
            };
        }
        let mut rect = RECT::default();
        GetWindowRect(hwnd, &mut rect).map_err(|e| e.to_string())?;
        let region = CreateRoundRectRgn(
            0,
            0,
            rect.right - rect.left + 1,
            rect.bottom - rect.top + 1,
            radius * 2,
            radius * 2,
        );
        if region.0.is_null() {
            return Err("Unable to allocate rounded window region".into());
        }
        if SetWindowRgn(hwnd, region, true) == 0 {
            // Ownership transfers to Windows only on success. Release on failure.
            let _ = DeleteObject(region);
            return Err("Unable to apply rounded window region".into());
        }
        // Windows now owns the region; never delete or reuse it here.
    }
    Ok(())
}
