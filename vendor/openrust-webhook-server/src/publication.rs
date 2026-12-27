use base64::{Engine as _, engine::general_purpose::STANDARD};
use http::{HeaderMap, HeaderValue, Method, header::CONTENT_TYPE};
use openrust::{
    database::{
        Transaction,
        query::{Builder, Record},
    },
    http::HttpFuture,
};
use serde_json::{Value, json};

use crate::{
    DeliveryStore, Endpoint, EndpointState, Error, Result, TargetPolicy, WebhookCall,
    body::encode_json,
    delivery_store::{check_id, check_text, hash, number, settle, text},
    endpoints::{ENDPOINTS, endpoint},
    extensions,
    idempotency::IdempotencyKind,
    snapshot::{MessageReference, Snapshot},
};

pub(crate) const MESSAGES: &str = "webhook_messages";
const SUBSCRIPTIONS: &str = "webhook_subscriptions";
pub(crate) const MAX_ENDPOINTS: usize = 32;
const MAX_MESSAGE_BYTES: usize = 1024 * 1024;

pub struct EventType {
    name: String,
    schema_version: u32,
}

impl EventType {
    pub fn new(name: &str, schema_version: u32) -> Result<Self> {
        extensions::validate_name("publication.event_type", name)?;
        if schema_version == 0 {
            return Err(Error::InvalidConfig("publication.schema_version"));
        }
        Ok(Self {
            name: name.into(),
            schema_version,
        })
    }

    fn key(&self) -> String {
        hash(format!("webhook-topic:{}:{}", self.schema_version, self.name).as_bytes())
    }
}

#[derive(serde::Serialize)]
pub struct PublishOptions {
    pub lifetime_seconds: u32,
    pub connection: Option<String>,
    pub queue: Option<String>,
}

impl Default for PublishOptions {
    fn default() -> Self {
        Self {
            lifetime_seconds: 3600,
            connection: None,
            queue: None,
        }
    }
}

#[derive(serde::Serialize)]
pub struct PublishedMessage {
    pub message_id: String,
    pub delivery_ids: Vec<String>,
}

pub struct PublicationCopy<'a> {
    pub source_message_id: &'a str,
    pub actor: &'a str,
    pub reason: &'a str,
}

pub struct PublicationCopyRequest<'a> {
    pub source: &'a PublicationCopy<'a>,
    pub scope: &'a str,
    pub event_type: &'a str,
    pub schema_version: u32,
}

pub trait PublicationCopyPolicy: Send + Sync {
    /// 应用负责根据当前身份、范围及事件权限授权一次新的发布。
    fn authorize<'a>(&'a self, request: PublicationCopyRequest<'a>)
    -> HttpFuture<'a, Result<bool>>;
}

#[derive(Debug, serde::Serialize)]
pub struct PublicationCopyAudit {
    pub source_message_id: String,
    pub actor: String,
    pub reason: String,
}

impl DeliveryStore {
    /// 将具名端点订阅到一个明确的事件类型和版本。
    pub async fn subscribe(&self, topic: &EventType, selected: &Endpoint) -> Result<()> {
        let Some(current) = self.endpoints().find(selected.name()).await? else {
            return Err(Error::EndpointRevoked);
        };
        if current.binding.id != selected.binding.id
            || current.revision() != selected.revision()
            || current.state() == EndpointState::Deleted
        {
            return Err(Error::EndpointRevoked);
        }
        let topic = topic.key();
        let key = subscription_id(&topic, selected);
        self.connection
            .table(SUBSCRIPTIONS)
            .insert_or_ignore(&[[
                ("id".into(), key.into()),
                ("scope_key".into(), self.scope_key.as_str().into()),
                ("topic_key".into(), topic.into()),
                ("endpoint_id".into(), selected.binding.id.as_str().into()),
            ]
            .into_iter()
            .collect()])
            .await?;
        Ok(())
    }

    pub async fn unsubscribe(&self, topic: &EventType, selected: &Endpoint) -> Result<bool> {
        let id = subscription_id(&topic.key(), selected);
        Ok(self
            .connection
            .table(SUBSCRIPTIONS)
            .r#where("scope_key", "=", self.scope_key.as_str())
            .r#where("id", "=", id)
            .delete()
            .await?
            == 1)
    }

