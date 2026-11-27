use std::{fs::File, io, os::windows::io::AsRawHandle, ptr};

use cap_std::fs::{OpenOptions, OpenOptionsExt as _};
use windows_sys::Win32::{
    Foundation::{GENERIC_WRITE, LocalFree},
    Security::{
        ACE_HEADER, ACL,
        Authorization::{
            ConvertStringSecurityDescriptorToSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1,
            SE_FILE_OBJECT, SetSecurityInfo,
        },
        DACL_SECURITY_INFORMATION, GetAce, GetSecurityDescriptorDacl,
        PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    },
    Storage::FileSystem::WRITE_DAC,
};

struct Descriptor(PSECURITY_DESCRIPTOR);

impl Drop for Descriptor {
    fn drop(&mut self) {
        // SAFETY: 描述符来自 Win32 的本地堆分配，且只释放一次。
        unsafe { LocalFree(self.0) };
    }
}

fn private_descriptor() -> io::Result<Descriptor> {
    // 文件所有者与 SYSTEM 拥有文件访问权限，禁止从父目录继承访问项。
    let sddl: Vec<_> = "D:P(A;;0x1f01ff;;;OW)(A;;0x1f01ff;;;SY)"
        .encode_utf16()
        .chain([0])
        .collect();
    let mut descriptor = ptr::null_mut();
    // SAFETY: 字符串以 NUL 结尾，输出指针在整个调用中有效。
    let success = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            ptr::null_mut(),
        )
    };
    if success == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Descriptor(descriptor))
}

impl Descriptor {
    fn dacl(&self) -> io::Result<*mut ACL> {
        let mut present = 0;
        let mut acl = ptr::null_mut();
        let mut defaulted = 0;
        // SAFETY: 描述符保持存活，所有输出参数均有效。
        let success =
            unsafe { GetSecurityDescriptorDacl(self.0, &mut present, &mut acl, &mut defaulted) };
        if success == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(acl)
    }
}

pub(super) fn allow_dacl_write(options: &mut OpenOptions) {
    options.access_mode(GENERIC_WRITE | WRITE_DAC);
}

pub(super) fn make_private(file: &File) -> io::Result<()> {
    let descriptor = private_descriptor()?;
    let acl = descriptor.dacl()?;
    if acl.is_null() {
        return Err(io::ErrorKind::InvalidData.into());
    }
    // SAFETY: 文件句柄和 ACL 在调用期间均有效。
    let status = unsafe {
        SetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            acl,
            ptr::null(),
        )
    };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

pub(super) fn is_private(file: &File) -> io::Result<bool> {
    let mut descriptor = ptr::null_mut();
    // SAFETY: 文件句柄和描述符输出参数在调用期间均有效。
    let status = unsafe {
        GetSecurityInfo(
            file.as_raw_handle(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            ptr::null_mut(),
            &mut descriptor,
        )
    };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let descriptor = Descriptor(descriptor);
    let expected = private_descriptor()?;
    let actual_acl = descriptor.dacl()?;
    let expected_acl = expected.dacl()?;
    if actual_acl.is_null() || expected_acl.is_null() {
        return Ok(false);
    }
    // SAFETY: 两个 ACL 由 Windows 验证并属于仍存活的描述符。
    unsafe {
        if (*actual_acl).AceCount != (*expected_acl).AceCount {
            return Ok(false);
        }
        for index in 0..u32::from((*expected_acl).AceCount) {
            let mut actual = ptr::null_mut();
            let mut expected = ptr::null_mut();
            if GetAce(actual_acl, index, &mut actual) == 0
                || GetAce(expected_acl, index, &mut expected) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let size = (*actual.cast::<ACE_HEADER>()).AceSize;
            if size != (*expected.cast::<ACE_HEADER>()).AceSize
                || std::slice::from_raw_parts(actual.cast::<u8>(), usize::from(size))
                    != std::slice::from_raw_parts(expected.cast::<u8>(), usize::from(size))
            {
                return Ok(false);
            }
        }
    }
    Ok(true)
}
