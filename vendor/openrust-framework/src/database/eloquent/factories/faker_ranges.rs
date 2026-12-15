use std::ops::{Bound, RangeBounds};

use super::Faker;
use crate::numeric::Decimal;

mod private {
    pub trait Sealed {}
}

/// 支持按范围生成的整数类型。
pub trait FakeInteger: Copy + private::Sealed {
    #[doc(hidden)]
    const MIN: i128;
    #[doc(hidden)]
    const MAX: i128;
    #[doc(hidden)]
    fn to_wide(self) -> i128;
    #[doc(hidden)]
    fn from_wide(value: i128) -> Self;
}

macro_rules! integers {
    ($($ty:ty),+) => { $(
        impl private::Sealed for $ty {}

        impl FakeInteger for $ty {
            const MIN: i128 = <$ty>::MIN as i128;
            const MAX: i128 = <$ty>::MAX as i128;

            fn to_wide(self) -> i128 {
                i128::from(self)
            }

            fn from_wide(value: i128) -> Self {
                Self::try_from(value).expect("随机值应在目标整数范围内")
            }
        }
    )+ };
}

integers!(i8, i16, i32, i64, u8, u16, u32, u64);

impl Faker {
    pub(super) fn integer_bounds<T: FakeInteger>(range: impl RangeBounds<T>) -> (i128, i128) {
        let low = match range.start_bound() {
            Bound::Included(n) => n.to_wide(),
            Bound::Excluded(n) => n.to_wide() + 1,
            Bound::Unbounded => T::MIN,
        };
        let high = match range.end_bound() {
            Bound::Included(n) => n.to_wide(),
            Bound::Excluded(n) => n.to_wide() - 1,
            Bound::Unbounded => T::MAX,
        };
        (low, high)
    }

    pub fn number<T: FakeInteger>(&self, range: impl RangeBounds<T>) -> T {
        let (low, high) = Self::integer_bounds(range);
        assert!(low <= high, "整数范围不能为空");
        T::from_wide(self.random.i128(low..=high))
    }

    /// 在整数端点间按指定小数位数采样，排除端点时只移动一个最小刻度。
    pub fn decimal(&self, range: impl RangeBounds<i64>, scale: u8) -> Decimal {
        assert!(scale <= 18, "小数位数不能超过 18");
        let factor = 10_i128.pow(u32::from(scale));
        let low = match range.start_bound() {
            Bound::Included(&n) => i128::from(n) * factor,
            Bound::Excluded(&n) => i128::from(n) * factor + 1,
            Bound::Unbounded => panic!("定点小数需要下界"),
        };
        let high = match range.end_bound() {
            Bound::Included(&n) => i128::from(n) * factor,
            Bound::Excluded(&n) => i128::from(n) * factor - 1,
            Bound::Unbounded => panic!("定点小数需要上界"),
        };
        assert!(low <= high, "定点小数范围不能为空");
        let value = self.random.i128(low..=high);
        Decimal::from_bigdecimal(bigdecimal::BigDecimal::new(value.into(), i64::from(scale)))
    }

    pub fn float(&self, range: impl RangeBounds<f64>) -> f64 {
        let low = match range.start_bound() {
            Bound::Included(&n) => n,
            Bound::Excluded(&n) if n.is_finite() => n.next_up(),
            _ => panic!("浮点数需要有限的下界"),
        };
        let high = match range.end_bound() {
            Bound::Included(&n) => n,
            Bound::Excluded(&n) if n.is_finite() => n.next_down(),
            _ => panic!("浮点数需要有限的上界"),
        };
        assert!(
            low.is_finite() && high.is_finite() && low <= high,
            "浮点数范围无效"
        );
        let fraction = self.random.f64();
        // 端点异号时直接相减可能溢出。
        let value = if low < 0.0 && high > 0.0 {
            low * (1.0 - fraction) + high * fraction
        } else {
            low + (high - low) * fraction
        };
        value.clamp(low, high)
    }

    pub fn pick<'a, T>(&self, items: &'a [T]) -> &'a T {
        assert!(!items.is_empty(), "候选列表不能为空");
        &items[self.random.usize(..items.len())]
    }

    pub fn alphanumeric(&self, length: usize) -> String {
        const CHARS: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
        (0..length)
            .map(|_| char::from(self.random.sample(CHARS)))
            .collect()
    }

    pub fn postal_code(&self) -> String {
        self.postcode()
    }
}
