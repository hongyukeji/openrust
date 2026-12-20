mod environment_file;
pub mod config {
    pub use crate::environment_file::{
        EnvironmentDocument, EnvironmentEditor, EnvironmentFile, EnvironmentFileError,
        EnvironmentPosition, EnvironmentWriteOptions,
    };
}
