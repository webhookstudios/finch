//! The door between Android and Finch's shared code. Kotlin calls one function with a method
//! name and a small JSON object, and gets `{"ok": …}` or `{"err": "…"}` back. Everything here
//! may block (files, network), so Kotlin calls it off the main thread.

mod api;
mod core;
mod fetch;
mod keep;
mod lists;

use std::panic::{AssertUnwindSafe, catch_unwind};

use jni::JNIEnv;
use jni::objects::{JClass, JString};
use jni::sys::jstring;
use serde_json::{Value, json};

/// Runs one method and wraps its answer. Public so tests can use it without Android.
pub fn call(method: &str, args: &str) -> String {
    let args: Value = serde_json::from_str(args).unwrap_or(Value::Null);
    let out = catch_unwind(AssertUnwindSafe(|| api::run(method, &args)));
    match out {
        Ok(Ok(v)) => json!({ "ok": v }),
        Ok(Err(e)) => json!({ "err": e }),
        Err(_) => json!({ "err": "Something went wrong inside Finch." }),
    }
    .to_string()
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_webhookstudios_finch_core_Native_call<'a>(
    mut env: JNIEnv<'a>,
    _class: JClass<'a>,
    method: JString<'a>,
    args: JString<'a>,
) -> jstring {
    let method: String = env.get_string(&method).map(Into::into).unwrap_or_default();
    let args: String = env.get_string(&args).map(Into::into).unwrap_or_default();
    match env.new_string(call(&method, &args)) {
        Ok(s) => s.into_raw(),
        Err(_) => std::ptr::null_mut(),
    }
}
