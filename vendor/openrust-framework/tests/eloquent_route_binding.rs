use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::{extract::State, handler::Handler as _};
use openrust::{
    contracts::{
        config::Repository,
        container::Container as _,
        foundation::Application as _,
        http::{Kernel as _, Middleware},
    },
    database::{
        DatabaseError, DatabaseManager, Value as DbValue,
        eloquent::{
            Model, ModelMetadata, ModelState, NamedRelations, UniqueId,
            casts::{Attribute, AttributeCast},
            relations::{
                BelongsTo, BelongsToMany, HasMany, HasManyThrough, HasOne, HasOneThrough,
                MorphMany, MorphOne, MorphPivot, MorphTo, MorphToMany, Pivot,
            },
        },
    },
    foundation::{Application, configuration::Routing, http::Kernel},
    http::{HttpError, HttpFuture, BorrowedNext, Request, Response, StatusCode},
    routing::{
        BindingContext, ResourceAction, ResourceController, ResourceRegistration, RouteParameter,
        Router, RoutingError, SignatureMode, UrlError,
    },
    support::facades::{Route, Url},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

struct Ticket<const ULID: bool>(ModelState);

impl<const ULID: bool> Model for Ticket<ULID> {
    type Key = ::openrust::database::Value;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static UUID: ModelMetadata = ModelMetadata::new("route_tickets")
            .timestamps(None, None)
            .unique_id(UniqueId::Uuid)
            .unique_ids(&["id", "reference"]);
        static ULID_META: ModelMetadata = ModelMetadata::new("route_tickets")
            .timestamps(None, None)
            .unique_id(UniqueId::Ulid)
            .unique_ids(&["id", "reference"]);
        if ULID { &ULID_META } else { &UUID }
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}

async fn create_ticket<const ULID: bool>(db: &openrust::database::Connection) -> (String, String) {
    let mut ticket = Ticket::<ULID>::new_instance_on(db, Default::default()).unwrap();
    ticket.set_attribute("id", "0");
    let supplied = if ULID {
        "01arz3ndektsv4rrffq69g5fav"
    } else {
        "00000000-0000-4000-8000-000000000042"
    };
    ticket.set_attribute("reference", supplied);
    assert!(ticket.save().await.unwrap());
    assert_eq!(ticket.get_attribute("reference"), Some(&supplied.into()));

    let mut replica = ticket.replicate(&[]).await.unwrap();
    assert!(replica.get_key().is_none());
    assert!(replica.get_attribute("reference").is_none());
    assert!(replica.save().await.unwrap());
    let (Some(DbValue::Text(id)), Some(DbValue::Text(reference))) =
        (replica.get_key(), replica.get_attribute("reference"))
    else {
        panic!("replica must generate both identifiers");
    };
    assert_ne!(replica.get_key(), ticket.get_key());
    assert_ne!(id, reference);
    for value in [id, reference] {
        if ULID {
            assert_eq!(value.len(), 26);
            assert_eq!(value, &value.to_ascii_lowercase());
            assert!(ulid::Ulid::from_string(value).is_ok());
        } else {
            assert_eq!(uuid::Uuid::parse_str(value).unwrap().get_version_num(), 7);
        }
    }
    (id.clone(), reference.clone())
}

struct Account(ModelState);

impl Model for Account {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("route_accounts").timestamps(None, None);
        &META
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }

    fn named_relations() -> NamedRelations<Self> {
        NamedRelations::default()
            .nested("posts", || HasMany::<Self, Post>::new("id", "account_id"))
            .nested("items", || HasMany::<Self, Post>::new("id", "account_id"))
            .nested("directNotes", || {
                HasOne::<Self, ThroughNote>::new("id", "post_id")
            })
            .nested("ownedNotes", || {
                BelongsTo::<Self, ThroughNote>::new("owner_note_id", "id")
            })
            .morph_to("polymorphicNotes", || {
                MorphTo::new("owner_note_type", "owner_note_id")
                    .target::<ThroughNote>("note", "id")
                    .target::<Post>("post", "id")
            })
            .nested("morphNotes", || {
                MorphMany::<Self, ThroughNote>::new("id", "post_id", "owner_type", "account")
            })
            .nested("primaryNotes", || {
                MorphOne::<Self, ThroughNote>::new("id", "post_id", "owner_type", "account")
            })
            .nested("linkedNotes", || {
                HasManyThrough::<Self, Post, ThroughNote>::new("account_id", "post_id", "id", "id")
            })
            .nested("featuredNotes", || {
                HasOneThrough::<Self, Post, ThroughNote>::new("account_id", "post_id", "id", "id")
            })
            .nested("sharedPosts", || {
                BelongsToMany::<Self, Post>::new(
                    "route_post_links",
                    "owner_id",
                    "post_id",
                    "id",
                    "id",
                )
                .with_pivot(["link_kind"])
                .with_pivot_value("link_kind", "account")
                .unwrap()
            })
            .nested("managedPosts", || {
                MorphToMany::<Self, Post>::new(
                    "route_post_links",
                    "owner_id",
                    "post_id",
                    "id",
                    "id",
                    "link_kind",
                    "account",
                )
            })
    }
}

