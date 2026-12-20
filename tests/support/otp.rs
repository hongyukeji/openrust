//! 根据临时测试账户的密钥生成六位确认码。
use hmac::{Hmac, KeyInit, Mac};

pub fn totp(secret: &str, step: u64) -> String {
    let key = data_encoding::BASE32_NOPAD
        .decode(secret.trim_end_matches('=').as_bytes())
        .unwrap();
    let mut mac = Hmac::<sha1::Sha1>::new_from_slice(&key).unwrap();
    mac.update(&step.to_be_bytes());
    let digest = mac.finalize().into_bytes();
    let i = (digest[19] & 15) as usize;
    let value = u32::from_be_bytes(digest[i..i + 4].try_into().unwrap()) & 0x7fff_ffff;
    format!("{:06}", value % 1_000_000)
}
