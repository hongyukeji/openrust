use std::collections::BTreeSet;

use openrust_ai::TextEndpoint;
use serde_json::Value;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum StorageFeature {
    Keys,
    Usage,
    OutputQuota,
    Billing,
    Budgets,
    Reconciliation,
    GeminiBatches,
    GeminiCaches,
    CustomVoices,
    Live,
    ImageTasks,
    XaiVideos,
    ArkVideos,
}

#[derive(Clone, Default)]
pub(crate) struct StorageFeatures(BTreeSet<StorageFeature>);

impl StorageFeatures {
    pub(crate) fn new(config: &Value, managed: bool, usage: bool) -> Self {
        use StorageFeature::*;

        let mut enabled = BTreeSet::new();
        if managed {
            enabled.insert(Keys);
        }
        if !usage {
            return Self(enabled);
        }
        enabled.insert(Usage);
        let enabled_value = |value: &Value| value.as_bool() == Some(true);
        let exists = |value: &Value| !value.is_null();
        let groups = config["groups"]
            .as_object()
            .into_iter()
            .flat_map(|map| map.values());
        let accounts = config["accounts"]
            .as_object()
            .into_iter()
            .flat_map(|map| map.values());
        let models = config["models"]
            .as_object()
            .into_iter()
            .flat_map(|map| map.values());
        let endpoint = |names: &[&str]| {
            models.clone().any(|model| {
                model["endpoints"].as_array().is_some_and(|paths| {
                    paths
                        .iter()
                        .any(|path| path.as_str().is_some_and(|path| names.contains(&path)))
                })
            })
        };
        let model_flag = |name: &str| models.clone().any(|model| enabled_value(&model[name]));
        let billing = enabled_value(&config["billing"]["enabled"]);
        let has_budget = groups
            .clone()
            .chain(accounts)
            .any(|scope| exists(&scope["budget"]));
        enabled.extend(
            [
                (
                    OutputQuota,
                    groups.clone().any(|group| exists(&group["quota"])),
                ),
                (Billing, billing),
                (Budgets, billing && has_budget),
                (
                    Reconciliation,
                    billing && enabled_value(&config["billing"]["reconciliation"]),
                ),
                (
                    GeminiBatches,
                    endpoint(&[
                        TextEndpoint::GeminiBatchGenerateContent.path(),
                        TextEndpoint::GeminiAsyncBatchEmbedContent.path(),
                    ]),
                ),
                (GeminiCaches, model_flag("gemini_cached_contents")),
                (CustomVoices, endpoint(&["tts", "realtime"])),
                (Live, endpoint(&["live"])),
                (ImageTasks, exists(&config["image_tasks_disk"])),
                (XaiVideos, model_flag("xai_video_tasks")),
                (ArkVideos, model_flag("ark_video_tasks")),
            ]
            .into_iter()
            .filter_map(|(feature, enabled)| enabled.then_some(feature)),
        );
        Self(enabled)
    }

    pub(crate) fn contains(&self, feature: StorageFeature) -> bool {
        self.0.contains(&feature)
    }
}
