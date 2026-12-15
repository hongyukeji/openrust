//! The handful of C type aliases and errno values rav1d needs, so the `libc` crate is not required.

pub type PtrDiff = isize;
pub type IntPtr = isize;
pub type UIntPtr = usize;
pub type Offset = i64;

pub use self::{IntPtr as intptr_t, Offset as off_t, PtrDiff as ptrdiff_t, UIntPtr as uintptr_t};

pub const ENOENT: i32 = 2;
pub const EAGAIN: i32 = 11;
pub const ENOMEM: i32 = 12;
pub const EINVAL: i32 = 22;
pub const ERANGE: i32 = 34;
pub const ENOPROTOOPT: i32 = 92;
