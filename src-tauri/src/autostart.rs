use windows::core::PCWSTR;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    RegCloseKey, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY,
    HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE, REG_SZ,
};

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run\0";
const APP_VALUE_NAME: &str = "MonitorController\0";

fn utf16_z(s: &str) -> Vec<u16> {
    if s.ends_with('\0') {
        s.encode_utf16().collect()
    } else {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

pub fn is_autostart_enabled() -> bool {
    unsafe {
        let subkey = utf16_z(RUN_SUBKEY);
        let value_name = utf16_z(APP_VALUE_NAME);
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_READ,
            &mut hkey,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let res = RegQueryValueExW(
            hkey,
            PCWSTR(value_name.as_ptr()),
            None,
            None,
            None,
            None,
        );
        let _ = RegCloseKey(hkey);
        res == ERROR_SUCCESS
    }
}

pub fn set_autostart_enabled(enabled: bool) -> Result<(), String> {
    unsafe {
        let subkey = utf16_z(RUN_SUBKEY);
        let value_name = utf16_z(APP_VALUE_NAME);
        let mut hkey = HKEY::default();
        let err = RegOpenKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            Some(0),
            KEY_SET_VALUE,
            &mut hkey,
        );
        if err != ERROR_SUCCESS {
            return Err(format!("RegOpenKeyExW failed: {:?}", err));
        }

        let op_res = if enabled {
            let exe = std::env::current_exe()
                .map_err(|e| format!("current_exe: {e}"))?;
            let cmd = format!("\"{}\" --minimized", exe.display());
            let data = utf16_z(&cmd);
            let bytes = std::slice::from_raw_parts(
                data.as_ptr() as *const u8,
                data.len() * std::mem::size_of::<u16>(),
            );
            RegSetValueExW(
                hkey,
                PCWSTR(value_name.as_ptr()),
                Some(0),
                REG_SZ,
                Some(bytes),
            )
        } else {
            let err = RegDeleteValueW(hkey, PCWSTR(value_name.as_ptr()));
            if err == ERROR_SUCCESS {
                ERROR_SUCCESS
            } else {
                // Missing registry value when disabling is already disabled.
                ERROR_SUCCESS
            }
        };

        let _ = RegCloseKey(hkey);
        if op_res != ERROR_SUCCESS {
            return Err(format!("RegSetValueExW failed: {:?}", op_res));
        }
        Ok(())
    }
}
