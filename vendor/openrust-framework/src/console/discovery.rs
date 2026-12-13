use super::{Application, ConsoleError};

#[doc(hidden)]
pub struct __CommandRegistration {
    pub crate_name: &'static str,
    pub name: fn() -> &'static str,
    pub register: fn(&mut Application) -> Result<(), ConsoleError>,
}

inventory::collect!(__CommandRegistration);

pub(crate) fn discover_commands(
    artisan: &mut Application,
    crates: &[String],
) -> Result<(), ConsoleError> {
    let mut entries: Vec<_> = inventory::iter::<__CommandRegistration>
        .into_iter()
        .filter_map(|entry| {
            let index = crates.iter().position(|name| name == entry.crate_name)?;
            Some((index, entry))
        })
        .collect();
    entries.sort_unstable_by_key(|(index, entry)| (*index, (entry.name)()));
    for (_, entry) in entries {
        (entry.register)(artisan)?;
    }
    Ok(())
}

#[doc(hidden)]
pub trait __CommandResult {
    fn into_exit_code(self) -> Result<i32, ConsoleError>;
}

impl __CommandResult for () {
    fn into_exit_code(self) -> Result<i32, ConsoleError> {
        Ok(0)
    }
}

impl __CommandResult for u8 {
    fn into_exit_code(self) -> Result<i32, ConsoleError> {
        Ok(i32::from(self))
    }
}

impl<T, E> __CommandResult for Result<T, E>
where
    T: __CommandResult,
    E: Into<Box<dyn std::error::Error + Send + Sync>>,
{
    fn into_exit_code(self) -> Result<i32, ConsoleError> {
        self.map_err(|error| {
            let error = error.into();
            match error.downcast::<ConsoleError>() {
                Ok(error) => *error,
                Err(error) => ConsoleError(super::ConsoleFailure::Source(error.into())),
            }
        })?
        .into_exit_code()
    }
}
