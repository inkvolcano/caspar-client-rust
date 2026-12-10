//! `playSystemSound` of Qt's Windows plugin.

use windows_sys::Win32::Foundation::ERROR_SUCCESS;
use windows_sys::Win32::Media::Audio::{
    PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT, SND_NOWAIT,
};
use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_SZ};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Whether `QWinRegistryKey(HKEY_CURRENT_USER, key).stringValue(L"")` is
/// not empty: the default value is a string of more than its terminator.
fn has_sound(alias: &str) -> bool {
    let key = wide(&super::scheme_key(alias));
    let mut bytes: u32 = 0;
    // SAFETY: `key` is a NUL-terminated UTF-16 string alive for the call; a
    // null value name reads the key's default value; with a null data
    // pointer RegGetValueW only writes the size into `bytes`, a live u32.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            std::ptr::null(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut bytes,
        )
    };
    // An empty string is its terminator alone: two bytes.
    status == ERROR_SUCCESS && bytes > 2
}

pub fn play(alias: &str) {
    if !has_sound(alias) {
        return;
    }
    let name = wide(alias);
    // SAFETY: `name` is a NUL-terminated UTF-16 alias; SND_ASYNC makes
    // PlaySoundW copy what it needs before returning, so the buffer may go
    // after the call; no module handle is used with SND_ALIAS.
    unsafe {
        PlaySoundW(
            name.as_ptr(),
            std::ptr::null_mut(),
            SND_ALIAS | SND_ASYNC | SND_NODEFAULT | SND_NOWAIT,
        );
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_unknown_alias_has_no_sound() {
        assert!(!super::has_sound("CasparNoSuchSound"));
    }
}
