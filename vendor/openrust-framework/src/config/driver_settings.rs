use std::{
    any::{Any, type_name},
    fmt,
    sync::Arc,
};

/// 进程内驱动参数。克隆保留实例身份，不在调试信息中输出参数内容。
#[derive(Clone)]
pub struct DriverSettings {
    value: Arc<dyn Any + Send + Sync>,
    name: &'static str,
}

impl DriverSettings {
    pub(crate) fn new<T: fmt::Debug + Send + Sync + 'static>(value: T) -> Self {
        Self {
            value: Arc::new(value),
            name: type_name::<T>(),
        }
    }

    pub fn downcast<T: 'static>(
        settings: Option<&Self>,
        owner: impl fmt::Display,
    ) -> crate::Result<&T> {
        let expected = type_name::<T>();
        let settings =
            settings.ok_or_else(|| crate::fail(format!("{owner} 缺少 {expected} 配置")))?;
        settings.value.downcast_ref().ok_or_else(|| {
            crate::fail(format!(
                "{owner} 的配置类型为 {}，期望 {expected}",
                settings.name
            ))
        })
    }
}

impl fmt::Debug for DriverSettings {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("DriverSettings").field(&self.name).finish()
    }
}

impl PartialEq for DriverSettings {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.value, &other.value)
    }
}

impl Eq for DriverSettings {}

pub(super) fn reject_runtime<S: serde::Serializer>(
    _: &Option<DriverSettings>,
    _: S,
) -> Result<S::Ok, S::Error> {
    Err(serde::ser::Error::custom("进程内驱动参数不能写入配置缓存"))
}
