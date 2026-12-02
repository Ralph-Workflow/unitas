use std::collections::BTreeMap;
use std::sync::Mutex;

use super::{test_read_path_buffer, test_write_path_buffer, unitas_runtime_path_buffer};
use crate::localization::{LocalizationArgs, LocalizationDatabase};

static DATABASES: Mutex<BTreeMap<u64, LocalizationDatabase>> = Mutex::new(BTreeMap::new());

fn valid_handle(handle: u64) -> bool {
    handle != 0 && unitas_runtime_path_buffer(handle, 1) != 0
}

fn database_for(handle: u64) -> Option<LocalizationDatabase> {
    let guard = DATABASES.lock().unwrap_or_else(|error| error.into_inner());
    guard.get(&handle).cloned()
}

fn with_database<T>(handle: u64, action: impl FnOnce(&mut LocalizationDatabase) -> T) -> Option<T> {
    let mut guard = DATABASES.lock().unwrap_or_else(|error| error.into_inner());
    let database = guard.get_mut(&handle)?;
    Some(action(database))
}

fn install_database(handle: u64, database: LocalizationDatabase) {
    let mut guard = DATABASES.lock().unwrap_or_else(|error| error.into_inner());
    guard.insert(handle, database);
}

fn read_blob(handle: u64, length: u64) -> Result<Vec<u8>, i32> {
    let Ok(len) = usize::try_from(length) else {
        return Err(-2);
    };
    if len == 0 {
        return Err(-2);
    }
    let mut raw = vec![0u8; len];
    test_read_path_buffer(handle, &mut raw).map_err(|_| -2)?;
    Ok(raw)
}

fn write_result(handle: u64, text: &str) -> i64 {
    let bytes = text.as_bytes();
    if bytes.is_empty() {
        return 0;
    }
    let capacity = bytes.len() as u64;
    if unitas_runtime_path_buffer(handle, capacity) == 0 {
        return -2;
    }
    if test_write_path_buffer(handle, bytes).is_err() {
        return -2;
    }
    bytes.len() as i64
}

fn split_blob(raw: &[u8]) -> Result<(String, String, String), i32> {
    let text = std::str::from_utf8(raw).map_err(|_| -3)?;
    let mut parts = text.splitn(3, '\0');
    let first = parts.next().unwrap_or_default().to_string();
    let second = parts.next().unwrap_or_default().to_string();
    let rest = parts.next().unwrap_or_default().to_string();
    Ok((first, second, rest))
}

ffi_export! {
pub extern "C" fn unitas_runtime_localization_load_bundle(
    handle: u64,
    blob_ptr: u64,
    blob_len: u64,
) -> i32 {
    if !valid_handle(handle) || blob_ptr == 0 {
        return -1;
    }
    let raw = match read_blob(handle, blob_len) {
        Ok(raw) => raw,
        Err(code) => return code,
    };
    let text = match std::str::from_utf8(&raw) {
        Ok(text) => text,
        Err(_) => return -3,
    };
    match LocalizationDatabase::from_bundle_text(text) {
        Ok(database) => {
            install_database(handle, database);
            0
        }
        Err(_) => -4,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_localization_set_locale(
    handle: u64,
    blob_ptr: u64,
    blob_len: u64,
) -> i32 {
    if !valid_handle(handle) || blob_ptr == 0 {
        return -1;
    }
    let raw = match read_blob(handle, blob_len) {
        Ok(raw) => raw,
        Err(code) => return code,
    };
    let locale = match std::str::from_utf8(&raw) {
        Ok(text) => text.trim().to_string(),
        Err(_) => return -3,
    };
    if locale.is_empty() {
        return -2;
    }
    match with_database(handle, |database| database.set_selected_locale(&locale)) {
        Some(true) => 0,
        Some(false) => -5,
        None => -6,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_localization_get_locale(handle: u64) -> i64 {
    if !valid_handle(handle) {
        return -1;
    }
    let Some(database) = database_for(handle) else {
        return -6;
    };
    let locale = database.selected_locale().unwrap_or_default().to_string();
    write_result(handle, &locale)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_localization_get_localized_string(
    handle: u64,
    blob_ptr: u64,
    blob_len: u64,
) -> i64 {
    if !valid_handle(handle) || blob_ptr == 0 {
        return -1;
    }
    let raw = match read_blob(handle, blob_len) {
        Ok(raw) => raw,
        Err(code) => return i64::from(code),
    };
    let (table, key, rest) = match split_blob(&raw) {
        Ok(parts) => parts,
        Err(code) => return i64::from(code),
    };
    let Some(database) = database_for(handle) else {
        return -6;
    };
    let args = LocalizationArgs::parse(&rest);
    match database.localized_string(&table, &key, &args) {
        Some(text) => write_result(handle, &text),
        None => -7,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_localization_format_string(
    handle: u64,
    blob_ptr: u64,
    blob_len: u64,
) -> i64 {
    if !valid_handle(handle) || blob_ptr == 0 {
        return -1;
    }
    let raw = match read_blob(handle, blob_len) {
        Ok(raw) => raw,
        Err(code) => return i64::from(code),
    };
    let (template, _, rest) = match split_blob(&raw) {
        Ok(parts) => parts,
        Err(code) => return i64::from(code),
    };
    let Some(database) = database_for(handle) else {
        return -6;
    };
    let args = LocalizationArgs::parse(&rest);
    let text = database.format(&template, &args);
    write_result(handle, &text)
}
}
