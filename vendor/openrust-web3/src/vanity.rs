use alloy::primitives::Address;
use serde::{Deserialize, Serialize};

use crate::{Error, invalid};

#[derive(Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rule {
    pub prefix: String,
    pub suffix: String,
    pub exclude_middle: String,
}

pub struct Matcher {
    prefix: Vec<u8>,
    suffix: Vec<u8>,
    excluded: u16,
}

impl Rule {
    pub fn compile(&self) -> Result<Matcher, Error> {
        let prefix = digits(&self.prefix)?;
        let suffix = digits(&self.suffix)?;
        let excluded = digits(&self.exclude_middle)?
            .into_iter()
            .fold(0, |mask, digit| mask | (1 << digit));
        let fixed = prefix.len() + suffix.len();
        if fixed > 40 || (fixed < 40 && excluded == u16::MAX) {
            return Err(invalid("靓号规则无法命中"));
        }
        if fixed == 0 && excluded == 0 {
            return Err(invalid("靓号规则需要有效的匹配条件"));
        }
        Ok(Matcher {
            prefix,
            suffix,
            excluded,
        })
    }
}

fn digits(value: &str) -> Result<Vec<u8>, Error> {
    value
        .bytes()
        .map(|byte| match byte {
            b'0'..=b'9' => Ok(byte - b'0'),
            b'a'..=b'f' => Ok(byte - b'a' + 10),
            b'A'..=b'F' => Ok(byte - b'A' + 10),
            _ => Err(invalid("规则仅接受十六进制字符")),
        })
        .collect()
}

impl Matcher {
    pub fn probability(&self) -> f64 {
        let fixed = (self.prefix.len() + self.suffix.len()) as i32;
        16_f64.powi(-fixed) * (1.0 - f64::from(self.excluded.count_ones()) / 16.0).powi(40 - fixed)
    }

    pub fn matches(&self, address: Address) -> bool {
        let bytes = address.as_slice();
        let digit = |index: usize| {
            let byte = bytes[index / 2];
            if index.is_multiple_of(2) {
                byte >> 4
            } else {
                byte & 15
            }
        };
        let middle_end = 40 - self.suffix.len();
        self.prefix
            .iter()
            .copied()
            .eq((0..self.prefix.len()).map(digit))
            && self.suffix.iter().copied().eq((middle_end..40).map(digit))
            && (self.excluded == 0
                || (self.prefix.len()..middle_end)
                    .all(|index| self.excluded & (1 << digit(index)) == 0))
    }
}
