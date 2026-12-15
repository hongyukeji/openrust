use std::io;

#[derive(Debug)]
pub struct OutputClosed;

impl std::fmt::Display for OutputClosed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("控制台输出已关闭。")
    }
}

impl std::error::Error for OutputClosed {}

impl OutputClosed {
    pub fn is(error: &crate::Error) -> bool {
        error.downcast_ref::<io::Error>().is_some_and(Self::marked)
    }

    pub(super) fn marked(error: &io::Error) -> bool {
        error.get_ref().is_some_and(|inner| inner.is::<Self>())
    }

    pub(super) fn mark(error: io::Error) -> io::Error {
        if error.kind() == io::ErrorKind::BrokenPipe {
            io::Error::new(io::ErrorKind::BrokenPipe, Self)
        } else {
            error
        }
    }
}
