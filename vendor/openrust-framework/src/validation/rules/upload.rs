use crate::{
    http::UploadedFile,
    validation::{Data, RuleFailure, ValidationResult, Value, path},
};

/// 用于类型化声明的上传规则，同一条规则可检查一个文件或一组文件。
#[derive(Clone)]
pub(in crate::validation) enum UploadRule {
    File,
    Image,
    Mimes(Vec<String>),
    Extensions(Vec<String>),
    MinKilobytes(usize),
    MaxKilobytes(usize),
}

impl UploadRule {
    pub(in crate::validation) fn failure(
        &self,
        data: &Data,
        attribute: &str,
        value: &Value,
    ) -> ValidationResult<Option<RuleFailure>> {
        let valid = if let Some(file) = data.file(attribute) {
            self.passes(file)
        } else {
            match value {
                Value::Array(items) => self.passes_group(
                    data,
                    attribute,
                    (0..items.len()).map(|index| index.to_string()),
                )?,
                Value::Object(items) => self.passes_group(data, attribute, items.keys())?,
                _ => false,
            }
        };
        Ok((!valid).then(|| self.message()))
    }

    fn passes_group(
        &self,
        data: &Data,
        attribute: &str,
        fields: impl IntoIterator<Item = impl AsRef<str>>,
    ) -> ValidationResult<bool> {
        let mut found = false;
        for field in fields {
            let path = path::join(attribute, field.as_ref())?;
            if !data.file(&path).is_some_and(|file| self.passes(file)) {
                return Ok(false);
            }
            found = true;
        }
        Ok(found)
    }

    fn passes(&self, file: &UploadedFile) -> bool {
        match self {
            Self::File => true,
            Self::Image => file.signature_type().is_some_and(|(extension, _)| {
                matches!(extension, "jpg" | "jpeg" | "png" | "gif" | "bmp" | "webp")
            }),
            Self::Mimes(allowed) => file.signature_type().is_some_and(|(extension, mime)| {
                allowed
                    .iter()
                    .any(|name| matches_signature(name, extension, mime))
            }),
            Self::Extensions(allowed) => file.client_extension().is_some_and(|extension| {
                allowed
                    .iter()
                    .any(|name| name.eq_ignore_ascii_case(extension))
            }),
            Self::MinKilobytes(minimum) => file.get_size() >= minimum.saturating_mul(1024),
            Self::MaxKilobytes(maximum) => file.get_size() <= maximum.saturating_mul(1024),
        }
    }

    fn message(&self) -> RuleFailure {
        let (key, allowed) = match self {
            Self::File => ("validation.file", None),
            Self::Image => ("validation.image", None),
            Self::Mimes(allowed) => ("validation.mimes", Some(allowed)),
            Self::Extensions(allowed) => ("validation.extensions", Some(allowed)),
            Self::MinKilobytes(minimum) => {
                let mut failure = RuleFailure::new("validation.min_kilobytes");
                failure
                    .replacements
                    .insert("min".into(), minimum.to_string());
                return failure;
            }
            Self::MaxKilobytes(maximum) => {
                let mut failure = RuleFailure::new("validation.max_kilobytes");
                failure
                    .replacements
                    .insert("max".into(), maximum.to_string());
                return failure;
            }
        };
        let mut failure = RuleFailure::new(key);
        if let Some(allowed) = allowed {
            failure
                .replacements
                .insert("values".into(), allowed.join(", "));
        }
        failure
    }
}

fn matches_signature(name: &str, extension: &str, mime: &str) -> bool {
    if let Some(family) = name.strip_suffix("/*") {
        return mime
            .split_once('/')
            .is_some_and(|(actual, _)| actual.eq_ignore_ascii_case(family));
    }
    name.eq_ignore_ascii_case(mime)
        || name.eq_ignore_ascii_case(extension)
        || (matches!(extension, "jpg" | "jpeg")
            && (name.eq_ignore_ascii_case("jpg") || name.eq_ignore_ascii_case("jpeg")))
}
