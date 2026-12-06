use openrust::{database::Transaction, support::Str};

use crate::{
    DeliveryStore, Error, Result,
    delivery_store::{DELIVERIES, check_id, hash, text},
    publication::MESSAGES,
};

pub(crate) const KEYS: &str = "webhook_idempotency_keys";

#[derive(Clone, Copy, Debug, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IdempotencyKind {
    Delivery,
    Publication,
}

impl IdempotencyKind {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Delivery => "delivery",
            Self::Publication => "publication",
        }
    }

    pub(crate) fn key_id(self, key_digest: &str) -> String {
        hash(format!("webhook-idempotency:{}:{key_digest}", self.name()).as_bytes())
    }

    pub(crate) fn table(self) -> &'static str {
        match self {
            Self::Delivery => DELIVERIES,
            Self::Publication => MESSAGES,
        }
    }
}

pub(crate) struct KeyBinding {
    pub id: String,
    pub new_record: bool,
}

impl DeliveryStore {
    /// 与投递或发布使用同一事务。
    pub(crate) async fn bind_idempotency_key(
        &self,
        tx: &mut Transaction,
        kind: IdempotencyKind,
        key_digest: &str,
    ) -> Result<KeyBinding> {
        let name = kind.name();
        let key = kind.key_id(key_digest);
        let random = Str::uuid().map_err(|_| Error::InvalidRecord)?;
        let id = hash(format!("webhook-record:{name}:{random}").as_bytes());
        let inserted = tx
            .table(KEYS)
            .insert_or_ignore(&[[
                ("id".into(), key.as_str().into()),
                ("scope_key".into(), self.scope_key.as_str().into()),
                ("kind".into(), name.into()),
                ("record_id".into(), id.as_str().into()),
            ]
            .into_iter()
            .collect()])
            .await?;
        if inserted == 0 {
            let row = tx
                .table(KEYS)
                .r#where("scope_key", "=", self.scope_key.as_str())
                .r#where("kind", "=", name)
                .r#where("id", "=", key.as_str())
                .select(["record_id"])
                .shared_lock()
                .first_row()
                .await?
                .ok_or(Error::InvalidRecord)?;
            let id = text(&row, "record_id")?;
            check_id(id)?;
            return Ok(KeyBinding {
                id: id.to_owned(),
                new_record: false,
            });
        }

        Ok(KeyBinding {
            id,
            new_record: true,
        })
    }
}
