//! Fork-owned (T-817): Windows hands a click on a Zephium toast in the
//! notification center, after its banner hid, only to an app that registered
//! a toast activator: a COM class named on the Start shortcut
//! (`System.AppUserModel.ToastActivatorCLSID`) and served while Zephium runs.
//! Without one the click only removes the toast. A click on the live banner
//! keeps arriving through the toast's own `Activated` event as well; the
//! caller drops the second report of the same click.

/// The activator's class id, made from the app id so each installed identity
/// (Custom, Dev) has its own and none collides with another app's.
pub(crate) fn class_id_parts(app_id: &str) -> u128 {
    let fnv = |seed: u64| {
        app_id
            .bytes()
            .chain(*b"zephium-toast-activator")
            .fold(seed, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
            })
    };
    let value =
        (u128::from(fnv(0xcbf2_9ce4_8422_2325)) << 64) | u128::from(fnv(0x6c62_272e_07bb_0142));
    // A random-form (version 4, RFC 4122 variant) id.
    (value & !(0xf000_u128 << 64) & !(0xc000_u128 << 48))
        | (0x4000_u128 << 64)
        | (0x8000_u128 << 48)
}

/// The `{…}` text form of a class id, as the registry names it.
pub(crate) fn class_id_text(value: u128) -> String {
    let hex = format!("{value:032x}");
    format!(
        "{{{}-{}-{}-{}-{}}}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// The command line Windows runs to start Zephium for a toast click while
/// it is closed. Windows adds its own flag after it, which Zephium ignores.
pub(crate) fn server_command(exe: &str) -> String {
    format!("\"{exe}\"")
}

#[cfg(target_os = "windows")]
pub(crate) use imp::register;

#[cfg(target_os = "windows")]
mod imp {
    use std::path::{Path, PathBuf};

    use windows::core::{implement, IUnknown, Interface, Ref, BOOL, GUID, HSTRING, PCWSTR};
    use windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_POINTER, PROPERTYKEY};
    use windows::Win32::System::Com::StructuredStorage::{
        InitPropVariantFromCLSID, PropVariantClear, PROPVARIANT,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoRegisterClassObject, CoTaskMemFree, IClassFactory,
        IClassFactory_Impl, IPersistFile, CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER,
        COINIT_MULTITHREADED, REGCLS_MULTIPLEUSE, STGM_READWRITE,
    };
    use windows::Win32::System::Registry::{RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ};
    use windows::Win32::System::Variant::VT_CLSID;
    use windows::Win32::UI::Notifications::{
        INotificationActivationCallback, INotificationActivationCallback_Impl,
        NOTIFICATION_USER_INPUT_DATA,
    };
    use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
    use windows::Win32::UI::Shell::{
        FOLDERID_CommonPrograms, FOLDERID_Programs, IShellLinkW, SHGetKnownFolderPath, ShellLink,
        KF_FLAG_DEFAULT,
    };

    /// `System.AppUserModel.ToastActivatorCLSID`.
    const TOAST_ACTIVATOR_KEY: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
        pid: 26,
    };

    /// Longest argument string or input value read from a click.
    const MAX_TEXT: usize = 512;
    /// Most inputs read from one click.
    const MAX_INPUTS: u32 = 8;

    type OnActivate = fn(&str, Vec<(String, String)>);

    #[implement(INotificationActivationCallback)]
    struct Activator {
        on_activate: OnActivate,
    }

    /// Text Windows passed, bounded; `None` for a null or overlong one.
    fn bounded(text: &PCWSTR) -> Option<String> {
        if text.is_null() {
            return None;
        }
        // SAFETY: Windows passes a valid NUL-terminated string for the
        // duration of the call; it is copied before returning.
        let wide = unsafe { text.as_wide() };
        (wide.len() <= MAX_TEXT).then(|| String::from_utf16_lossy(wide))
    }

    impl INotificationActivationCallback_Impl for Activator_Impl {
        fn Activate(
            &self,
            _app: &PCWSTR,
            arguments: &PCWSTR,
            data: *const NOTIFICATION_USER_INPUT_DATA,
            count: u32,
        ) -> windows::core::Result<()> {
            let arguments = bounded(arguments).unwrap_or_default();
            let mut inputs = Vec::new();
            if !data.is_null() {
                for at in 0..count.min(MAX_INPUTS) {
                    // SAFETY: Windows passes `count` entries at `data`.
                    let entry = unsafe { &*data.add(at as usize) };
                    if let (Some(key), Some(value)) = (bounded(&entry.Key), bounded(&entry.Value)) {
                        inputs.push((key, value));
                    }
                }
            }
            (self.on_activate)(&arguments, inputs);
            Ok(())
        }
    }

    #[implement(IClassFactory)]
    struct Factory {
        on_activate: OnActivate,
    }

    impl IClassFactory_Impl for Factory_Impl {
        fn CreateInstance(
            &self,
            outer: Ref<'_, IUnknown>,
            iid: *const GUID,
            object: *mut *mut core::ffi::c_void,
        ) -> windows::core::Result<()> {
            if object.is_null() || iid.is_null() {
                return Err(E_POINTER.into());
            }
            // SAFETY: checked non-null above; COM expects it cleared first.
            unsafe { *object = std::ptr::null_mut() };
            if outer.is_some() {
                return Err(CLASS_E_NOAGGREGATION.into());
            }
            let activator: INotificationActivationCallback = Activator {
                on_activate: self.on_activate,
            }
            .into();
            // SAFETY: `iid` and `object` come from COM and were checked.
            unsafe { activator.query(iid, object).ok() }
        }

        fn LockServer(&self, _lock: BOOL) -> windows::core::Result<()> {
            Ok(())
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Where Windows finds Zephium to start it for a click while it is closed.
    fn register_server(class_id: &str, exe: &Path) -> windows::core::Result<()> {
        let key = wide(&format!(
            "Software\\Classes\\CLSID\\{class_id}\\LocalServer32"
        ));
        let command = wide(&super::server_command(&exe.to_string_lossy()));
        // SAFETY: both strings are NUL-terminated and outlive the call.
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                PCWSTR(key.as_ptr()),
                PCWSTR::null(),
                REG_SZ.0,
                Some(command.as_ptr().cast()),
                u32::try_from(command.len() * 2).unwrap_or(u32::MAX),
            )
            .ok()
        }
    }

    fn known_folder(id: &GUID) -> Option<PathBuf> {
        // SAFETY: the returned buffer is freed below after copying.
        let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }.ok()?;
        // SAFETY: a valid NUL-terminated string from the shell.
        let text = unsafe { path.to_string() }.ok();
        // SAFETY: allocated by SHGetKnownFolderPath with the COM allocator.
        unsafe { CoTaskMemFree(Some(path.0.cast())) };
        text.map(PathBuf::from)
    }

    /// The Start shortcuts (top level and one folder down) that start `exe`.
    fn shortcuts(exe: &Path) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for root in [&FOLDERID_Programs, &FOLDERID_CommonPrograms]
            .into_iter()
            .filter_map(known_folder)
        {
            let mut folders = vec![root.clone()];
            if let Ok(entries) = std::fs::read_dir(&root) {
                folders.extend(
                    entries
                        .flatten()
                        .map(|entry| entry.path())
                        .filter(|path| path.is_dir())
                        .take(64),
                );
            }
            for folder in folders {
                let Ok(entries) = std::fs::read_dir(&folder) else {
                    continue;
                };
                for path in entries.flatten().map(|entry| entry.path()).take(256) {
                    let is_link = path
                        .extension()
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("lnk"));
                    if is_link && link_target(&path).is_some_and(|target| same_file(&target, exe)) {
                        found.push(path);
                    }
                }
            }
        }
        found
    }

    fn same_file(left: &Path, right: &Path) -> bool {
        match (left.canonicalize(), right.canonicalize()) {
            (Ok(left), Ok(right)) => left == right,
            _ => false,
        }
    }

    fn open_link(path: &Path, mode: windows::Win32::System::Com::STGM) -> Option<IShellLinkW> {
        // SAFETY: plain COM creation and a load by path on this MTA thread.
        unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
            let file: IPersistFile = link.cast().ok()?;
            file.Load(&HSTRING::from(path.as_os_str()), mode).ok()?;
            Some(link)
        }
    }

    fn link_target(path: &Path) -> Option<PathBuf> {
        let link = open_link(path, windows::Win32::System::Com::STGM_READ)?;
        let mut buffer = [0u16; 1024];
        // SAFETY: the buffer outlives the call; no find data is asked for.
        unsafe { link.GetPath(&mut buffer, std::ptr::null_mut(), 0) }.ok()?;
        let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
        let text = String::from_utf16_lossy(&buffer[..end]);
        (!text.is_empty()).then(|| PathBuf::from(text))
    }

    /// The class id a shortcut names as its toast activator, if any.
    fn named_activator(store: &IPropertyStore) -> Option<GUID> {
        // SAFETY: the value is read, copied and cleared here.
        unsafe {
            let mut value: PROPVARIANT = store.GetValue(&TOAST_ACTIVATOR_KEY).ok()?;
            let inner = &value.Anonymous.Anonymous;
            let found = (inner.vt == VT_CLSID && !inner.Anonymous.puuid.is_null())
                .then(|| *inner.Anonymous.puuid);
            let _ = PropVariantClear(&mut value);
            found
        }
    }

    /// Names the activator on the shortcut, unless it already does. A
    /// shortcut Zephium may not write (all users) is left as it is.
    fn name_on_shortcut(path: &Path, class_id: &GUID) -> windows::core::Result<bool> {
        let Some(link) = open_link(path, STGM_READWRITE) else {
            return Ok(false);
        };
        let store: IPropertyStore = link.cast()?;
        if named_activator(&store) == Some(*class_id) {
            return Ok(false);
        }
        // SAFETY: the value is cleared after it is stored.
        unsafe {
            let mut value = InitPropVariantFromCLSID(class_id)?;
            let set = store.SetValue(&TOAST_ACTIVATOR_KEY, &value);
            let _ = PropVariantClear(&mut value);
            set?;
            store.Commit()?;
            let file: IPersistFile = link.cast()?;
            file.Save(PCWSTR::null(), true)?;
        }
        Ok(true)
    }

    /// Serves the activator for the rest of the session and names it where
    /// Windows looks. Runs on its own thread: the class stays registered in
    /// the process MTA, which [`super::super::focus_alerts`] keeps alive.
    pub(crate) fn register(app_id: &str, on_activate: OnActivate) {
        let value = super::class_id_parts(app_id);
        let text = super::class_id_text(value);
        let spawned = std::thread::Builder::new()
            .name("toast-activator".into())
            .spawn(move || {
                // SAFETY: this thread joins the MTA for good; COM is never
                // uninitialized here, so the class object stays served.
                let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
                let class_id = GUID::from_u128(value);
                let factory: IClassFactory = Factory { on_activate }.into();
                // SAFETY: the factory lives as long as the registration.
                let served = unsafe {
                    CoRegisterClassObject(
                        &class_id,
                        &factory,
                        CLSCTX_LOCAL_SERVER,
                        REGCLS_MULTIPLEUSE,
                    )
                };
                if let Err(error) = served {
                    crate::write_diagnostic(format_args!(
                        "notifications: activator not served hr={:#010x}",
                        error.code().0
                    ));
                    return;
                }
                std::mem::forget(factory);
                let Ok(exe) = std::env::current_exe() else {
                    return;
                };
                let registered = register_server(&text, &exe).is_ok();
                let mut named = 0;
                let mut kept = 0;
                for shortcut in shortcuts(&exe) {
                    match name_on_shortcut(&shortcut, &class_id) {
                        Ok(true) => named += 1,
                        Ok(false) => kept += 1,
                        Err(_) => {}
                    }
                }
                crate::write_diagnostic(format_args!(
                    "notifications: activator served registered={registered} named={named} kept={kept}"
                ));
            });
        if spawned.is_err() {
            crate::write_diagnostic(format_args!("notifications: activator thread not started"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_app_id_has_its_own_stable_random_form_class_id() {
        let custom = class_id_parts("app.zephium.custom");
        assert_eq!(custom, class_id_parts("app.zephium.custom"));
        assert_ne!(custom, class_id_parts("app.zephium.dev"));
        let text = class_id_text(custom);
        assert_eq!(text.len(), 38);
        assert!(text.starts_with('{') && text.ends_with('}'));
        // Version 4 and the RFC 4122 variant.
        assert_eq!(&text[15..16], "4");
        assert!(matches!(&text[20..21], "8" | "9" | "a" | "b"));
    }

    #[test]
    fn the_server_command_quotes_the_program() {
        assert_eq!(
            server_command(r"C:\Users\a b\Zephium\zephium-desktop.exe"),
            r#""C:\Users\a b\Zephium\zephium-desktop.exe""#
        );
    }
}
