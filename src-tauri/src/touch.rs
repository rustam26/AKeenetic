use std::ffi::{CStr, CString, c_char};

unsafe extern "C" {
    fn ak_available() -> bool;
    fn ak_exists(account: *const c_char) -> i32;
    fn ak_save(account: *const c_char, password: *const c_char, english: bool) -> i32;
    fn ak_read(account: *const c_char, out: *mut *mut c_char, english: bool) -> i32;
    fn ak_forget(account: *const c_char) -> i32;
    fn free(ptr: *mut std::ffi::c_void);
}

fn check(code: i32) -> Result<(), String> {
    match code {
        0 => Ok(()),
        -128 => Err(tr!(
            "Touch ID не подтверждён. Можно войти по паролю.",
            "Touch ID was not confirmed. You can sign in with your password."
        )
        .into()),
        -25300 => Err(tr!(
            "Пароль не найден в Связке ключей.",
            "Password not found in Keychain."
        )
        .into()),
        _ => Err(tr_fmt!(
            "Связка ключей недоступна (код {code}).",
            "Keychain unavailable (code {code})."
        )),
    }
}

pub fn available() -> bool {
    unsafe { ak_available() }
}

pub fn exists(account: &CStr) -> Result<bool, String> {
    match unsafe { ak_exists(account.as_ptr()) } {
        -25300 => Ok(false),
        status => check(status).map(|_| true),
    }
}

pub fn save(account: &CStr, password: &str) -> Result<(), String> {
    if password.is_empty() {
        return Err(tr!(
            "Пустой пароль нельзя сохранить.",
            "Cannot save an empty password."
        )
        .into());
    }
    let password = CString::new(password).map_err(|_| {
        tr!(
            "Недопустимый символ в пароле.",
            "Invalid character in password."
        )
    })?;
    check(unsafe {
        ak_save(
            account.as_ptr(),
            password.as_ptr(),
            crate::locale::english(),
        )
    })
}

pub fn read(account: &CStr) -> Result<String, String> {
    let mut ptr = std::ptr::null_mut();
    // ak_read returns an owned, NUL-terminated strndup buffer only on success.
    unsafe {
        check(ak_read(
            account.as_ptr(),
            &mut ptr,
            crate::locale::english(),
        ))?;
        let value = CStr::from_ptr(ptr).to_str().map(str::to_owned);
        free(ptr.cast());
        value.map_err(|_| {
            tr!(
                "Не удалось прочитать пароль.",
                "Could not read the password."
            )
            .into()
        })
    }
}

pub fn forget(account: &CStr) -> Result<(), String> {
    check(unsafe { ak_forget(account.as_ptr()) })
}
