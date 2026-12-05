use windows::core::BSTR;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
};
use windows::Win32::System::Variant::{VARIANT, VT_I4, VT_UI1, VT_UI4};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
};

struct ComGuard {
    should_uninit: bool,
}

impl ComGuard {
    fn enter() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn connect_wmi_root() -> Option<IWbemServices> {
    unsafe {
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let ns = BSTR::from("root\\wmi");
        locator
            .ConnectServer(&ns, &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)
            .ok()
    }
}

fn variant_to_u8(var: &VARIANT) -> Option<u8> {
    let raw = unsafe { &var.Anonymous.Anonymous };
    let vt = raw.vt;
    if vt == VT_UI1 {
        Some(unsafe { raw.Anonymous.bVal })
    } else if vt == VT_I4 {
        Some((unsafe { raw.Anonymous.lVal }).clamp(0, 100) as u8)
    } else if vt == VT_UI4 {
        Some((unsafe { raw.Anonymous.ulVal }).min(100) as u8)
    } else {
        None
    }
}

fn variant_from_u32(val: u32) -> VARIANT {
    VARIANT::from(val as i32)
}

fn variant_from_u8(val: u8) -> VARIANT {
    VARIANT::from(val)
}

/// Query current hardware brightness (0..=100) for a built-in laptop panel via WMI.
pub fn get_internal_brightness() -> Option<u8> {
    let _com = ComGuard::enter();
    let services = connect_wmi_root()?;
    unsafe {
        let lang = BSTR::from("WQL");
        let query = BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness");
        let enumerator = services
            .ExecQuery(
                &lang,
                &query,
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok()?;

        let mut objs: [Option<IWbemClassObject>; 1] = [None];
        let mut returned = 0u32;
        if enumerator.Next(WBEM_INFINITE, &mut objs, &mut returned).is_ok() && returned > 0 {
            if let Some(obj) = &objs[0] {
                let mut val = VARIANT::default();
                let prop = BSTR::from("CurrentBrightness");
                if obj.Get(&prop, 0, &mut val, None, None).is_ok() {
                    return variant_to_u8(&val);
                }
            }
        }
    }
    None
}

/// Set hardware brightness (0..=100) for a built-in laptop panel via WMI `WmiSetBrightness`.
pub fn set_internal_brightness(level: u8) -> bool {
    let _com = ComGuard::enter();
    let Some(services) = connect_wmi_root() else {
        return false;
    };

    unsafe {
        let lang = BSTR::from("WQL");
        let query = BSTR::from("SELECT __RELPATH FROM WmiMonitorBrightnessMethods");
        let Ok(enumerator) = services.ExecQuery(
            &lang,
            &query,
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        ) else {
            return false;
        };

        let mut objs: [Option<IWbemClassObject>; 1] = [None];
        let mut returned = 0u32;
        if enumerator.Next(WBEM_INFINITE, &mut objs, &mut returned).is_err() || returned == 0 {
            return false;
        }
        let Some(instance) = &objs[0] else {
            return false;
        };

        let mut relpath_var = VARIANT::default();
        let relpath_key = BSTR::from("__RELPATH");
        if instance
            .Get(&relpath_key, 0, &mut relpath_var, None, None)
            .is_err()
        {
            return false;
        }
        let Ok(relpath_bstr) = BSTR::try_from(&relpath_var) else {
            return false;
        };

        let class_name = BSTR::from("WmiMonitorBrightnessMethods");
        let mut class_obj: Option<IWbemClassObject> = None;
        if services
            .GetObject(&class_name, Default::default(), None, Some(&mut class_obj), None)
            .is_err()
        {
            return false;
        }
        let Some(class_obj) = class_obj else {
            return false;
        };

        let method_name = BSTR::from("WmiSetBrightness");
        let mut in_sig: Option<IWbemClassObject> = None;
        if class_obj
            .GetMethod(&method_name, 0, &mut in_sig, std::ptr::null_mut())
            .is_err()
        {
            return false;
        }
        let Some(in_sig) = in_sig else {
            return false;
        };

        let Ok(in_params) = in_sig.SpawnInstance(0) else {
            return false;
        };

        let timeout_val = variant_from_u32(1);
        let brightness_val = variant_from_u8(level.min(100));
        let _ = in_params.Put(&BSTR::from("Timeout"), 0, &timeout_val, 0);
        let _ = in_params.Put(&BSTR::from("Brightness"), 0, &brightness_val, 0);

        services
            .ExecMethod(
                &relpath_bstr,
                &method_name,
                Default::default(),
                None,
                &in_params,
                None,
                None,
            )
            .is_ok()
    }
}
