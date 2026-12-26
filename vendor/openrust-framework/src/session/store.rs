use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex},
};

use serde_json::Map;

use crate::contracts::session::{Session, SessionHandler};

use super::store_access::{Change, SessionMatcher, StoreAccess};
use super::{SessionError, SessionFuture, SessionResult, Value, Write};

type Attributes = BTreeMap<String, Value>;
pub(crate) type CacheAttributes = Arc<Mutex<Attributes>>;

#[derive(Clone)]
pub(crate) struct SessionState {
    pub(crate) cache: CacheAttributes,
    pub(crate) token: Arc<Mutex<String>>,
}
#[derive(Clone)]
struct StaleSessions {
    user_id: crate::database::Value,
    matches: SessionMatcher,
}

// Session's attributes API lends references. Cache values are shared separately
// with the request's repository and saved in the same session payload.
const CACHE_PAYLOAD_KEY: &str = "\0session.cache";

pub(super) const MAX_PAYLOAD_BYTES: usize = 1024 * 1024;
const ID_LENGTH: usize = 40;
pub(crate) const PASSWORD_CONFIRMED_AT: &str = "auth.password_confirmed_at";

pub(super) fn valid_id(id: &str) -> bool {
    id.len() == ID_LENGTH && id.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

pub(crate) fn unix_seconds() -> i64 {
    crate::support::timestamp_seconds(crate::time::clock_timestamp())
}

pub(crate) fn confirmation_seconds() -> i64 {
    let owner = crate::support::facades::current_container();
    crate::support::timestamp_seconds(crate::support::utc_now_for(owner.as_deref()))
}

/// The state of one HTTP session, with a request-owned storage handler.
pub struct Store {
    name: String,
    id: String,
    handler: StoreAccess,
    attributes: Attributes,
    cache: CacheAttributes,
    token: Arc<Mutex<String>>,
    started: bool,
    write_mode: Write,
    replaced_id: Option<String>,
    stale_sessions: Vec<StaleSessions>,
}

impl Store {
    pub fn new(name: impl Into<String>, handler: Box<dyn SessionHandler>) -> SessionResult<Self> {
        let mut store = Self {
            name: String::new(),
            id: random_id()?,
            handler: StoreAccess::new(handler),
            attributes: Attributes::new(),
            cache: Arc::default(),
            token: Arc::default(),
            started: false,
            write_mode: Write::New,
            replaced_id: None,
            stale_sessions: Vec::new(),
        };
        store.set_name(&name.into())?;
        Ok(store)
    }

    pub(crate) fn fork(&self) -> Self {
        Self {
            name: self.name.clone(),
            id: self.id.clone(),
            handler: self.handler.fork(),
            attributes: self.attributes.clone(),
            cache: Arc::new(Mutex::new(
                self.cache.lock().expect("session cache poisoned").clone(),
            )),
            token: Arc::new(Mutex::new(
                self.token.lock().expect("会话令牌锁已损坏").clone(),
            )),
            started: self.started,
            write_mode: self.write_mode,
            replaced_id: self.replaced_id.clone(),
            stale_sessions: self.stale_sessions.clone(),
        }
    }

    pub(crate) async fn accept_fork(&mut self, mut branch: Self) -> SessionResult<()> {
        if !self.handler.is_fork() {
            branch.commit_branch().await?;
        }
        *self = branch;
        Ok(())
    }

    pub(super) fn stage_branch(&mut self) {
        self.handler.stage();
    }

    pub(crate) async fn commit_branch(&mut self) -> SessionResult<()> {
        self.handler.accept().await
    }

    /// Returns the cache repository for the current HTTP session.
    pub fn cache(&self) -> crate::cache::CacheResult<Arc<crate::cache::Repository>> {
        use crate::{
            cache::CacheError, http::request_context, support::facades::current_container,
        };

        let active = current_container()
            .and_then(|owner| request_context::session_cache(&owner))
            .filter(|cache| Arc::ptr_eq(cache, &self.cache));
        active.ok_or(CacheError::SessionUnavailable)?;
        crate::cache::Cache::store(Some("session"))
    }

    pub(crate) fn request_state(&self) -> SessionState {
        SessionState {
            cache: self.cache.clone(),
            token: self.token.clone(),
        }
    }

    fn sync_token(&self) {
        *self.token.lock().expect("会话令牌锁已损坏") = self.token().unwrap_or_default().to_owned();
    }

    pub(crate) fn destroy_other_sessions_after_save(
        &mut self,
        user_id: crate::database::Value,
        matches: impl Fn(&[u8]) -> bool + Send + Sync + 'static,
    ) {
        self.stale_sessions.push(StaleSessions {
            user_id,
            matches: Arc::new(matches),
        });
    }

    pub async fn gc(&mut self, lifetime: std::time::Duration) -> SessionResult<Option<u64>> {
        self.handler.gc(lifetime).await
    }

    pub(super) async fn collect_garbage(&mut self, lifetime: std::time::Duration) {
        let _ = self.handler.change(Change::CollectGarbage(lifetime)).await;
    }

    pub(super) fn rotate(&mut self, invalidate: bool) -> SessionResult<()> {
        let id = random_id()?;
        let token = random_id()?;
        // 同一请求内的中间 ID 尚未写入，只删除最初的记录。
        let previous = std::mem::replace(&mut self.id, id);
        self.replaced_id.get_or_insert(previous);
        self.write_mode = Write::New;
        if invalidate {
            self.flush();
        }
        self.put("_token", token.into())
    }

    async fn destroy_replaced(&mut self) -> SessionResult<()> {
        if let Some(id) = &self.replaced_id {
            self.handler.change(Change::Destroy(id.clone())).await?;
            self.replaced_id = None;
        }
        Ok(())
    }

    pub(super) async fn start_request(&mut self, resume: bool) -> SessionResult<()> {
        let payload = if resume {
            let payload = self.handler.read(&self.id).await?;
            if payload.is_none() {
                self.set_id(None)?;
            }
            payload
        } else {
            None
        };
        self.start_with_payload(payload)
    }

    fn start_with_payload(&mut self, payload: Option<Vec<u8>>) -> SessionResult<()> {
        self.write_mode = if payload.is_some() {
            Write::Existing
        } else {
            Write::New
        };
        if let Some(payload) = payload {
            if payload.len() > MAX_PAYLOAD_BYTES {
                return Err(SessionError::PayloadTooLarge);
            }
            if let Ok(mut attributes) = serde_json::from_slice::<Attributes>(&payload) {
                if let Some(Value::Object(cache)) = attributes.remove(CACHE_PAYLOAD_KEY) {
                    self.cache
                        .lock()
                        .expect("session cache poisoned")
                        .extend(cache);
                }
                self.attributes.extend(attributes);
            }
        }
        if self.token().is_none() {
            self.regenerate_token()?;
        }
        self.sync_token();
        self.started = true;
        Ok(())
    }

    /// Flashes input so it is available on the following request.
    pub fn flash_input(&mut self, input: Value) -> SessionResult<()> {
        self.flash("_old_input", input)
    }

    /// Retrieves all old input or one nested field.
    pub fn get_old_input(&self, key: Option<&str>) -> Option<&Value> {
        let input = self.get("_old_input")?;
        match key {
            Some(key) => crate::support::Arr::get(input, key),
            None => Some(input),
        }
    }

    /// Checks for non-null old input at a key, or any entries in the old input bag.
    pub fn has_old_input(&self, key: Option<&str>) -> bool {
        match key {
            Some(key) => self
                .get_old_input(Some(key))
                .is_some_and(|value| !value.is_null()),
            None => match self.get_old_input(None) {
                Some(Value::Array(items)) => !items.is_empty(),
                Some(Value::Object(items)) => !items.is_empty(),
                _ => false,
            },
        }
    }

    /// Flashes one error bag while preserving other bags from this request.
    pub fn flash_errors(
        &mut self,
        bag: &str,
        messages: &crate::support::MessageBag,
    ) -> SessionResult<()> {
        let mut errors = self
            .get("errors")
            .cloned()
            .and_then(|value| serde_json::from_value::<crate::support::ViewErrorBag>(value).ok())
            .unwrap_or_default();
        errors.put(bag, messages.clone());
        self.flash("errors", serde_json::json!(errors))
    }

    pub fn previous_url(&self) -> Option<&str> {
        self.get("_previous.url").and_then(Value::as_str)
    }

    pub fn set_previous_url(&mut self, url: &str) -> SessionResult<()> {
        self.put("_previous.url", url.into())
    }

    pub fn previous_uri(&self) -> Result<Option<crate::support::Uri>, crate::support::InvalidUri> {
        self.previous_url().map(crate::support::Uri::of).transpose()
    }

    pub fn previous_route(&self) -> Option<&str> {
        self.get("_previous.route").and_then(Value::as_str)
    }

    pub fn set_previous_route(&mut self, name: Option<&str>) -> SessionResult<()> {
        self.put("_previous.route", name.into())
    }

    /// Records that the password for this session was confirmed.
    pub fn password_confirmed(&mut self) -> SessionResult<()> {
        self.put(PASSWORD_CONFIRMED_AT, confirmation_seconds().into())
    }

    /// 只在当前请求保留该值，保存时按旧闪存清除。
    pub fn now(&mut self, key: &str, value: Value) -> SessionResult<()> {
        self.put(key, value)?;
        let mut old = self.flash_keys("_flash.old");
        if !old.iter().any(|existing| existing == key) {
            old.push(key.to_owned());
        }
        self.set_flash("_flash.old", old);
        Ok(())
    }

    /// 与保存操作使用同一老化规则，可显式推进闪存生命周期。
    pub fn age_flash_data(&mut self) {
        age_attributes(&mut self.attributes);
        self.sync_token();
    }

    fn flash_keys(&self, key: &str) -> Vec<String> {
        flash_keys(&self.attributes, key)
    }

    fn set_flash(&mut self, key: &str, keys: Vec<String>) {
        insert(
            &mut self.attributes,
            key,
            Value::Array(keys.into_iter().map(Value::String).collect()),
        );
    }
}

impl Session for Store {
    fn get_name(&self) -> &str {
        &self.name
    }

    fn set_name(&mut self, name: &str) -> SessionResult<()> {
        self.name = name.to_owned();
        Ok(())
    }

    fn get_id(&self) -> &str {
        &self.id
    }

    fn set_id(&mut self, id: Option<&str>) -> SessionResult<()> {
        let next = match id.filter(|id| valid_id(id)) {
            Some(id) => id.to_owned(),
            None => random_id()?,
        };
        if next != self.id {
            self.id = next;
            self.write_mode = Write::New;
        }
        Ok(())
    }

    fn is_started(&self) -> bool {
        self.started
    }

    fn start(&mut self) -> SessionFuture<'_, SessionResult<()>> {
        Box::pin(async move {
            if self.started {
                return Ok(());
            }
            let payload = self.handler.read(&self.id).await?;
            self.start_with_payload(payload)
        })
    }

    fn save(&mut self) -> SessionFuture<'_, SessionResult<()>> {
        Box::pin(async move {
            self.destroy_replaced().await?;
            let mut attributes = self.attributes.clone();
            age_attributes(&mut attributes);
            let cache = {
                let cache = self.cache.lock().expect("session cache poisoned");
                (!cache.is_empty()).then(|| Value::Object(cache.clone().into_iter().collect()))
            };
            if let Some(cache) = cache {
                attributes.insert(CACHE_PAYLOAD_KEY.into(), cache);
            }
            let payload = serde_json::to_vec(&attributes).map_err(|_| SessionError::Encoding)?;
            if payload.len() > MAX_PAYLOAD_BYTES {
                return Err(SessionError::PayloadTooLarge);
            }
            self.handler
                .change(Change::Write {
                    id: self.id.clone(),
                    payload: payload.into(),
                    mode: self.write_mode,
                })
                .await?;
            self.write_mode = Write::Existing;
            for stale in std::mem::take(&mut self.stale_sessions) {
                self.handler
                    .change(Change::PruneOther {
                        user_id: stale.user_id,
                        except: self.id.clone(),
                        matches: stale.matches,
                    })
                    .await?;
            }
            attributes.remove(CACHE_PAYLOAD_KEY);
            self.attributes = attributes;
            self.sync_token();
            self.started = false;
            Ok(())
        })
    }

    fn all(&self) -> &BTreeMap<String, Value> {
        &self.attributes
    }
    fn exists(&self, key: &str) -> bool {
        self.get(key).is_some()
    }
    fn has(&self, key: &str) -> bool {
        self.get(key).is_some_and(|value| !value.is_null())
    }

    fn get(&self, key: &str) -> Option<&Value> {
        get(&self.attributes, key)
    }

    fn pull(&mut self, key: &str) -> Option<Value> {
        let value = remove(&mut self.attributes, key);
        if key == "_token" {
            self.sync_token();
        }
        value
    }

    fn put(&mut self, key: &str, value: Value) -> SessionResult<()> {
        insert(&mut self.attributes, key, value);
        if key == "_token" || key.starts_with("_token.") {
            self.sync_token();
        }
        Ok(())
    }

    fn forget(&mut self, keys: &[&str]) {
        for key in keys {
            self.pull(key);
        }
    }

    fn flush(&mut self) {
        self.attributes.clear();
        self.sync_token();
        self.cache.lock().expect("session cache poisoned").clear();
    }

    fn flash(&mut self, key: &str, value: Value) -> SessionResult<()> {
        self.put(key, value)?;
        self.keep(&[key]);
        Ok(())
    }

    fn reflash(&mut self) {
        let old = self.flash_keys("_flash.old");
        self.keep(&old.iter().map(String::as_str).collect::<Vec<_>>());
    }

    fn keep(&mut self, keys: &[&str]) {
        let mut new = self.flash_keys("_flash.new");
        for key in keys {
            if !new.iter().any(|existing| existing == key) {
                new.push((*key).to_owned());
            }
        }
        let mut old = self.flash_keys("_flash.old");
        old.retain(|key| !keys.contains(&key.as_str()));
        self.set_flash("_flash.new", new);
        self.set_flash("_flash.old", old);
    }

    fn token(&self) -> Option<&str> {
        self.get("_token").and_then(Value::as_str)
    }

    fn regenerate_token(&mut self) -> SessionResult<()> {
        self.put("_token", random_id()?.into())
    }

    fn migrate(&mut self, destroy: bool) -> SessionFuture<'_, SessionResult<()>> {
        Box::pin(async move {
            let next = random_id()?;
            if destroy {
                if self.replaced_id.is_some() {
                    self.destroy_replaced().await?;
                } else {
                    self.handler
                        .change(Change::Destroy(self.id.clone()))
                        .await?;
                }
            }
            self.id = next;
            self.write_mode = Write::New;
            Ok(())
        })
    }

    fn regenerate(&mut self, destroy: bool) -> SessionFuture<'_, SessionResult<()>> {
        Box::pin(async move {
            let token = random_id()?;
            self.migrate(destroy).await?;
            self.put("_token", token.into())
        })
    }

    fn invalidate(&mut self) -> SessionFuture<'_, SessionResult<()>> {
        Box::pin(async move {
            self.migrate(true).await?;
            self.flush();
            Ok(())
        })
    }
}