    /// 一次提交固定全部订阅目标，已有 Scheduler 可恢复提交后的派发。
    pub async fn publish(
        &self,
        key: &str,
        topic: &EventType,
        payload: Value,
        options: &PublishOptions,
        policy: &TargetPolicy,
    ) -> Result<PublishedMessage> {
        let input = Publication::new(key, topic, payload, options, &self.scope_key)?;
        let mut tx = self.connection.begin_transaction().await?;
        let result = self
            .persist_publication(&mut tx, input, options, policy)
            .await;
        settle(tx, result).await
    }

    pub async fn publish_in_transaction(
        &self,
        tx: &mut Transaction,
        key: &str,
        topic: &EventType,
        payload: Value,
        options: &PublishOptions,
        policy: &TargetPolicy,
    ) -> Result<PublishedMessage> {
        let parent = tx.transaction_level();
        if !tx.belongs_to(&self.connection) || parent == 0 {
            return Err(Error::InvalidConfig("publication.transaction"));
        }
        let input = Publication::new(key, topic, payload, options, &self.scope_key)?;
        tx.begin_transaction().await?;
        match self.persist_publication(tx, input, options, policy).await {
            Ok(message) => {
                tx.commit().await?;
                Ok(message)
            }
            Err(error) => {
                tx.roll_back(Some(parent)).await?;
                Err(error)
            }
        }
    }

    /// 以当前订阅复制已保留的消息。调用者须提供可信身份、授权策略和新的操作键。
    pub async fn copy_publication(
        &self,
        key: &str,
        source: PublicationCopy<'_>,
        options: &PublishOptions,
        permission: &dyn PublicationCopyPolicy,
        policy: &TargetPolicy,
    ) -> Result<PublishedMessage> {
        check_id(source.source_message_id)?;
        check_text("publication.copy.actor", source.actor)?;
        if source.reason.trim().is_empty()
            || source.reason.len() > 512
            || source.reason.chars().any(char::is_control)
        {
            return Err(Error::InvalidConfig("publication.copy.reason"));
        }
        let key_digest = publication_key(key, options, &self.scope_key)?;
        let row = self
            .publication_source(
                self.connection.table(MESSAGES).use_write_pdo(),
                source.source_message_id,
            )
            .select(["topic", "schema_version", "body_digest"])
            .first_row()
            .await?
            .ok_or(Error::PublicationCopyUnavailable)?;
        let schema_version =
            u32::try_from(number(&row, "schema_version")?).map_err(|_| Error::InvalidRecord)?;
        let topic = EventType::new(text(&row, "topic")?, schema_version)
            .map_err(|_| Error::InvalidRecord)?;
        if !permission
            .authorize(PublicationCopyRequest {
                source: &source,
                scope: self.scope(),
                event_type: &topic.name,
                schema_version,
            })
            .await?
        {
            return Err(Error::PublicationCopyDenied);
        }

        let body_digest = text(&row, "body_digest")?.to_owned();
        let fingerprint = hash(
            &serde_json::to_vec(&(
                source.source_message_id,
                source.actor,
                source.reason,
                &topic.name,
                schema_version,
                &body_digest,
                options,
            ))
            .map_err(|_| Error::InvalidRecord)?,
        );
        let input = Publication {
            topic: &topic,
            key_digest,
            fingerprint,
            body: PublicationBody::Copy(source),
            body_digest,
        };
        let mut tx = self.connection.begin_transaction().await?;
        let result = self
            .persist_publication(&mut tx, input, options, policy)
            .await;
        settle(tx, result).await
    }

    /// 查询同范围复制记录的审计信息。调用方负责授权操作者和原因的读取。
    pub async fn inspect_publication_copy(&self, id: &str) -> Result<Option<PublicationCopyAudit>> {
        check_id(id)?;
        self.publication_source(self.connection.table(MESSAGES).use_write_pdo(), id)
            .select(["source_message_id", "copy_actor", "copy_reason"])
            .where_not_null("source_message_id")
            .first_row()
            .await?
            .map(|row| {
                let source_message_id = text(&row, "source_message_id")?;
                check_id(source_message_id)?;
                Ok(PublicationCopyAudit {
                    source_message_id: source_message_id.to_owned(),
                    actor: text(&row, "copy_actor")?.to_owned(),
                    reason: text(&row, "copy_reason")?.to_owned(),
                })
            })
            .transpose()
    }