struct Post(ModelState);

impl Model for Post {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("route_posts")
            .timestamps(None, None)
            .soft_deletes("deleted_at");
        &META
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }
    fn state(&self) -> &ModelState {
        &self.0
    }
    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }

    fn attribute(name: &str) -> Option<Attribute> {
        match name {
            "slug" => Some(Attribute::get(|raw, _| match raw {
                Some(DbValue::Text(slug)) => Ok(slug.to_uppercase().into()),
                _ => Ok(DbValue::Null),
            })),
            "public_slug" => Some(Attribute::get(|_, attributes| {
                match attributes.get("slug") {
                    Some(DbValue::Text(slug)) => Ok(format!("public-{slug}").into()),
                    _ => Ok(DbValue::Null),
                }
            })),
            "broken_slug" => Some(Attribute::get(|_, _| Err(DatabaseError::InvalidScalar))),
            _ => None,
        }
    }

    fn casts() -> &'static [(&'static str, AttributeCast)] {
        &[("padded", AttributeCast::Integer)]
    }

    fn get_route_key_name() -> &'static str {
        "slug"
    }
}

struct Note(ModelState);

struct ThroughNote(ModelState);

impl Model for ThroughNote {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        Note::metadata()
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }
}

impl Model for Note {
    type Key = i64;
    type Create = openrust::database::eloquent::CreateBuilder<Self>;

    fn metadata() -> &'static ModelMetadata {
        static META: ModelMetadata = ModelMetadata::new("route_notes").timestamps(None, None);
        &META
    }

    fn from_state(state: ModelState) -> Self {
        Self(state)
    }

    fn state(&self) -> &ModelState {
        &self.0
    }

    fn state_mut(&mut self) -> &mut ModelState {
        &mut self.0
    }

    fn resolve_child_route_binding(
        binding: BindingContext<'_>,
    ) -> HttpFuture<'_, Result<Option<Self>, HttpError>> {
        Box::pin(async move {
            let Some(post) = binding.parent::<Post>() else {
                return Ok(None);
            };
            HasMany::<Post, Note>::new("id", "post_id")
                .resolve_route_binding(post, binding)
                .await
        })
    }
}

struct RequiresBoundPost;

impl Middleware for RequiresBoundPost {
    fn handle<'a>(
        &'a self,
        request: &'a mut Request,
        next: BorrowedNext<'a>,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            if request.route_model::<Post>("post").is_none() {
                return Err(HttpError::InvalidRequest);
            }
            Ok(next.run(request).await)
        })
    }
}

fn binding_groups(router: &mut Router) -> Result<(), RoutingError> {
    router
        .scope_bindings()
        .prefix("/group-models")
        .group(|router| {
            router
                .get("/accounts/{account}/posts/{post}", lookup)?
                .model::<Account>("account")?
                .model::<Post>("post")?;
            router
                .get("/override/{account}/{post:slug}", lookup)?
                .model::<Account>("account")?
                .model::<Post>("post")?
                .without_scoped_bindings();
            router
                .without_scoped_bindings()
                .prefix("/unscoped")
                .group(|router| {
                    router
                        .get("/{account}/{post:slug}", lookup)?
                        .model::<Account>("account")?
                        .model::<Post>("post")?;
                    router
                        .get("/override/{account}/{post}", lookup)?
                        .model::<Account>("account")?
                        .model::<Post>("post")?
                        .scope_bindings();
                    Ok(())
                })
        })?;
    router
        .get("/group-sibling/{account}/{post}", lookup)?
        .model::<Account>("account")?
        .model::<Post>("post")?;
    Ok(())
}

