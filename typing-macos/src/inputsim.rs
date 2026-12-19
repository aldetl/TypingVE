//! Absolute-path dylib loading. The owning worker retains the handle until its last call.
use crate::failure_log::CapsDiagnostic;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    path::Path,
};
use typing_core::{Message, msg};

#[link(name = "System")]
unsafe extern "C" {
    fn dlopen(path: *const c_char, mode: i32) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlclose(handle: *mut c_void) -> i32;
    fn dlerror() -> *const c_char;
}
pub struct InputSim {
    handle: *mut c_void,
    post: unsafe extern "C" fn(u32, u32, u64, usize) -> u32,
    unicode: unsafe extern "C" fn(u32, u32, usize) -> u32,
    caps_get: unsafe extern "C" fn(*mut u32, *mut CapsDiagnostic) -> u32,
    caps_set: unsafe extern "C" fn(u32, *mut CapsDiagnostic) -> u32,
}
impl InputSim {
    pub fn load(path: &Path) -> Result<Self, Message> {
        use std::os::unix::ffi::OsStrExt;
        let path = path.canonicalize().map_err(|e| {
            msg!(
                "mac.inputsim.locate",
                "Cannot locate bundled InputSim: {error}",
                error = e.to_string()
            )
        })?;
        let name =
            CString::new(path.as_os_str().as_bytes()).map_err(|e| Message::from(e.to_string()))?;
        // SAFETY: Absolute path is NUL-terminated; the handle owns a matching native C export.
        unsafe {
            let handle = dlopen(name.as_ptr(), 2); // RTLD_NOW, local symbol visibility
            if handle.is_null() {
                return Err(msg!(
                    "mac.inputsim.load",
                    "Cannot load InputSim: {error}",
                    error = last_error()
                ));
            }
            let symbol = dlsym(handle, c"post_macos_key_v3".as_ptr());
            if symbol.is_null() {
                let error = last_error();
                dlclose(handle);
                return Err(msg!(
                    "mac.inputsim.load",
                    "Cannot load InputSim: {error}",
                    error = error
                ));
            }
            let unicode = dlsym(handle, c"post_macos_unicode_v1".as_ptr());
            if unicode.is_null() {
                dlclose(handle);
                return Err("Bundled InputSim lacks Unicode posting.".into());
            }
            let caps_get = dlsym(handle, c"get_macos_caps_lock_v2".as_ptr());
            let caps_set = dlsym(handle, c"set_macos_caps_lock_v2".as_ptr());
            if caps_get.is_null() || caps_set.is_null() {
                dlclose(handle);
                return Err("Bundled InputSim lacks Caps Lock state control.".into());
            }
            Ok(Self {
                handle,
                unicode: std::mem::transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(u32, u32, usize) -> u32,
                >(unicode),
                caps_get: std::mem::transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(*mut u32, *mut CapsDiagnostic) -> u32,
                >(caps_get),
                caps_set: std::mem::transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(u32, *mut CapsDiagnostic) -> u32,
                >(caps_set),
                post: std::mem::transmute::<
                    *mut c_void,
                    unsafe extern "C" fn(u32, u32, u64, usize) -> u32,
                >(symbol),
            })
        }
    }
    pub fn unicode(&self, character: char, down: bool, tag: usize) -> Result<(), Message> {
        // SAFETY: The versioned scalar interface retains no caller pointers.
        let result = unsafe { (self.unicode)(character as u32, if down { 1 } else { 2 }, tag) };
        if result == 6 {
            Ok(())
        } else {
            if !matches!(result, 3 | 5) {
                return Err(msg!(
                    "mac.output.unicode_unexpected",
                    "Unexpected native output interface result {result}.",
                    result = result
                ));
            }
            Err(msg!(
                "mac.output.unicode_failed",
                "InputSim Unicode posting failed (result {result}).",
                result = result
            ))
        }
    }
    pub fn caps_get(&self) -> Result<bool, Message> {
        let mut value = 0;
        let mut diagnostic = CapsDiagnostic::default();
        let result = unsafe { (self.caps_get)(&mut value, &mut diagnostic) };
        if result == 7 {
            Ok(value != 0)
        } else {
            crate::failure_log::caps("get", result, diagnostic);
            if !matches!(result, 3 | 5) {
                return Err(msg!(
                    "mac.caps.unexpected",
                    "Unexpected Caps Lock interface result {result}.",
                    result = result
                ));
            }
            Err(msg!(
                "mac.caps.control",
                "Cannot read or preserve Caps Lock state. Check input access, then Enable again."
            ))
        }
    }
    pub fn caps_set(&self, value: bool) -> Result<(), Message> {
        let mut diagnostic = CapsDiagnostic::default();
        let result = unsafe { (self.caps_set)(value as u32, &mut diagnostic) };
        if result == 7 {
            Ok(())
        } else {
            crate::failure_log::caps("set", result, diagnostic);
            if !matches!(result, 3 | 5) {
                return Err(msg!(
                    "mac.caps.unexpected",
                    "Unexpected Caps Lock interface result {result}.",
                    result = result
                ));
            }
            Err(msg!(
                "mac.caps.control",
                "Cannot read or preserve Caps Lock state. Check input access, then Enable again."
            ))
        }
    }
    pub fn post(&self, key: u16, down: bool, flags: u64, tag: usize) -> Result<(), Message> {
        // SAFETY: Signature was resolved from the versioned InputSim C interface.
        let result = unsafe { (self.post)(key as u32, if down { 1 } else { 2 }, flags, tag) };
        if result == 6 {
            Ok(())
        } else {
            if !matches!(result, 3 | 5) {
                return Err(msg!(
                    "mac.inputsim.unexpected",
                    "Unexpected native output interface result {result}.",
                    result = result
                ));
            }
            Err(msg!(
                "mac.inputsim.post",
                "InputSim did not request {direction} for key {key} (result {result}).",
                direction = if down {
                    msg!("mac.key.down", "down")
                } else {
                    msg!("mac.key.up", "up")
                },
                key = key,
                result = result
            ))
        }
    }
}
fn last_error() -> Message {
    // SAFETY: dlerror returns a thread-local NUL-terminated diagnostic, copied before another call.
    unsafe {
        let error = dlerror();
        if error.is_null() {
            msg!(
                "mac.message.cannot_load_the_bundled_inputsim_interface",
                "Cannot load the bundled InputSim interface"
            )
        } else {
            CStr::from_ptr(error).to_string_lossy().into_owned().into()
        }
    }
}
impl Drop for InputSim {
    fn drop(&mut self) {
        unsafe {
            dlclose(self.handle);
        }
    }
}

// dlopen handles and the stateless C entry points may move between threads.
// Caps Lock read/modify/write is serialized by the caller's Control mutex.
unsafe impl Send for InputSim {}

#[cfg(test)]
impl InputSim {
    pub(crate) fn caps_fixture(
        get: unsafe extern "C" fn(*mut u32, *mut CapsDiagnostic) -> u32,
        set: unsafe extern "C" fn(u32, *mut CapsDiagnostic) -> u32,
    ) -> Self {
        unsafe extern "C" fn unused_post(_: u32, _: u32, _: u64, _: usize) -> u32 {
            1
        }
        unsafe extern "C" fn unused_unicode(_: u32, _: u32, _: usize) -> u32 {
            1
        }
        // Own a real loader reference for Drop; fixture calls never invoke native key APIs.
        let handle = unsafe { dlopen(std::ptr::null(), 2) };
        assert!(!handle.is_null());
        Self {
            handle,
            post: unused_post,
            unicode: unused_unicode,
            caps_get: get,
            caps_set: set,
        }
    }
}
