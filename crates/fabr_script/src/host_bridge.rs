//! FFI host bridge shared by the Rust plugin and C# hosts: converts C ABI values and
//! executes ops against the runtime.

use std::cell::RefCell;
use std::ffi::c_void;

use crate::plugin::{FabrHost, FabrVal, KIND_BOOL, KIND_HANDLE, KIND_NUM, KIND_STR, KIND_VEC3};
use crate::runtime::{Op, Runtime};
use crate::value::Value;

pub(crate) struct HostData {
    pub(crate) runtime: Runtime,
    pub(crate) out_str: RefCell<Vec<u8>>,
}

pub(crate) fn make_host(data: &HostData) -> FabrHost {
    FabrHost {
        userdata: (data as *const HostData).cast_mut().cast(),
        call: host_call,
    }
}

fn convert_in(v: &FabrVal) -> Value {
    match v.kind {
        KIND_BOOL => Value::Bool(v.num != 0.0),
        KIND_NUM => Value::Num(v.num),
        KIND_VEC3 => Value::Vec3([v.x as f32, v.y as f32, v.z as f32]),
        KIND_HANDLE => Value::Handle(v.num as u64),
        KIND_STR => {
            let bytes = if v.ptr.is_null() || v.len == 0 {
                &[][..]
            } else {
                unsafe { std::slice::from_raw_parts(v.ptr, v.len as usize) }
            };
            Value::Str(String::from_utf8_lossy(bytes).into_owned())
        }
        _ => Value::Nil,
    }
}

fn convert_out(data: &HostData, value: &Value) -> FabrVal {
    let mut out = FabrVal::nil();
    match value {
        Value::Nil => {}
        Value::Bool(b) => {
            out.kind = KIND_BOOL;
            out.num = if *b { 1.0 } else { 0.0 };
        }
        Value::Num(n) => {
            out.kind = KIND_NUM;
            out.num = *n;
        }
        Value::Vec3([x, y, z]) => {
            out.kind = KIND_VEC3;
            out.x = f64::from(*x);
            out.y = f64::from(*y);
            out.z = f64::from(*z);
        }
        Value::Handle(h) => {
            out.kind = KIND_HANDLE;
            out.num = *h as f64;
        }
        Value::Str(s) => {
            let mut buf = data.out_str.borrow_mut();
            buf.clear();
            buf.extend_from_slice(s.as_bytes());
            out.kind = KIND_STR;
            out.ptr = buf.as_ptr();
            out.len = buf.len() as u32;
        }
    }
    out
}

unsafe extern "C" fn host_call(
    userdata: *mut c_void,
    op: u32,
    args: *const FabrVal,
    argc: u32,
    out: *mut FabrVal,
) -> i32 {
    let data = unsafe { &*(userdata as *const HostData) };
    let mut values = Vec::with_capacity(argc as usize);
    if !args.is_null() {
        let slice = unsafe { std::slice::from_raw_parts(args, argc as usize) };
        values.extend(slice.iter().map(convert_in));
    }
    let Some(op) = Op::from_code(op) else {
        return 1;
    };
    match data.runtime.execute(op, &values) {
        Ok(value) => {
            if !out.is_null() {
                unsafe { *out = convert_out(data, &value) };
            }
            0
        }
        Err(err) => {
            let _ = data
                .runtime
                .execute(Op::Log, &[Value::Str(format!("[op error] {err}"))]);
            1
        }
    }
}