fn lookup(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let snapshot = (request.get_route_resolver().unwrap().0)();
        let facade_snapshot = request
            .with_container(async { openrust::support::facades::Request::get_route_resolver() })
            .await?
            .map(|resolver| (resolver.0)())
            .unwrap();
        assert_eq!(snapshot.name, facade_snapshot.name);
        assert_eq!(snapshot.parameters, facade_snapshot.parameters);
        assert_eq!(
            snapshot.metadata.as_ref().unwrap().uri,
            facade_snapshot.metadata.as_ref().unwrap().uri
        );
        let key = if request.route_model::<Post>("post").is_some() {
            "post"
        } else {
            "explicit"
        };
        let post = request
            .route_model::<Post>(key)
            .ok_or(HttpError::NotFound)?;
        for resolved in [snapshot, facade_snapshot] {
            assert_eq!(
                resolved.parameters.get(key).map(String::as_str),
                request.route(key)
            );
            let bound = resolved.models.get(key).unwrap().downcast::<Post>()?;
            assert!(std::ptr::eq(bound.as_ref(), post));
        }
        let Some(DbValue::Text(slug)) = post.get_attribute("slug") else {
            return Err(HttpError::InvalidRequest);
        };
        let named = RouteParameter::model("post", post)?;
        let positional = RouteParameter::positional_model(post)?;
        assert!(matches!(
            Url::route("missing-column", std::slice::from_ref(&named), false),
            Err(UrlError::MissingParameter)
        ));
        assert!(matches!(
            Url::route("broken-column", std::slice::from_ref(&named), false),
            Err(UrlError::ModelAttribute(DatabaseError::InvalidScalar))
        ));
        Response::json(
            StatusCode::OK,
            json!({
                "slug": slug,
                "by_id": Url::route("post-id", std::slice::from_ref(&named), false)?,
                "named_accessor": Url::route("post-accessor", std::slice::from_ref(&named), false)?,
                "position_accessor": Url::route("post-accessor", std::slice::from_ref(&positional), false)?,
                "by_cast": Url::route("post-cast", std::slice::from_ref(&named), false)?,
                "signed_accessor": Url::signed_route(
                    "post-accessor-signed", std::slice::from_ref(&named), None, SignatureMode::Relative
                )?,
                "signed": Url::signed_route("post-signed", &[named], None, SignatureMode::Relative)?,
                "by_slug": Url::route("post-slug", std::slice::from_ref(&positional), false)?,
                "action": Url::action("PostController@byId", &[positional], false)?,
            }),
        )
    })
}

fn empty(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::empty(StatusCode::NO_CONTENT)) })
}

fn custom_missing(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async { Ok(Response::empty(StatusCode::GONE)) })
}

fn through_note(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let note = [
            "linked_note",
            "featured_note",
            "direct_note",
            "owned_note",
            "polymorphic_note",
            "morph_note",
            "primary_note",
        ]
        .iter()
        .find_map(|name| request.route_model::<ThroughNote>(name))
        .ok_or(HttpError::NotFound)?;
        let id = match note.get_attribute("id") {
            Some(DbValue::Integer(id)) => *id,
            value => panic!("无效的 Note 主键 {value:?}"),
        };
        Response::json(StatusCode::OK, id)
    })
}