    fn publication_source<'a>(&self, query: Builder<'a>, id: &str) -> Builder<'a> {
        query
            .r#where("scope_key", "=", self.scope_key.as_str())
            .r#where("id", "=", id)
    }

    async fn persist_publication(
        &self,
        tx: &mut Transaction,
        input: Publication<'_>,
        options: &PublishOptions,
        policy: &TargetPolicy,
    ) -> Result<PublishedMessage> {
        let binding = self
            .bind_idempotency_key(tx, IdempotencyKind::Publication, &input.key_digest)
            .await?;
        let message_id = binding.id;
        if !binding.new_record {
            let row = tx
                .table(MESSAGES)
                .r#where("scope_key", "=", self.scope_key.as_str())
                .r#where("id", "=", message_id.as_str())
                .select(["fingerprint", "delivery_ids"])
                .shared_lock()
                .first_row()
                .await?
                .ok_or(Error::InvalidRecord)?;
            if text(&row, "fingerprint")? != input.fingerprint {
                return Err(Error::IdempotencyConflict);
            }
            let delivery_ids = read_delivery_manifest(text(&row, "delivery_ids")?)?;
            return Ok(PublishedMessage {
                message_id,
                delivery_ids,
            });
        }

        let now = self.time_in(tx).await?;
        let mut record = Record::from_iter([
            ("id".into(), message_id.as_str().into()),
            ("scope_key".into(), self.scope_key.as_str().into()),
            ("topic".into(), input.topic.name.as_str().into()),
            (
                "schema_version".into(),
                i64::from(input.topic.schema_version).into(),
            ),
            ("created_at".into(), now.into()),
            ("fingerprint".into(), input.fingerprint.as_str().into()),
            ("body_digest".into(), input.body_digest.as_str().into()),
            ("delivery_ids".into(), "[]".into()),
        ]);
        let body = match input.body {
            PublicationBody::New(body) => body,
            PublicationBody::Copy(source) => {
                let row = self
                    .publication_source(tx.table(MESSAGES), source.source_message_id)
                    .where_null("body_pruned_at")
                    .select(["body", "body_digest", "topic", "schema_version"])
                    .shared_lock()
                    .first_row()
                    .await?
                    .ok_or(Error::PublicationCopyUnavailable)?;
                let body = text(&row, "body")?;
                if text(&row, "topic")? != input.topic.name
                    || number(&row, "schema_version")? != i64::from(input.topic.schema_version)
                    || !retained_body(body, text(&row, "body_digest")?, &input.body_digest)
                {
                    return Err(Error::InvalidRecord);
                }
                record.extend([
                    ("source_message_id".into(), source.source_message_id.into()),
                    ("copy_actor".into(), source.actor.into()),
                    ("copy_reason".into(), source.reason.into()),
                ]);
                body.to_owned()
            }
        };
        record.insert("body".into(), body.into());
        let inserted = tx.table(MESSAGES).insert_or_ignore(&[record]).await?;
        if inserted != 1 {
            return Err(Error::IdempotencyConflict);
        }

        let targets = tx
            .table(ENDPOINTS)
            .join_columns(
                SUBSCRIPTIONS,
                "webhook_endpoints.id",
                "=",
                "webhook_subscriptions.endpoint_id",
            )
            .r#where(
                "webhook_subscriptions.scope_key",
                "=",
                self.scope_key.as_str(),
            )
            .r#where("webhook_endpoints.scope_key", "=", self.scope_key.as_str())
            .r#where("webhook_subscriptions.topic_key", "=", input.topic.key())
            .r#where("webhook_endpoints.state", "<>", "deleted")
            .select(["webhook_endpoints.*"])
            .order_by_column("webhook_endpoints.id", "asc")
            .limit((MAX_ENDPOINTS + 1) as u64)
            .get_rows()
            .await?;
        if targets.len() > MAX_ENDPOINTS {
            return Err(Error::FanoutLimit);
        }
        let mut delivery_ids = Vec::with_capacity(targets.len());
        for row in &targets {
            let target = endpoint(row)?;
            let id = hash(
                format!(
                    "webhook-fanout:{}:{}:{}",
                    message_id,
                    target.binding.id,
                    target.revision()
                )
                .as_bytes(),
            );
            let mut headers = HeaderMap::new();
            headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
            let mut builder = WebhookCall::create()?
                .use_endpoint(&target)
                .uuid(&message_id)
                .use_http_verb(Method::POST)
                .with_headers(headers)
                .send_raw_body(Vec::new());
            if options.connection.is_some() {
                builder = builder.on_connection(options.connection.clone());
            }
            if options.queue.is_some() {
                builder = builder.on_queue(options.queue.clone());
            }
            let mut snapshot = builder.prepare(policy)?.freeze(options.lifetime_seconds)?;
            snapshot.message_ref = Some(MessageReference {
                id: message_id.clone(),
                digest: input.body_digest.clone(),
            });
            if self.insert_delivery(tx, &id, &snapshot).await?.0 != 1 {
                return Err(Error::IdempotencyConflict);
            }
            delivery_ids.push(id);
        }
        let encoded = serde_json::to_string(&delivery_ids).map_err(|_| Error::InvalidRecord)?;
        tx.table(MESSAGES)
            .r#where("id", "=", message_id.as_str())
            .r#where("scope_key", "=", self.scope_key.as_str())
            .update(
                [("delivery_ids".into(), encoded.into())]
                    .into_iter()
                    .collect::<openrust::database::query::Record>(),
            )
            .await?;
        Ok(PublishedMessage {
            message_id,
            delivery_ids,
        })
    }

    pub(crate) async fn hydrate_message(
        &self,
        mut snapshot: Snapshot,
        query: Builder<'_>,
    ) -> Result<Snapshot> {
        let Some(reference) = &snapshot.message_ref else {
            return Ok(snapshot);
        };
        let row = query
            .r#where("scope_key", "=", self.scope_key.as_str())
            .r#where("id", "=", reference.id.as_str())
            .where_null("body_pruned_at")
            .select(["body", "body_digest"])
            .first_row()
            .await?
            .ok_or(Error::InvalidRecord)?;
        let body = text(&row, "body")?;
        if reference.id != snapshot.uuid
            || !retained_body(body, text(&row, "body_digest")?, &reference.digest)
        {
            return Err(Error::InvalidRecord);
        }
        snapshot.hydrated_body = Some(body.into());
        Ok(snapshot)
    }
}

