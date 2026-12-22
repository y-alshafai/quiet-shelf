//! What Windows is set to: theme, motion, contrast, and whether it starts this program.
use crate::shell::wide;
use std::mem::zeroed;
use std::ptr::null_mut;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const RUN: *const u16 = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: *const u16 = w!("QuietShelf");

pub fn theme_flag(name: &str) -> bool {
    let mut value = 1u32;
    let mut bytes = size_of::<u32>() as u32;
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            wide(name).as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut bytes,
        );
    }
    value != 0
}

pub fn system_dark() -> bool {
    !theme_flag("AppsUseLightTheme")
}

/// Whether Windows allows animation.
pub fn motion() -> bool {
    let mut on = 1i32;
    unsafe {
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0);
    }
    on != 0
}

pub fn high_contrast() -> bool {
    let mut value: HIGHCONTRASTW = unsafe { zeroed() };
    value.cbSize = size_of::<HIGHCONTRASTW>() as u32;
    let read = unsafe {
        SystemParametersInfoW(SPI_GETHIGHCONTRAST, value.cbSize, (&mut value as *mut HIGHCONTRASTW).cast(), 0)
    };
    read != 0 && value.dwFlags & HCF_HIGHCONTRASTON != 0
}

fn command() -> Option<String> { Some(format!("\"{}\"", std::env::current_exe().ok()?.to_str()?)) }

/// Whether Windows starts this copy at sign-in.
pub fn startup() -> bool {
    let mut value = [0u16; 512];
    let mut bytes = size_of_val(&value) as u32;
    let read = unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, null_mut(), value.as_mut_ptr().cast(), &mut bytes) };
    read == 0 && command().is_some_and(|c| c.eq_ignore_ascii_case(&crate::shell::wide_string(&value)))
}
pub fn set_startup(on: bool) -> bool {
    unsafe {
        if !on { return RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) == 0; }
        // Windows ignores startup entries over 260 characters.
        let Some(c) = command().map(|c| wide(&c)).filter(|c| c.len() <= 260) else { return false };
        RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ, c.as_ptr().cast(), c.len() as u32 * 2) == 0
    }
}