fn api() -> Result<(), RoutingError> {
    for (segment, parameter) in [("shared", "shared_post"), ("managed", "managed_post")] {
        Route::get_with(
            &format!("/pivot/{{account}}/{segment}/{{{parameter}:slug}}"),
            pivot_post,
            |route| {
                route
                    .model::<Account>("account")?
                    .model::<Post>(parameter)?;
                Ok(())
            },
        )?;
    }
    for (segment, parameter) in [
        ("linked", "linked_note"),
        ("featured", "featured_note"),
        ("direct", "direct_note"),
        ("owned", "owned_note"),
        ("polymorphic", "polymorphic_note"),
        ("morph", "morph_note"),
        ("primary", "primary_note"),
    ] {
        Route::get_with(
            &format!("/through/{{account}}/{segment}/{{{parameter}:uuid}}"),
            through_note,
            |route| {
                route
                    .model::<Account>("account")?
                    .model::<ThroughNote>(parameter)?;
                Ok(())
            },
        )?;
    }
    Route::get_with("/uuid/{ticket}", empty, |route| {
        route.model::<Ticket<false>>("ticket")?;
        Ok(())
    })?;
    Route::get_with("/ulid/{ticket:reference}", empty, |route| {
        route.model::<Ticket<true>>("ticket")?;
        Ok(())
    })?;
    Route::get_with("/accounts/{account}/posts/{post:slug}", lookup, |route| {
        route
            .model::<Account>("account")?
            .model::<Post>("post")?
            .middleware(Arc::new(RequiresBoundPost));
        Ok(())
    })?;
    Route::get_with("/unscoped/{account}/{post:slug}", lookup, |route| {
        route
            .model::<Account>("account")?
            .model::<Post>("post")?
            .without_scoped_bindings();
        Ok(())
    })?;
    Route::get_with("/scoped/{account}/{post}", lookup, |route| {
        route
            .model::<Account>("account")?
            .model::<Post>("post")?
            .scope_bindings();
        Ok(())
    })?;
    Route::get_with("/id/{post:id}", lookup, |route| {
        route
            .model::<Post>("post")?
            .name("post-id")
            .set_action("PostController@byId")?;
        Ok(())
    })?;
    Route::get_with("/signed/{post:id}", lookup, |route| {
        route
            .model::<Post>("post")?
            .name("post-signed")
            .middleware_name("signed:relative");
        Ok(())
    })?;
    for (path, name) in [
        ("/accessor/{post:public_slug}", "post-accessor"),
        ("/cast/{post:padded}", "post-cast"),
        ("/broken/{post:broken_slug}", "broken-column"),
    ] {
        Route::get_with(path, empty, |route| {
            route.name(name);
            Ok(())
        })?;
    }
    Route::get_with("/signed-accessor/{post:public_slug}", empty, |route| {
        route
            .name("post-accessor-signed")
            .middleware_name("signed:relative");
        Ok(())
    })?;
    Route::get_with("/missing-column/{post:unknown}", lookup, |route| {
        route.name("missing-column");
        Ok(())
    })?;
    Route::get_with("/trashed/{post}", lookup, |route| {
        route.model::<Post>("post")?.with_trashed();
        Ok(())
    })?;
    Route::get_with("/missing/{post}", lookup, |route| {
        route.model::<Post>("post")?.missing(custom_missing);
        Ok(())
    })
}

fn pivot_post(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let pivot_loaded = if let Some(post) = request.route_model::<Post>("shared_post") {
            post.get_relation::<Pivot>("pivot").is_some()
        } else {
            let post = request
                .route_model::<Post>("managed_post")
                .ok_or(HttpError::NotFound)?;
            post.get_relation::<MorphPivot>("pivot").is_some()
        };
        Response::json(
            StatusCode::OK,
            json!({
                "pivot_loaded": pivot_loaded
            }),
        )
    })
}

struct ResourceProvider;

impl openrust::support::ServiceProvider for ResourceProvider {
    fn register<'a>(
        &'a mut self,
        app: &'a Application,
    ) -> HttpFuture<'a, openrust::support::ProviderResult> {
        Box::pin(async move {
            app.container()
                .bind::<PostResource, _>(|_| Ok(Arc::new(PostResource)))?;
            Ok(())
        })
    }
}

struct PostResource;

impl PostResource {
    fn index(&self, _: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
        Box::pin(async { Ok(Response::empty(StatusCode::NO_CONTENT)) })
    }

    fn member<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            let post = request
                .route_model::<Post>("item")
                .ok_or(HttpError::NotFound)?;
            let Some(DbValue::Text(slug)) = post.get_attribute("slug") else {
                return Err(HttpError::NotFound);
            };
            Response::json(StatusCode::OK, json!({"slug":slug}))
        })
    }
}