pub(crate) fn get<'a>(attributes: &'a BTreeMap<String, Value>, key: &str) -> Option<&'a Value> {
    attributes.get(key).or_else(|| {
        let (root, rest) = key.split_once('.')?;
        rest.split('.').try_fold(attributes.get(root)?, child)
    })
}

fn flash_keys(attributes: &BTreeMap<String, Value>, key: &str) -> Vec<String> {
    // 键列表损坏时不能按残余字符串删除或续存其他会话字段。
    get(attributes, key)
        .and_then(|keys| <Vec<String> as serde::Deserialize>::deserialize(keys).ok())
        .unwrap_or_default()
}

fn child<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map.get(key),
        Value::Array(items) => items.get(key.parse::<usize>().ok()?),
        _ => None,
    }
}

pub(crate) fn insert(attributes: &mut BTreeMap<String, Value>, key: &str, value: Value) {
    let mut segments = key.split('.');
    let mut parent = attributes
        .entry(segments.next().unwrap_or_default().into())
        .or_default();
    for segment in segments {
        parent = child_for_insert(parent, segment);
    }
    *parent = value;
}

fn child_for_insert<'a>(parent: &'a mut Value, segment: &str) -> &'a mut Value {
    let index = match &*parent {
        Value::Array(items) => segment
            .parse::<usize>()
            .ok()
            .filter(|index| *index <= items.len()),
        _ => None,
    };
    match (parent, index) {
        (Value::Array(items), Some(index)) => {
            if index == items.len() {
                items.push(Value::Null);
            }
            &mut items[index]
        }
        (Value::Object(items), _) => items.entry(segment).or_insert(Value::Null),
        (parent, _) => {
            // 非连续索引仍按关联数组处理，保留已存数据。
            let items = match std::mem::take(parent) {
                Value::Array(items) => items
                    .into_iter()
                    .enumerate()
                    .map(|(index, value)| (index.to_string(), value))
                    .collect(),
                _ => Map::new(),
            };
            *parent = Value::Object(items);
            parent
                .as_object_mut()
                .expect("object created above")
                .entry(segment)
                .or_insert(Value::Null)
        }
    }
}

