//! 上传校验只读取文件头，不依赖图片转换驱动。
#[path = "image/directory_dimensions.rs"]
mod directory_dimensions;
#[path = "image/legacy_dimensions.rs"]
mod legacy_dimensions;

/// Reads image metadata without decoding pixels or applying EXIF orientation.
/// 读取已编码图片的宽高，无需解码像素。
pub fn encoded_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    match bytes.first_chunk::<4>()? {
        b"II*\0" => return directory_dimensions::tiff(bytes, true),
        b"MM\0*" => return directory_dimensions::tiff(bytes, false),
        b"\0\0\x01\0" => return directory_dimensions::ico(bytes),
        b"FORM" => return legacy_dimensions::iff(bytes),
        _ if bytes.starts_with(b"FWS") => return legacy_dimensions::swf(bytes),
        _ if bytes.starts_with(b"CWS") => return legacy_dimensions::swc(bytes),
        _ if bytes.starts_with(b"\xff\x4f\xff") => return directory_dimensions::jpeg2000(bytes),
        _ if bytes.starts_with(b"8BP") => return directory_dimensions::psd(bytes),
        _ if bytes.starts_with(b"\0\0\0\x0cjP  \r\n\x87\n") => {
            return directory_dimensions::jp2(&bytes[12..]);
        }
        _ => {}
    }
    let dimensions = imagesize::blob_size(bytes)
        .ok()
        .and_then(|size| {
            Some((
                u32::try_from(size.width).ok()?,
                u32::try_from(size.height).ok()?,
            ))
        })
        .or_else(|| legacy_dimensions::wbmp(bytes))
        .or_else(|| legacy_dimensions::xbm(bytes))?;
    (dimensions.0 > 0 && dimensions.1 > 0).then_some(dimensions)
}
