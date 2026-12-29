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

// Router accounts are JSON pairs. This account uses a separate Keychain service.
pub const CATALOG_ACCOUNT: &CStr = c"rustam26/AKeenetic";

pub fn validate_token(token: &str) -> Result<(), String> {
    if token.is_empty() || token.len() > 1024 || !token.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(tr!(
            "Введите токен GitHub без пробелов.",
            "Enter a GitHub token without spaces."
        )
        .into());
    }
    Ok(())
}

pub fn catalog_token(body: serde_json::Value) -> Result<serde_json::Value, String> {
    match body["action"].as_str() {
        Some("save") => {
            let token = crate::text(&body, "token");
            validate_token(token)?;
            save(CATALOG_ACCOUNT, token)?;
        }
        Some("remove") => {
            if exists(CATALOG_ACCOUNT)? {
                forget(CATALOG_ACCOUNT)?;
            }
        }
        Some("status") => {}
        _ => return Err(tr!("Неизвестное действие.", "Unknown action.").into()),
    }
    Ok(serde_json::json!({"saved":exists(CATALOG_ACCOUNT)?}))
}

#[cfg(test)]
mod tests {
    #[test]
    fn catalog_token_rejects_blank_and_multiline_input() {
        for value in ["", "   ", "one\ntwo", "a b"] {
            assert!(super::validate_token(value).is_err());
        }
        assert!(super::validate_token("fixture_token").is_ok());
    }
}