impl PostResource {
    fn nested<'a>(
        &'a self,
        request: &'a mut Request,
    ) -> HttpFuture<'a, Result<Response, HttpError>> {
        Box::pin(async move {
            request
                .route_model::<Account>("account")
                .ok_or(HttpError::NotFound)?;
            request
                .route_model::<Post>("post")
                .ok_or(HttpError::NotFound)?;
            if request.route("note").is_some() {
                request
                    .route_model::<Note>("note")
                    .ok_or(HttpError::NotFound)?;
            }
            Ok(Response::empty(StatusCode::OK))
        })
    }
}

fn resource_missing(_: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async {
        Ok(
            openrust::support::facades::Redirect::route("items.index", &[], Default::default())?
                .into(),
        )
    })
}

fn resource_routes() -> Result<(), RoutingError> {
    use ResourceAction::{Destroy, Edit, Index, Show, Update};

    let resource = || {
        ResourceController::new()
            .only(&[Index, Show, Edit, Update, Destroy])
            .action(Index, PostResource::index)
            .action(Show, PostResource::member)
            .action(Edit, PostResource::member)
            .action(Update, PostResource::member)
            .action(Destroy, PostResource::member)
    };
    Route::resource(
        "items",
        resource()
            .with_trashed()
            .missing(resource_missing)
            .configure(|action, route| {
                if action != Index {
                    route.model::<Post>("item")?;
                }
                Ok(())
            }),
    )?;
    let archived = |name: &'static str| {
        ResourceRegistration::new(
            name,
            resource()
                .only(&[Show, Edit, Update, Destroy])
                .parameters(&[(name, "item")])
                .configure(|_, route| {
                    route.model::<Post>("item")?;
                    Ok(())
                }),
        )
    };
    Route::soft_deletable_resources([archived("archived"), archived("historic")])?;
    Route::api_resource(
        "accounts.archive",
        resource()
            .only(&[Index, Show, Destroy])
            .parameters(&[("archive", "item")])
            .scoped(&[("item", "slug")])
            .with_trashed_for(&[Destroy])
            .missing(resource_missing)
            .configure(|action, route| {
                route.model::<Account>("account")?;
                if action != Index {
                    route.model::<Post>("item")?;
                }
                Ok(())
            }),
    )?;
    Ok(())
}

fn nested_resources() -> Result<(), RoutingError> {
    use ResourceAction::{Edit, Show};

    let pair = || {
        ResourceController::new()
            .only(&[Show])
            .action(Show, PostResource::nested)
            .configure(|_, route| {
                route.model::<Account>("account")?.model::<Post>("post")?;
                Ok(())
            })
    };
    let triple = || {
        pair().configure(|_, route| {
            route
                .model::<Account>("account")?
                .model::<Post>("post")?
                .model::<Note>("note")?;
            Ok(())
        })
    };
    Route::resource("plain/accounts.posts", pair())?;
    Route::resource("scope/accounts.posts", pair().scoped(&[]))?;
    Route::resource(
        "partial/accounts.posts.notes",
        triple().scoped(&[("post", "slug")]),
    )?;
    Route::resource(
        "replaced/accounts.posts.notes",
        triple()
            .scoped(&[("post", "id")])
            .scoped(&[("note", "uuid")]),
    )?;
    Route::resource(
        "optout/accounts.posts",
        pair().scoped(&[]).configure(|_, route| {
            route
                .model::<Account>("account")?
                .model::<Post>("post")?
                .without_scoped_bindings();
            Ok(())
        }),
    )?;
    Route::group(openrust::routing::RouteGroup::new(), |router| {
        router
            .without_scoped_bindings()
            .prefix("required")
            .group(|router| router.resource("accounts.posts", pair().scope_bindings()))?;
        router
            .scope_bindings()
            .prefix("independent")
            .group(|router| {
                router.resource(
                    "accounts.posts",
                    pair()
                        .action(Edit, PostResource::nested)
                        .only(&[Show, Edit])
                        .scoped(&[("post", "slug")])
                        .without_scoped_bindings(),
                )
            })
    })?;
    Route::resource("restore/accounts.posts", pair())?
        .scoped(&[("post", "slug")])
        .without_scoped_bindings()
        .scope_bindings()
        .register()?;
    Route::resource("facade-independent/accounts.posts", pair())?
        .scoped(&[("post", "slug")])
        .without_scoped_bindings()
        .register()?;
    Ok(())
}

