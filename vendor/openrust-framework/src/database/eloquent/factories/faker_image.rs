use std::{
    fmt::Write as _,
    io,
    path::{Path, PathBuf},
    sync::LazyLock,
    time::Duration,
};

use tokio::io::AsyncWriteExt;

use crate::database::{DatabaseError, DatabaseResult};

use super::Faker;

const BASE_URL: &str = "https://via.placeholder.com";

/// Options for the FakerPHP placeholder image provider.
pub struct ImageOptions<'a> {
    pub width: u32,
    pub height: u32,
    pub category: Option<&'a str>,
    pub randomize: bool,
    pub word: Option<&'a str>,
    pub gray: bool,
    pub format: &'a str,
}

impl Default for ImageOptions<'_> {
    fn default() -> Self {
        Self {
            width: 640,
            height: 480,
            category: None,
            randomize: true,
            word: None,
            gray: false,
            format: "png",
        }
    }
}

impl Faker {
    pub fn image_url(&self, options: &ImageOptions<'_>) -> DatabaseResult<String> {
        if !Self::get_formats()
            .iter()
            .any(|format| format.eq_ignore_ascii_case(options.format))
        {
            return Err(DatabaseError::InvalidQuery(
                "unsupported Faker image format",
            ));
        }

        let color = if options.gray {
            "CCCCCC".to_owned()
        } else {
            let value = self.random.u8(..);
            let high = value >> 4;
            let low = value & 15;
            format!("00{high:x}{high:x}{low:x}{low:x}")
        };
        let mut url = format!(
            "{BASE_URL}/{}x{}.{}/{color}",
            options.width, options.height, options.format
        );
        let word = options.randomize.then(|| self.word());
        let parts: Vec<_> = [options.category, options.word, word.as_deref()]
            .into_iter()
            .flatten()
            .collect();
        if !parts.is_empty() {
            url.push_str("?text=");
            for byte in parts.join(" ").bytes() {
                match byte {
                    b' ' => url.push('+'),
                    b'-' | b'_' | b'.' => url.push(char::from(byte)),
                    byte if byte.is_ascii_alphanumeric() => url.push(char::from(byte)),
                    byte => write!(url, "%{byte:02X}").expect("writing to String cannot fail"),
                }
            }
        }
        Ok(url)
    }

    pub fn get_formats() -> [&'static str; 3] {
        Self::get_format_constants().map(|(format, _)| format)
    }

    /// Returns the image formats and their PHP image type identifiers.
    pub const fn get_format_constants() -> [(&'static str, u8); 3] {
        [("jpg", 2), ("jpeg", 2), ("png", 3)]
    }

    /// Downloads a placeholder image. A remote failure returns no path.
    pub async fn image(
        &self,
        directory: Option<&Path>,
        full_path: bool,
        options: &ImageOptions<'_>,
    ) -> io::Result<Option<PathBuf>> {
        let url = self
            .image_url(options)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
        let default_directory;
        let directory = match directory {
            Some(directory) => directory,
            None => {
                default_directory = std::env::temp_dir();
                &default_directory
            }
        };
        download_image(&url, directory, options.format, full_path).await
    }
}

async fn download_image(
    url: &str,
    directory: &Path,
    format: &str,
    full_path: bool,
) -> io::Result<Option<PathBuf>> {
    static CLIENT: LazyLock<Result<reqwest::Client, reqwest::Error>> = LazyLock::new(|| {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .redirect(reqwest::redirect::Policy::none())
            .build()
    });
    let temporary = tempfile::NamedTempFile::new_in(directory)?;
    let client = CLIENT
        .as_ref()
        .map_err(|error| io::Error::other(error.to_string()))?;
    let mut response = match client.get(url).send().await {
        Ok(response) if response.status() == reqwest::StatusCode::OK => response,
        _ => return Ok(None),
    };
    let mut file = tokio::fs::File::from_std(temporary.reopen()?);
    loop {
        match response.chunk().await {
            Ok(Some(chunk)) => file.write_all(&chunk).await?,
            Ok(None) => break,
            Err(_) => return Ok(None),
        }
    }
    file.flush().await?;
    drop(file);
    let name = format!("{:032x}.{format}", fastrand::u128(..));
    let destination = directory.join(&name);
    temporary.persist_noclobber(&destination)?;
    Ok(Some(if full_path {
        destination
    } else {
        PathBuf::from(name)
    }))
}

#[cfg(test)]
#[path = "../../../../tests/unit/database/eloquent/factories/faker_image/tests.rs"]
mod tests;