fn retained_body(body: &str, stored_digest: &str, expected_digest: &str) -> bool {
    stored_digest == expected_digest
        && body.len() <= MAX_MESSAGE_BYTES.div_ceil(3) * 4
        && hash(body.as_bytes()) == expected_digest
}

pub(crate) fn read_delivery_manifest(manifest: &str) -> Result<Vec<String>> {
    if manifest.len() > MAX_ENDPOINTS * 67 + 2 {
        return Err(Error::InvalidRecord);
    }
    let ids = serde_json::from_str::<Vec<String>>(manifest).map_err(|_| Error::InvalidRecord)?;
    if ids.len() > MAX_ENDPOINTS {
        return Err(Error::InvalidRecord);
    }
    for id in &ids {
        crate::delivery_store::check_id(id)?;
    }
    Ok(ids)
}

struct Publication<'a> {
    topic: &'a EventType,
    key_digest: String,
    fingerprint: String,
    body: PublicationBody<'a>,
    body_digest: String,
}

enum PublicationBody<'a> {
    New(String),
    Copy(PublicationCopy<'a>),
}

impl<'a> Publication<'a> {
    fn new(
        key: &str,
        topic: &'a EventType,
        payload: Value,
        options: &PublishOptions,
        scope: &str,
    ) -> Result<Self> {
        let key_digest = publication_key(key, options, scope)?;
        let envelope =
            json!({"type": topic.name, "schema_version": topic.schema_version, "data": payload});
        let body = STANDARD.encode(encode_json(&envelope, MAX_MESSAGE_BYTES)?);
        let body_digest = hash(body.as_bytes());
        let fingerprint = hash(
            &serde_json::to_vec(&(&topic.name, topic.schema_version, &body_digest, options))
                .map_err(|_| Error::InvalidRecord)?,
        );
        Ok(Self {
            topic,
            key_digest,
            fingerprint,
            body: PublicationBody::New(body),
            body_digest,
        })
    }
}

fn publication_key(key: &str, options: &PublishOptions, scope: &str) -> Result<String> {
    check_text("publication.idempotency_key", key)?;
    if !(1..=2_592_000).contains(&options.lifetime_seconds) {
        return Err(Error::InvalidConfig("publication.lifetime"));
    }
    Ok(hash(
        format!("webhook-publication:{scope}:{key}").as_bytes(),
    ))
}

fn subscription_id(topic: &str, endpoint: &Endpoint) -> String {
    hash(format!("webhook-subscription:{topic}:{}", endpoint.binding.id).as_bytes())
}