pub(crate) fn remove(attributes: &mut BTreeMap<String, Value>, key: &str) -> Option<Value> {
    if let Some(value) = attributes.remove(key) {
        return Some(value);
    }
    let (root, rest) = key.split_once('.')?;
    let mut parent = attributes.get_mut(root)?;
    let mut segments = rest.split('.').peekable();
    while let Some(segment) = segments.next() {
        let last = segments.peek().is_none();
        match parent {
            Value::Object(map) if last => return map.remove(segment),
            Value::Array(items) if last => {
                let index = segment.parse::<usize>().ok()?;
                return items.get_mut(index).map(std::mem::take);
            }
            Value::Object(map) => parent = map.get_mut(segment)?,
            Value::Array(items) => parent = items.get_mut(segment.parse::<usize>().ok()?)?,
            _ => return None,
        }
    }
    None
}

fn random_id() -> SessionResult<String> {
    random_alphanumeric(ID_LENGTH).map_err(|_| SessionError::Random)
}

pub(crate) fn random_alphanumeric(length: usize) -> Result<String, aws_lc_rs::error::Unspecified> {
    const ALPHANUMERIC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
    let mut id = String::with_capacity(length);
    let mut bytes = zeroize::Zeroizing::new([0u8; 64]);
    while id.len() < length {
        aws_lc_rs::rand::fill(bytes.as_mut())?;
        for byte in bytes
            .iter()
            .copied()
            .filter(|byte| *byte < 248)
            .take(length - id.len())
        {
            id.push(char::from(
                ALPHANUMERIC[usize::from(byte) % ALPHANUMERIC.len()],
            ));
        }
    }
    Ok(id)
}

fn age_attributes(attributes: &mut Attributes) {
    for key in flash_keys(attributes, "_flash.old") {
        remove(attributes, &key);
    }
    let new = flash_keys(attributes, "_flash.new");
    insert(
        attributes,
        "_flash.old",
        Value::Array(new.into_iter().map(Value::String).collect()),
    );
    insert(attributes, "_flash.new", Value::Array(Vec::new()));
}
