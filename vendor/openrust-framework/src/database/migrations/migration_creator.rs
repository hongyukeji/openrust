use crate::console::generator_command::Stub;

use std::{
    fs::{self, OpenOptions},
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::LazyLock,
};

/// Creates a timestamped migration from a Rust stub.
pub struct MigrationCreator;

impl MigrationCreator {
    pub fn create(
        &self,
        name: &str,
        directory: &Path,
        table: Option<&str>,
        create: bool,
    ) -> io::Result<PathBuf> {
        self.create_with_body(name, directory, table, create, None)
    }

    pub(crate) fn create_with_body(
        &self,
        name: &str,
        directory: &Path,
        table: Option<&str>,
        create: bool,
        body: Option<(&str, &str)>,
    ) -> io::Result<PathBuf> {
        self.create_from_stubs(name, directory, table, create, body, None)
    }

    pub(crate) fn create_from_stubs(
        &self,
        name: &str,
        directory: &Path,
        table: Option<&str>,
        create: bool,
        body: Option<(&str, &str)>,
        root: Option<&Path>,
    ) -> io::Result<PathBuf> {
        let name = migration_name(name)?;
        let inferred_create = name
            .strip_prefix("create_")
            .map(strip_table_suffix)
            .filter(|table| !table.is_empty());
        let inferred_update = ["_to_", "_from_", "_in_"]
            .into_iter()
            .filter_map(|separator| name.rfind(separator).map(|index| (index, separator)))
            .max_by_key(|(index, _)| *index)
            .map(|(index, separator)| strip_table_suffix(&name[index + separator.len()..]))
            .filter(|table| !table.is_empty());
        let create = create || (table.is_none() && inferred_create.is_some());
        let table = table.or(inferred_create).or(inferred_update);
        if create && table.is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Specify the table to create.",
            ));
        }
        let path = migration_path(directory, &name)?;
        let reversible = body.is_some();
        let (up, down) = body.map(|(up, down)| (up.to_owned(), down.to_owned())).unwrap_or_else(|| match table {
            Some(table) if create => (
                format!(
                    "connection.schema().create({table:?}, |table| {{\n                table.id();\n                table.timestamps();\n            }}).await"
                ),
                format!("connection.schema().drop_if_exists({table:?}).await"),
            ),
            Some(table) => (
                format!("connection.schema().table({table:?}, |_table| {{}}).await"),
                format!("connection.schema().table({table:?}, |_table| {{}}).await"),
            ),
            None => ("Ok(())".into(), "Ok(())".into()),
        });
        let stub = match table {
            Some(_) if create => Stub::MigrationCreate,
            Some(_) => Stub::MigrationUpdate,
            None => Stub::Migration,
        };
        let template = match root {
            Some(root) => stub.load(root)?,
            None => std::borrow::Cow::Borrowed(stub.file().1),
        };
        static PLACEHOLDER: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(
                r"\{\{(connection|up|down|(?:transaction_)?(?:registration|rollback))\}\}",
            )
            .expect("valid placeholder pattern")
        });
        let connection = if table.is_some() {
            "connection"
        } else {
            "_connection"
        };
        let (registration, transaction_registration) = if reversible {
            (
                "openrust::migration!(migrate, rollback);",
                "openrust::migration!(transaction migrate, rollback);",
            )
        } else {
            (
                "openrust::migration!(migrate);",
                "openrust::migration!(transaction migrate);",
            )
        };
        let rollback = |callback_type| {
            if reversible {
                format!(
                    "\nasync fn rollback({connection}: &mut {callback_type}) -> DatabaseResult<()> {{\n    {down}\n}}\n"
                )
            } else {
                String::new()
            }
        };
        let transaction_rollback = rollback("Transaction");
        let rollback = rollback("MigrationContext");
        let code =
            PLACEHOLDER.replace_all(&template, |capture: &regex::Captures<'_>| {
                match &capture[1] {
                    "connection" => connection,
                    "up" => &up,
                    "down" => &down,
                    "registration" => registration,
                    "rollback" => &rollback,
                    "transaction_registration" => transaction_registration,
                    "transaction_rollback" => &transaction_rollback,
                    _ => unreachable!("known placeholder"),
                }
            });
        write_migration(path, &code)
    }

    pub(crate) fn create_from_template(
        &self,
        name: &str,
        directory: &Path,
        template: &str,
    ) -> io::Result<PathBuf> {
        let name = migration_name(name)?;
        write_migration(migration_path(directory, &name)?, template)
    }
}

fn strip_table_suffix(name: &str) -> &str {
    name.strip_suffix("_table").unwrap_or(name)
}

fn migration_name(name: &str) -> io::Result<String> {
    let name = snake_case(name);
    if name.is_empty()
        || !name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Invalid migration name.",
        ));
    }
    Ok(name)
}

fn migration_path(directory: &Path, name: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(directory)?;
    let suffix = format!("_{name}.rs");
    for entry in fs::read_dir(directory)? {
        if entry?.file_name().to_string_lossy().get(17..) == Some(&suffix) {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                "A migration with this name already exists.",
            ));
        }
    }
    Ok(directory.join(format!(
        "{}{suffix}",
        jiff::Timestamp::now().strftime("%Y_%m_%d_%H%M%S")
    )))
}

fn write_migration(path: PathBuf, code: &str) -> io::Result<PathBuf> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)?;
    if let Err(error) = file.write_all(code.as_bytes()) {
        drop(file);
        let _ = fs::remove_file(&path);
        return Err(error);
    }
    Ok(path)
}

fn snake_case(name: &str) -> String {
    let mut snake = String::new();
    let mut previous = false;
    for character in name.trim().chars() {
        if ((character.is_ascii_uppercase() && previous) || character == ' ' || character == '-')
            && !snake.ends_with('_')
        {
            snake.push('_');
        }
        if character != ' ' && character != '-' {
            snake.push(character.to_ascii_lowercase());
        }
        previous = character.is_ascii_lowercase() || character.is_ascii_digit();
    }
    snake.trim_matches('_').to_owned()
}