fn web() -> Result<(), RoutingError> {
    resource_routes()?;
    nested_resources()?;
    Route::model::<Post>("explicit")?;
    Route::bind("alias", |binding| {
        Box::pin(async move { Ok(Some(binding.value().to_uppercase())) })
    })?;
    Route::get_with("/posts/{explicit}", lookup, |route| {
        route.name("post-slug");
        Ok(())
    })?;
    Route::get("/alias/{alias}", alias)?;
    Ok(())
}

fn alias(request: &mut Request) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        Response::json(
            StatusCode::OK,
            json!({"alias":request.route_model::<String>("alias")}),
        )
    })
}

async fn transport(
    State(kernel): State<Arc<Kernel>>,
    request: axum::extract::Request,
) -> axum::response::Response {
    kernel.handle_transport(request).await
}

async fn request(address: SocketAddr, path: &str, status: u16) -> String {
    exchange(address, "GET", path, status)
        .await
        .split_once("\r\n\r\n")
        .unwrap()
        .1
        .to_owned()
}

async fn exchange(address: SocketAddr, method: &str, path: &str, status: u16) -> String {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all(format!("{method} {path} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nConnection: close\r\n\r\n").as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with(&format!("HTTP/1.1 {status} ")), "{path} {response}");
        response
    }).await.unwrap()
}

