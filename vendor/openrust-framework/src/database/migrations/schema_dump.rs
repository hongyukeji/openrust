use std::{
    borrow::Cow,
    collections::BTreeMap,
    fmt,
    fs::{self, File},
    io::{self, Seek as _, Write as _},
    path::{Path, PathBuf},
};

use crate::database::{DatabaseError, DatabaseResult};

/// 按数据库连接名称保存编译嵌入的 Schema 快照。
#[derive(Clone, Debug, Default)]
pub struct SchemaDumps(BTreeMap<&'static str, SchemaFile>);

impl SchemaDumps {
    #[doc(hidden)]
    pub fn __from_files(files: &[(&'static str, &'static [u8])]) -> Self {
        let mut dumps = BTreeMap::new();
        for &(name, bytes) in files {
            let (connection, archive) = if let Some(name) = name.strip_suffix("-schema.dump") {
                (name, true)
            } else if let Some(name) = name.strip_suffix("-schema.sql") {
                (name, false)
            } else {
                continue;
            };
            let file = SchemaFile {
                path: PathBuf::from(format!("database/schema/{name}")),
                bytes: Cow::Borrowed(bytes),
            };
            if archive {
                dumps.insert(connection, file);
            } else {
                dumps.entry(connection).or_insert(file);
            }
        }
        Self(dumps)
    }

    /// 查找编译嵌入的快照，其次查找应用目录的归档或 SQL 文件。
    pub fn for_connection(
        &self,
        connection: &str,
        base_path: &Path,
    ) -> DatabaseResult<Option<SchemaFile>> {
        match self.source(connection, base_path)? {
            Some(SchemaInput::Embedded(file)) => Ok(Some(file.clone())),
            Some(SchemaInput::File(path)) => SchemaFile::read(&path),
            None => Ok(None),
        }
    }

    pub(super) fn source(
        &self,
        connection: &str,
        base_path: &Path,
    ) -> DatabaseResult<Option<SchemaInput<'_>>> {
        if let Some(file) = self.0.get(connection) {
            return Ok(Some(SchemaInput::Embedded(file)));
        }
        for extension in ["dump", "sql"] {
            let path = default_path(base_path, connection, extension)?;
            if is_file(&path)? {
                return Ok(Some(SchemaInput::File(path)));
            }
        }
        Ok(None)
    }
}

/// Schema 快照的源路径及原始内容。
#[derive(Clone)]
pub struct SchemaFile {
    pub path: PathBuf,
    bytes: Cow<'static, [u8]>,
}

impl fmt::Debug for SchemaFile {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_tuple("SchemaFile")
            .field(&self.path)
            .finish()
    }
}

impl SchemaFile {
    pub fn read(path: &Path) -> DatabaseResult<Option<Self>> {
        if !is_file(path)? {
            return Ok(None);
        }
        let bytes = fs::read(path).map_err(DatabaseError::SchemaIo)?;
        Ok(Some(Self {
            path: path.to_path_buf(),
            bytes: Cow::Owned(bytes),
        }))
    }

    pub fn contents(&self) -> &[u8] {
        self.bytes.as_ref()
    }

    pub fn display_path(&self, base_path: &Path) -> String {
        self.path
            .strip_prefix(base_path)
            .unwrap_or(&self.path)
            .display()
            .to_string()
    }
}

pub(super) enum SchemaInput<'a> {
    File(PathBuf),
    Embedded(&'a SchemaFile),
}

impl SchemaInput<'_> {
    pub(super) fn path(&self) -> &Path {
        match self {
            Self::File(path) => path,
            Self::Embedded(file) => &file.path,
        }
    }

    pub(super) fn sql(&self) -> DatabaseResult<Cow<'static, str>> {
        match self {
            Self::File(path) => fs::read_to_string(path).map(Cow::Owned),
            Self::Embedded(file) => match &file.bytes {
                Cow::Borrowed(bytes) => std::str::from_utf8(bytes).map(Cow::Borrowed),
                Cow::Owned(bytes) => {
                    std::str::from_utf8(bytes).map(|sql| Cow::Owned(sql.to_owned()))
                }
            }
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error)),
        }
        .map_err(DatabaseError::SchemaIo)
    }

    pub(super) fn open(&self) -> DatabaseResult<File> {
        match self {
            Self::File(path) => File::open(path).map_err(DatabaseError::SchemaIo),
            Self::Embedded(snapshot) => {
                let mut input = tempfile::tempfile().map_err(DatabaseError::SchemaIo)?;
                input
                    .write_all(snapshot.contents())
                    .map_err(DatabaseError::SchemaIo)?;
                input.rewind().map_err(DatabaseError::SchemaIo)?;
                Ok(input)
            }
        }
    }
}

pub(super) fn default_path(
    root: &Path,
    connection: &str,
    extension: &str,
) -> DatabaseResult<PathBuf> {
    if connection.is_empty() || connection.contains(['/', '\\']) {
        return Err(DatabaseError::InvalidSchema("snapshot connection name"));
    }
    Ok(root
        .join("database/schema")
        .join(format!("{connection}-schema.{extension}")))
}

pub(super) fn is_file(path: &Path) -> DatabaseResult<bool> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.is_file()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(DatabaseError::SchemaIo(error)),
    }
}