async fn verify(config: Value) {
    let root = tempfile::tempdir().unwrap();
    let application = || {
        Application::configure(root.path().to_owned())
            .with_config(|_, _| {
                Ok([(
                    "app".into(),
                    json!({"key":"a".repeat(32), "locale":"en", "fallback_locale":"en"}),
                )]
                .into())
            })
            .with_providers(vec![Box::new(ResourceProvider)])
            .with_routing(Routing::default().api(api).api(binding_groups).web(web))
            .create()
            .unwrap()
    };
    assert_eq!(
        application()
            .handle_command(&["route:cache".into()])
            .await
            .unwrap(),
        0
    );
    let mut app = application();
    app.boot().await.unwrap();
    let repository = app.container().get::<dyn Repository>("config").unwrap();
    repository
        .set("database.default", json!("route_test"))
        .unwrap();
    repository
        .set("database.connections.route_test", config)
        .unwrap();
    let connection = app
        .container()
        .make::<DatabaseManager>()
        .unwrap()
        .connection(None)
        .unwrap();
    for sql in [
        "DROP TABLE IF EXISTS route_notes",
        "DROP TABLE IF EXISTS route_post_links",
        "DROP TABLE IF EXISTS route_tickets",
        "DROP TABLE IF EXISTS route_posts",
        "DROP TABLE IF EXISTS route_accounts",
        "CREATE TABLE route_tickets (id VARCHAR(36) PRIMARY KEY, reference VARCHAR(36) NOT NULL UNIQUE)",
        "CREATE TABLE route_accounts (id BIGINT PRIMARY KEY, owner_note_id BIGINT, owner_note_type VARCHAR(20))",
        "CREATE TABLE route_posts (id BIGINT PRIMARY KEY, account_id BIGINT, slug VARCHAR(40), padded VARCHAR(12), deleted_at VARCHAR(30))",
        "CREATE TABLE route_notes (id BIGINT PRIMARY KEY, post_id BIGINT NOT NULL, uuid VARCHAR(20) NOT NULL, owner_type VARCHAR(20))",
        "CREATE TABLE route_post_links (owner_id BIGINT NOT NULL, post_id BIGINT NOT NULL, link_kind VARCHAR(20) NOT NULL)",
        "INSERT INTO route_notes VALUES (8, 1, 'abc', 'account'), (9, 2, 'xyz', 'account'), (10, 3, 'removed', 'account'), (11, 1, 'other-kind', 'project')",
        "INSERT INTO route_accounts VALUES (1, 8, 'note'), (2, NULL, NULL), (3, 8, 'post')",
        "INSERT INTO route_post_links VALUES (1, 2, 'account'), (1, 1, 'other'), (1, 3, 'account')",
        "INSERT INTO route_posts VALUES (1, 1, 'first', '007', NULL), (2, 2, 'second', '008', NULL), (3, 1, 'deleted', '009', '2026-01-01 00:00:00')",
    ] {
        connection.statement(sql, &[]).await.unwrap();
    }
    let (uuid, _) = create_ticket::<false>(&connection).await;
    let (_, ulid_reference) = create_ticket::<true>(&connection).await;
    connection
        .statement(
            "INSERT INTO route_tickets VALUES ('bad-uuid', 'bad-ulid')",
            &[],
        )
        .await
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            transport.with_state(Arc::new(kernel)).into_make_service(),
        )
        .await
        .unwrap();
    });
    for segment in ["linked", "featured"] {
        assert_eq!(
            request(address, &format!("/api/through/1/{segment}/abc"), 200).await,
            "8"
        );
        request(address, &format!("/api/through/1/{segment}/xyz"), 404).await;
        request(address, &format!("/api/through/1/{segment}/removed"), 404).await;
    }
    for segment in ["direct", "owned", "morph", "primary"] {
        assert_eq!(
            request(address, &format!("/api/through/1/{segment}/abc"), 200).await,
            "8"
        );
        request(address, &format!("/api/through/1/{segment}/xyz"), 404).await;
    }
    for segment in ["morph", "primary"] {
        request(
            address,
            &format!("/api/through/1/{segment}/other-kind"),
            404,
        )
        .await;
    }
    request(address, "/api/through/2/owned/xyz", 404).await;
    assert_eq!(
        request(address, "/api/through/1/polymorphic/abc", 200).await,
        "8"
    );
    request(address, "/api/through/1/polymorphic/xyz", 404).await;
    request(address, "/api/through/2/polymorphic/abc", 404).await;
    request(address, "/api/through/3/polymorphic/abc", 404).await;
    for segment in ["shared", "managed"] {
        let body = request(address, &format!("/api/pivot/1/{segment}/second"), 200).await;
        let result: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(result["pivot_loaded"], true);
        request(address, &format!("/api/pivot/1/{segment}/first"), 404).await;
        request(address, &format!("/api/pivot/1/{segment}/deleted"), 404).await;
        request(address, &format!("/api/pivot/2/{segment}/second"), 404).await;
    }

    for (path, slug) in [
        ("/posts/first", "first"),
        ("/api/id/1", "first"),
        ("/api/accounts/1/posts/first", "first"),
        ("/api/unscoped/1/second", "second"),
        ("/api/scoped/2/second", "second"),
        ("/api/group-models/accounts/2/posts/second", "second"),
        ("/api/group-models/unscoped/1/second", "second"),
        ("/api/group-models/override/1/second", "second"),
        ("/api/group-sibling/1/second", "second"),
        ("/api/trashed/deleted", "deleted"),
    ] {
        let response = request(address, path, 200).await;
        assert_eq!(
            serde_json::from_str::<Value>(&response).unwrap()["slug"],
            slug
        );
    }
    for (method, path) in [
        ("GET", "/items/deleted"),
        ("GET", "/items/deleted/edit"),
        ("PUT", "/items/deleted"),
        ("PATCH", "/items/deleted"),
        ("DELETE", "/accounts/1/archive/deleted"),
    ] {
        exchange(address, method, path, 200).await;
    }
    for (method, path) in [
        ("GET", "/items/absent"),
        ("DELETE", "/items/deleted"),
        ("GET", "/accounts/1/archive/deleted"),
        ("GET", "/accounts/2/archive/first"),
        ("GET", "/accounts/42/archive/first"),
    ] {
        let response = exchange(address, method, path, 302).await;
        let location = response
            .lines()
            .find_map(|line| line.strip_prefix("location: "))
            .expect("redirect should include a location");
        assert!(location.ends_with("/items"), "{response}");
    }
    request(address, "/items", 204).await;
    request(address, "/accounts/42/archive", 404).await;
    for path in ["archived", "historic"] {
        for (method, suffix) in [("GET", ""), ("GET", "/edit"), ("PUT", "")] {
            exchange(address, method, &format!("/{path}/deleted{suffix}"), 200).await;
        }
        exchange(address, "DELETE", &format!("/{path}/deleted"), 404).await;
    }

    let scopes: Value = serde_json::from_str(include_str!(
        "../../../.agents/project/audits/controllers-tutorial/nested-scopes-oracle.json"
    ))
    .unwrap();
    for row in scopes.as_array().unwrap() {
        let path = row["uri"].as_str().unwrap();
        let status = u16::try_from(row["status"].as_u64().unwrap()).unwrap();
        request(address, path, status).await;
    }
    for (path, status) in [
        ("/required/accounts/1/posts/first", 200),
        ("/required/accounts/1/posts/second", 404),
        ("/independent/accounts/1/posts/second", 200),
        ("/independent/accounts/1/posts/second/edit", 200),
        ("/independent/accounts/1/posts/unknown", 404),
        ("/independent/accounts/1/posts/2", 404),
        ("/restore/accounts/1/posts/first", 200),
        ("/restore/accounts/1/posts/second", 404),
        ("/facade-independent/accounts/1/posts/second", 200),
    ] {
        request(address, path, status).await;
    }
    let generated: Value =
        serde_json::from_str(&request(address, "/posts/first", 200).await).unwrap();
    assert_eq!(generated["by_id"], "/api/id/1");
    assert_eq!(generated["action"], generated["by_id"]);
    assert_eq!(generated["by_slug"], "/posts/FIRST");
    assert_eq!(generated["named_accessor"], "/api/accessor/public-first");
    assert_eq!(generated["position_accessor"], generated["named_accessor"]);
    assert_eq!(generated["by_cast"], "/api/cast/7");
    request(address, generated["named_accessor"].as_str().unwrap(), 204).await;
    let signed_accessor = generated["signed_accessor"].as_str().unwrap();
    assert!(signed_accessor.starts_with("/api/signed-accessor/public-first?signature="));
    request(address, signed_accessor, 204).await;
    request(
        address,
        &signed_accessor.replace("public-first", "public-second"),
        403,
    )
    .await;
    request(address, generated["by_id"].as_str().unwrap(), 200).await;
    request(address, "/api/id/first", 404).await;
    let signed = generated["signed"].as_str().unwrap();
    assert!(signed.starts_with("/api/signed/1?signature="));
    request(address, signed, 200).await;
    request(
        address,
        &signed.replacen("/signed/1?", "/signed/2?", 1),
        403,
    )
    .await;
    for path in [
        "/posts/deleted",
        "/api/id/1x",
        "/api/id/18446744073709551615",
        "/api/accounts/1/posts/second",
        "/api/accounts/42/posts/first",
        "/api/scoped/1/second",
        "/api/group-models/accounts/1/posts/second",
        "/api/group-models/unscoped/override/1/second",
    ] {
        request(address, path, 404).await;
    }
    request(address, &format!("/api/uuid/{uuid}"), 204).await;
    request(address, &format!("/api/ulid/{ulid_reference}"), 204).await;
    request(address, "/api/uuid/bad-uuid", 404).await;
    request(address, "/api/ulid/bad-ulid", 404).await;
    request(address, "/api/missing/absent", 410).await;
    assert_eq!(
        request(address, "/alias/test", 200).await,
        r#"{"alias":"TEST"}"#
    );
    server.abort();
    for table in [
        "route_post_links",
        "route_notes",
        "route_posts",
        "route_accounts",
        "route_tickets",
    ] {
        connection
            .statement(&format!("DROP TABLE {table}"), &[])
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn eloquent_bindings_run_in_http_middleware_on_sqlite() {
    verify(json!({"driver":"sqlite","database":":memory:"})).await;
}

#[tokio::test]
async fn eloquent_bindings_run_in_http_middleware_on_mysql() {
    let url = std::env::var("TEST_ELOQUENT_MYSQL_URL").ok();
    assert!(url.is_some() || std::env::var_os("REQUIRE_ELOQUENT_MYSQL").is_none());
    if let Some(url) = url {
        verify(json!({"url":url})).await;
    }
}
