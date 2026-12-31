use std::{
    collections::{BTreeMap, BTreeSet},
    net::SocketAddr,
    sync::Arc,
    time::Duration,
};

use openrust::{
    contracts::http::Kernel as _,
    database::DatabaseManager,
    foundation::{
        configuration::{ApplicationBuilder, Routing},
        http::Kernel,
    },
    http::UploadedFile,
    prelude::*,
    testing::TestApp,
    validation::{Field, Rule, RuleError, ValidationRule},
};
use serde_json::{Value, json};
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::timeout,
};

#[openrust::input]
struct Address {
    #[validate(required, min_length(2), label = "city name")]
    city: String,
    #[transform(uppercase)]
    #[validate(min_length(2), max_length(2))]
    country: String,
    #[validate(confirmed)]
    code: String,
}

#[openrust::input]
struct Item {
    #[validate(required, min_length(3))]
    label: String,
    #[serde(default)]
    details: Option<Details>,
}

#[openrust::input]
struct Details {
    #[validate(each(min_length(3)))]
    notes: Vec<String>,
    contact: Address,
}

#[openrust::input]
#[validate(anyone)]
struct Order {
    shipping: Address,
    billing: Option<Box<Address>>,
    #[serde(default)]
    items: Vec<Item>,
    #[validate]
    #[serde(default)]
    translations: BTreeMap<String, Item>,
}

#[openrust::input]
#[validate(anyone)]
struct Assignment {
    #[validate(
        each(integer, rule(Rule::exists_named("tags", Some("id"))).message("Unknown tag at :position.")).label("tag"),
        bail,
        min_items(1),
        max_items(2).message("Choose at most :max :attribute."),
        list,
        label = "tags",
    )]
    tags: Vec<u64>,
    #[validate(
        allowed_keys("en", "fr"),
        required_keys("en"),
        each(nullable, max_length(5))
    )]
    titles: BTreeMap<String, Option<String>>,
}

#[openrust::input]
#[validate(anyone)]
struct RoleSelection {
    #[validate(
        required,
        contains("member", "01").message("Pick the required :attribute."),
        doesnt_contain("owner"),
        distinct,
        label = "account roles",
        each(max_length(8).message(":Attribute #:position exceeds :max characters.")).label("role"),
    )]
    roles: Vec<String>,
    #[validate(contains("1"), doesnt_contain("2"), distinct)]
    priorities: Vec<u64>,
    #[validate(contains(1), distinct)]
    flags: BTreeMap<String, bool>,
    #[validate(contains(1), distinct)]
    raw: Vec<Value>,
    #[validate(each(contains("yes")))]
    toggles: BTreeMap<String, Vec<bool>>,
    #[validate(label = "primary role")]
    primary: Option<String>,
    #[validate(
        label = "confirmed role",
        rule(Rule::parse("same:primary").unwrap()).message(":Attribute must match :other."),
    )]
    confirmation: Option<String>,
}

#[openrust::input]
#[validate(anyone)]
struct Tickets {
    #[serde(alias = "ticketCount")]
    #[validate(
        required,
        label = "ticket quantity",
        invalid = "Enter a whole :attribute."
    )]
    quantity: u32,
    #[serde(default)]
    #[validate(each(each(nullable).label("count").invalid(":Attribute in batch :position is invalid.")).invalid("Batch :position must be a map."))]
    batches: Vec<BTreeMap<String, u32>>,
    #[serde(alias = "requestedSeats")]
    #[validate(invalid = "The seat count must be a whole number.")]
    seats: Option<u32>,
    #[serde(default, deserialize_with = "deserialize_hex")]
    #[validate(invalid = "Enter a hexadecimal extra value.")]
    extra: u32,
    #[serde(default, with = "hex_field", alias = "second-extra")]
    #[validate(invalid = "Enter a hexadecimal second value.")]
    extra_alt: u32,
    #[serde(alias = "recipient")]
    contact: Option<TicketContact>,
}

struct RejectBusinessValue;

impl ValidationRule for RejectBusinessValue {
    async fn validate(&self, field: &Field<'_>) -> Result<(), RuleError> {
        Err(field.reject("Rejected by the business rule."))
    }
}

#[openrust::input]
#[validate(anyone)]
struct Transfer {
    #[serde(alias = "transferAmount")]
    #[validate(required, RejectBusinessValue, invalid = "Enter a whole amount.")]
    amount: u32,
    #[validate(RejectBusinessValue)]
    currency: String,
}

#[openrust::input]
#[validate(anyone)]
struct ShipmentQuote {
    #[serde(alias = "parcelWeight")]
    #[validate(invalid = "Enter a whole weight.")]
    weight: u32,
    #[serde(alias = "address")]
    #[validate(invalid = "Enter a destination.")]
    destination: Destination,
    #[validate(required_if(destination.country, "GB"))]
    postal_code: Option<String>,
    #[validate(required_if(weight, 0))]
    zero_weight_reason: Option<String>,
    #[serde(default)]
    options: BTreeSet<Option<u32>>,
    #[validate(required_if(options, json!([null, 3])))]
    option_notes: Option<String>,
}

#[openrust::input]
struct Destination {
    #[serde(alias = "country-code")]
    #[transform(uppercase)]
    #[validate(required)]
    country: String,
}

#[openrust::input]
struct ReferenceNames {
    status: String,
    #[serde(alias = "legacy")]
    _status: String,
    __status: String,
}

#[openrust::input]
#[validate(anyone)]
struct ReferenceInput {
    labels: ReferenceNames,
    #[validate(required_if(labels.status, "required"))]
    plain: Option<String>,
    #[validate(required_if(labels._status, "required"))]
    private: Option<String>,
    #[validate(required_if(labels.__status, "required"))]
    internal: Option<String>,
}

#[openrust::query]
struct ReferenceQuery {
    #[default = 2]
    page: u32,
    #[serde(rename = "overridePage")]
    #[default = 7]
    _page: u32,
}

#[openrust::query]
struct IndexedQuery {
    ids: Vec<u32>,
}

async fn reference_input(Valid(input): Valid<ReferenceInput>) -> Json<Value> {
    Json(json!({
        "status":[input.labels.status, input.labels._status, input.labels.__status],
        "notes":[input.plain, input.private, input.internal]
    }))
}

async fn reference_query(Query(query): Query<ReferenceQuery>) -> Json<Value> {
    Json(json!({"page":query.page, "overridePage":query._page}))
}

async fn indexed_query(Query(query): Query<IndexedQuery>) -> Json<Value> {
    Json(json!({"ids": query.ids}))
}

#[openrust::input]
struct TicketContact {
    #[serde(alias = "seat-id")]
    #[validate(invalid = "Enter a whole seat identifier.")]
    id: u32,
    #[validate(invalid = "Choose a contact preference.")]
    notify: bool,
    #[serde(alias = "display")]
    #[validate(min_length(3))]
    name: Option<String>,
}

#[openrust::input]
struct UploadedDocument {
    #[serde(alias = "attachment")]
    #[validate(required, rule(Rule::file().max(1)))]
    document: Option<String>,
}

#[openrust::input]
#[validate(anyone)]
struct AliasedUpload {
    #[serde(alias = "payload")]
    input: UploadedDocument,
    #[serde(default)]
    files: Vec<UploadedFile>,
}

fn deserialize_hex<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u32, D::Error> {
    let value = <String as serde::Deserialize>::deserialize(input)?;
    assert_ne!(value, "unselected-decoder-sentinel");
    u32::from_str_radix(&value, 16).map_err(serde::de::Error::custom)
}

mod hex_field {
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u32, D::Error> {
        super::deserialize_hex(input)
    }
}

#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, Enum)]
#[serde(rename_all = "snake_case")]
enum Visibility {
    Draft,
    #[serde(alias = "live")]
    Published,
    TeamOnly,
}

#[derive(serde::Deserialize, Newtype)]
struct CategoryId(i64);

#[derive(serde::Deserialize, Newtype)]
struct PostTitle(String);

#[openrust::input]
#[validate(anyone)]
struct StorePost {
    #[validate(one_of("published", "team_only"))]
    visibility: Visibility,
    #[validate(min_value(1), max_value(100))]
    category_id: CategoryId,
    #[validate(distinct, each(min_value(1)))]
    related: Vec<CategoryId>,
    #[serde(default)]
    #[validate(distinct)]
    history: Vec<Visibility>,
    #[transform(uppercase)]
    #[validate(min_length(2))]
    title: Option<PostTitle>,
}

#[openrust::input]
struct TagGroup {
    #[transform(lowercase)]
    #[validate(max_items(2).message("Submit at most :max tags."), distinct.message("Tags must be distinct."))]
    tags: BTreeSet<String>,
}

#[openrust::input]
#[validate(anyone)]
struct SetSelection {
    group: TagGroup,
    #[validate(min_items(2), each(min_value(1)))]
    options: BTreeSet<u32>,
}

async fn order(Valid(input): Valid<Order>) -> Json<Value> {
    let notes: Vec<_> = input
        .items
        .iter()
        .filter_map(|item| item.details.as_ref())
        .map(|details| (&details.notes, &details.contact.city))
        .collect();
    Json(json!({
        "notes": notes,
        "city": input.shipping.city,
        "country": input.shipping.country,
        "code": input.shipping.code,
        "billing": input.billing.as_ref().map(|address| &address.city),
        "items": input.items.iter().map(|item| &item.label).collect::<Vec<_>>(),
        "translations": input.translations.iter().map(|(key, item)| (key, &item.label)).collect::<BTreeMap<_, _>>(),
    }))
}

async fn assignment(Valid(input): Valid<Assignment>) -> Json<Value> {
    Json(json!({"tags": input.tags, "titles": input.titles}))
}

async fn select_roles(Valid(input): Valid<RoleSelection>) -> Json<Value> {
    let mut value = json!({
        "roles": input.roles,
        "priorities": input.priorities,
        "flags": input.flags,
        "raw": input.raw,
        "toggles": input.toggles,
    });
    if let Some(primary) = input.primary {
        value["primary"] = json!(primary);
    }
    if let Some(confirmation) = input.confirmation {
        value["confirmation"] = json!(confirmation);
    }
    Json(value)
}

async fn reserve(Valid(input): Valid<Tickets>) -> Json<Value> {
    ticket_count(input)
}

async fn transfer(Valid(input): Valid<Transfer>) -> Json<Value> {
    Json(json!({"amount":input.amount,"currency":input.currency}))
}

async fn quote_shipment(Valid(input): Valid<ShipmentQuote>) -> Json<Value> {
    Json(json!({"weight":input.weight,"country":input.destination.country}))
}

fn preview(request: &mut Request) -> HttpFuture<'_, Result<Json<Value>, HttpError>> {
    Box::pin(async move { Ok(ticket_count(request.parse().await?)) })
}

fn ticket_count(input: Tickets) -> Json<Value> {
    let mut response = json!({"quantity": input.quantity, "batches": input.batches});
    if let Some(seats) = input.seats {
        response["seats"] = json!(seats);
    }
    if input.extra != 0 {
        response["extra"] = json!(input.extra);
    }
    if let Some(contact) = input.contact {
        response["contact"] = json!({"id":contact.id,"notify":contact.notify,"name":contact.name});
    }
    Json(response)
}

async fn upload(Valid(input): Valid<AliasedUpload>) -> Json<Value> {
    let mut response = json!({"text": input.input.document});
    if !input.files.is_empty() {
        response["files"] = json!(
            input
                .files
                .iter()
                .map(UploadedFile::get_client_original_name)
                .collect::<Vec<_>>()
        );
    }
    Json(response)
}

async fn store_post(Valid(input): Valid<StorePost>) -> Json<Value> {
    let mut value = json!({
        "visibility": input.visibility,
        "category": input.category_id.0,
        "related": input.related.iter().map(|id| id.0).collect::<Vec<_>>()
    });
    if let Some(title) = input.title {
        value["title"] = json!(title.0);
    }
    if !input.history.is_empty() {
        value["history"] = json!(input.history);
    }
    Json(value)
}

async fn show_category(Params(id): Params<CategoryId>) -> Json<Value> {
    Json(json!(id.0))
}

async fn category_link(Params(id): Params<CategoryId>) -> Json<Value> {
    Json(json!(openrust::url::route(show_category, id).unwrap()))
}

#[openrust::input]
#[validate(anyone)]
struct TextSets {
    #[transform(lowercase)]
    #[validate(each(min_length(2)))]
    names: std::collections::HashSet<String>,
    #[transform(uppercase)]
    #[validate(each(min_length(2)))]
    codes: indexmap::IndexSet<String>,
}

#[openrust::input]
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct SetMember {
    #[serde(alias = "title")]
    #[transform(uppercase)]
    #[validate(min_length(2))]
    name: String,
}

#[openrust::input]
#[validate(anyone)]
struct MemberSet {
    members: BTreeSet<SetMember>,
}

async fn save_members(Valid(input): Valid<MemberSet>) -> Json<Value> {
    Json(json!(
        input
            .members
            .into_iter()
            .map(|member| member.name)
            .collect::<Vec<_>>()
    ))
}

#[openrust::input]
struct Contact {
    id: u32,
    #[validate(min_length(2))]
    name: String,
}

impl PartialEq for Contact {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}
impl Eq for Contact {}
impl std::hash::Hash for Contact {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        state.write_u32(self.id);
    }
}

#[openrust::input]
#[validate(anyone)]
struct Contacts {
    contacts: indexmap::IndexSet<Contact>,
}

#[openrust::input]
#[derive(PartialEq, Eq)]
struct ContactGroup {
    contacts: indexmap::IndexSet<Contact>,
}

impl std::hash::Hash for ContactGroup {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let mut ids = self
            .contacts
            .iter()
            .map(|contact| contact.id)
            .collect::<Vec<_>>();
        ids.sort_unstable();
        std::hash::Hash::hash(&ids, state);
    }
}

#[openrust::input]
#[validate(anyone)]
struct Directory {
    groups: indexmap::IndexSet<ContactGroup>,
}

#[openrust::input]
#[validate(anyone)]
struct GroupList {
    groups: Vec<ContactGroup>,
}

async fn save_group_list(Valid(input): Valid<GroupList>) -> Json<Value> {
    Json(json!(input.groups.len()))
}

async fn save_directory(Valid(input): Valid<Directory>) -> Json<Value> {
    Json(json!(input.groups[0].contacts[0].name))
}

async fn save_contacts(Valid(input): Valid<Contacts>) -> Json<Value> {
    Json(json!(
        input
            .contacts
            .into_iter()
            .map(|item| item.name)
            .collect::<Vec<_>>()
    ))
}

async fn save_text_sets(Valid(input): Valid<TextSets>) -> Json<Value> {
    Json(json!({"names": input.names, "codes": input.codes}))
}

async fn save_set(Valid(input): Valid<SetSelection>) -> Json<Value> {
    Json(json!({"tags": input.group.tags, "options": input.options}))
}

#[openrust::input]
#[validate(anyone)]
struct NestedTextSets {
    #[transform(uppercase)]
    #[validate(contains(json!(["OK"])), each(each(min_length(2))))]
    arrays: indexmap::IndexSet<Vec<String>>,
    #[transform(lowercase)]
    #[validate(contains(json!({"MiXeD":"ok"})), each(each(min_length(2))))]
    maps: indexmap::IndexSet<BTreeMap<String, String>>,
}

async fn save_nested_sets(Valid(input): Valid<NestedTextSets>) -> Json<Value> {
    Json(json!({"arrays": input.arrays, "maps": input.maps}))
}

fn api(router: &mut Router) -> Result<(), openrust::routing::RoutingError> {
    router.post("/text-sets", save_text_sets);
    router.post("/nested-text-sets", save_nested_sets);
    router.post("/member-sets", save_members);
    router.post("/contacts", save_contacts);
    router.post("/group-list", save_group_list);
    router.post("/directory", save_directory);
    router.post("/orders", order);
    router.post("/assignments", assignment);
    router.post("/roles", select_roles);
    router
        .post("/tickets", reserve)
        .middleware_name("precognitive");
    router.post("/tickets-preview", preview);
    router.post("/transfers", transfer);
    router.post("/quotes", quote_shipment);
    router.post("/private-references", reference_input);
    router.post("/private-query", reference_query);
    router.post("/indexed-query", indexed_query);
    router.post("/aliased-upload", upload);
    router.post("/posts", store_post);
    router.post("/categories/{id}", show_category);
    router.post("/category-links/{id}", category_link);
    router.post("/sets", save_set);
    Ok(())
}

fn build(builder: ApplicationBuilder) -> ApplicationBuilder {
    builder
        .with_config(|root, _| {
            Ok([
                ("app".into(), json!({"env": "testing", "locale": "en", "url": "http://localhost"})),
                ("database".into(), json!({
                    "default": "sqlite",
                    "connections": {"sqlite": {"driver": "sqlite", "database": root.join("db.sqlite")}}
                })),
            ].into())
        })
        .with_route_files(Routing::default().api(api))
}

async fn post(address: SocketAddr, media: &str, body: &str, status: u16) -> Value {
    send(address, "/api/orders", media, body, status).await
}

async fn send(address: SocketAddr, uri: &str, media: &str, body: &str, status: u16) -> Value {
    let response = send_with_headers(address, uri, media, body, "", status).await;
    serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap()
}

async fn send_with_headers(
    address: SocketAddr,
    uri: &str,
    media: &str,
    body: &str,
    headers: &str,
    status: u16,
) -> String {
    timeout(Duration::from_secs(5), async {
        let mut stream = TcpStream::connect(address).await.unwrap();
        let wire = format!(
            "POST {uri} HTTP/1.1\r\nHost: {address}\r\nAccept: application/json\r\nContent-Type: {media}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}",
            body.len()
        );
        stream.write_all(wire.as_bytes()).await.unwrap();
        let mut response = String::new();
        stream.read_to_string(&mut response).await.unwrap();
        assert!(response.starts_with(&format!("HTTP/1.1 {status} ")), "{response}");
        response
    }).await.unwrap()
}

#[tokio::test]
async fn typed_precognition_decodes_only_selected_input() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    for (media, bad, good) in [
        (
            "application/json",
            r#"{"extra":"unselected-decoder-sentinel","second-extra":"xz","recipient":{"seat-id":"bad"},"batches":[{"fr":"many"}]}"#,
            r#"{"extra":"unselected-decoder-sentinel","second-extra":"1f","recipient":{"seat-id":8},"batches":[{"fr":3}]}"#,
        ),
        (
            "application/x-www-form-urlencoded",
            "extra=unselected-decoder-sentinel&second-extra=xz&recipient[seat-id]=bad&batches[0][fr]=many",
            "extra=unselected-decoder-sentinel&second-extra=1f&recipient[seat-id]=8&batches[0][fr]=3",
        ),
    ] {
        let headers = "Precognition: true\r\nPrecognition-Validate-Only: extra_alt,contact.id,batches.*.fr\r\n";
        let response = send_with_headers(address, "/api/tickets", media, bad, headers, 422).await;
        let reply: Value =
            serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(
            reply["errors"],
            json!({
                "second-extra": ["Enter a hexadecimal second value."],
                "recipient.seat-id": ["Enter a whole seat identifier."],
                "batches.0.fr": ["Count in batch 1 is invalid."]
            })
        );
        assert!(!response.contains("precognition-success:"), "{response}");

        let response = send_with_headers(address, "/api/tickets", media, good, headers, 204).await;
        assert!(
            response.contains("precognition-success: true"),
            "{response}"
        );
        assert_eq!(response.split_once("\r\n\r\n").unwrap().1, "");

        let headers = "Precognition: true\r\nPrecognition-Validate-Only:\r\n";
        let response = send_with_headers(address, "/api/tickets", media, bad, headers, 204).await;
        assert!(
            response.contains("precognition-success: true"),
            "{response}"
        );
    }

    let headers = "Precognition: true\r\nPrecognition-Validate-Only: batches.0.tax.rate\r\n";
    let response = send_with_headers(
        address,
        "/api/tickets",
        "application/json",
        r#"{"batches":[{"tax.rate":"many"}]}"#,
        headers,
        422,
    )
    .await;
    let reply: Value = serde_json::from_str(response.split_once("\r\n\r\n").unwrap().1).unwrap();
    assert!(reply["errors"]["batches.0.tax.rate"].is_array(), "{reply}");

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn malformed_fields_keep_decode_messages_and_other_fields_run_declared_rules() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    for (media, body) in [
        (
            "application/json",
            r#"{"transferAmount":"bad","currency":"USD"}"#,
        ),
        (
            "application/x-www-form-urlencoded",
            "transferAmount=bad&currency=USD",
        ),
    ] {
        let reply = send(address, "/api/transfers", media, body, 422).await;
        assert_eq!(
            reply["errors"],
            json!({
                "transferAmount":["Enter a whole amount."],
                "currency":["Rejected by the business rule."]
            })
        );
    }

    let reply = send(
        address,
        "/api/transfers",
        "application/json",
        r#"{"currency":"USD"}"#,
        422,
    )
    .await;
    assert!(
        reply["errors"]["amount"][0]
            .as_str()
            .unwrap()
            .contains("required")
    );
    assert_eq!(
        reply["errors"]["currency"],
        json!(["Rejected by the business rule."])
    );

    let reply = send(
        address,
        "/api/transfers",
        "application/json",
        r#"{"transferAmount":12,"currency":"USD"}"#,
        422,
    )
    .await;
    assert_eq!(
        reply["errors"]["transferAmount"],
        json!(["Rejected by the business rule."])
    );
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn typed_sibling_rules_see_transformed_values_and_never_see_placeholders() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    for (media, body) in [
        (
            "application/json",
            r#"{"parcelWeight":"heavy","address":{"country-code":"gb"}}"#,
        ),
        (
            "application/x-www-form-urlencoded",
            "parcelWeight=heavy&address[country-code]=gb",
        ),
    ] {
        let reply = send(address, "/api/quotes", media, body, 422).await;
        assert_eq!(
            reply["errors"]["parcelWeight"],
            json!(["Enter a whole weight."])
        );
        assert!(reply["errors"]["postal_code"].is_array(), "{reply}");
        assert!(reply["errors"]["zero_weight_reason"].is_null(), "{reply}");
    }

    let reply = send(
        address,
        "/api/quotes",
        "application/json",
        r#"{"weight":5,"address":false}"#,
        422,
    )
    .await;
    assert_eq!(reply["errors"], json!({"address":["Enter a destination."]}));

    let reply = send(
        address,
        "/api/quotes",
        "application/json",
        r#"{"weight":5,"destination":{"country":"US"},"options":["broken",3]}"#,
        422,
    )
    .await;
    assert!(reply["errors"]["options.0"].is_array(), "{reply}");
    assert!(reply["errors"]["option_notes"].is_null(), "{reply}");

    let reply = send(
        address,
        "/api/quotes",
        "application/json",
        r#"{"weight":5,"destination":{"country":"gb"},"postal_code":"N1"}"#,
        200,
    )
    .await;
    assert_eq!(reply, json!({"weight":5,"country":"GB"}));
    let reply = send(
        address,
        "/api/private-references",
        "application/json",
        r#"{"labels":{"status":"open","legacy":"required","__status":"open"}}"#,
        422,
    )
    .await;
    assert_eq!(
        reply["errors"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        ["private"]
    );
    let reply = send(
        address,
        "/api/private-references",
        "application/json",
        r#"{"labels":{"status":"required","_status":"open","__status":"required"},"plain":"a","internal":"b"}"#,
        200,
    )
    .await;
    assert_eq!(
        reply,
        json!({"status":["required","open","required"],"notes":["a",null,"b"]})
    );
    let reply = send(
        address,
        "/api/private-query?page=bad",
        "application/json",
        "",
        200,
    )
    .await;
    assert_eq!(reply, json!({"page":2,"overridePage":7}));
    let reply = send(
        address,
        "/api/private-query?page=5&overridePage=11",
        "application/json",
        "",
        200,
    )
    .await;
    assert_eq!(reply, json!({"page":5,"overridePage":11}));
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn typed_children_validate_json_form_lists_and_maps_without_serializing_the_structs() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    let media = "application/json";
    let failure = post(
        address,
        media,
        r#"{
        "shipping":{"city":"X","country":"usa","code":"ABC","code_confirmation":"wrong"},
        "billing":null,
        "items":[{"label":"Widget","details":{"notes":["X"],"contact":{"city":"Z","country":"NL","code":"A","code_confirmation":"A"}}},{"label":"N"}],
        "translations":{"fr":{"label":"A"}}
    }"#,
        422,
    )
    .await;
    for key in [
        "shipping.city",
        "shipping.country",
        "shipping.code",
        "items.1.label",
        "items.0.details.notes.0",
        "items.0.details.contact.city",
        "translations.fr.label",
    ] {
        assert!(failure["errors"][key].is_array(), "{key}: {failure}");
    }
    assert_eq!(failure["errors"].as_object().unwrap().len(), 7);
    assert!(
        failure["errors"]["items.0.details.contact.city"][0]
            .as_str()
            .unwrap()
            .contains("city name")
    );

    let failure = post(
        address,
        media,
        r#"{
        "shipping":{"country":"NL","code":"ABC","code_confirmation":"ABC"},
        "billing":{"city":"A","country":"NL","code":"D","code_confirmation":"D"}
    }"#,
        422,
    )
    .await;
    assert!(failure["errors"]["shipping.city"].is_array(), "{failure}");
    assert!(failure["errors"]["billing.city"].is_array(), "{failure}");

    let response = post(
        address,
        media,
        r#"{
        "shipping":{"city":"Utrecht","country":"nl","code":"ABC","code_confirmation":"ABC"},
        "billing":{"city":"Delft","country":"nl","code":"DIR","code_confirmation":"DIR"},
        "items":[{"label":"Widget"}],
        "translations":{"en-US":{"label":"Widget"}}
    }"#,
        200,
    )
    .await;
    assert_eq!(
        response,
        json!({
            "city":"Utrecht","country":"NL","code":"ABC","billing":"Delft",
            "items":["Widget"],"translations":{"en-US":"Widget"},"notes":[]
        })
    );
    let response = post(address, "application/x-www-form-urlencoded",
        "shipping%5Bcity%5D=Utrecht&shipping%5Bcountry%5D=nl&shipping%5Bcode%5D=ABC&shipping%5Bcode_confirmation%5D=ABC&items%5B0%5D%5Blabel%5D=Widget",
        200).await;
    assert_eq!(response["billing"], Value::Null);
    assert_eq!(response["items"], json!(["Widget"]));

    let shipping = "shipping[city]=Utrecht&shipping[country]=nl&shipping[code]=ABC&shipping[code_confirmation]=ABC";
    let form = "application/x-www-form-urlencoded";
    let response = post(
        address,
        form,
        &format!("{shipping}&items[10][label]=Widget&items[2][label]=Gadget"),
        200,
    )
    .await;
    assert_eq!(response["items"], json!(["Gadget", "Widget"]));

    let failure = post(
        address,
        form,
        &format!("{shipping}&items[10][label]=X&items[2][label]=Gadget"),
        422,
    )
    .await;
    assert!(failure["errors"]["items.10.label"].is_array(), "{failure}");
    assert_eq!(failure["errors"].as_object().unwrap().len(), 1);

    let failure = post(
        address,
        form,
        &format!("{shipping}&items[10][label]=Widget&items[02][label]=Gadget"),
        422,
    )
    .await;
    assert!(failure["errors"]["items"].is_array(), "{failure}");

    let response = send(
        address,
        "/api/indexed-query?ids%5B10%5D=100&ids%5B2%5D=20",
        media,
        "{}",
        200,
    )
    .await;
    assert_eq!(response["ids"], json!([20, 100]));

    let failure = send(
        address,
        "/api/indexed-query?ids%5B10%5D=invalid&ids%5B2%5D=20",
        media,
        "{}",
        400,
    )
    .await;
    assert!(failure["errors"]["ids.10"].is_array(), "{failure}");

    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
    let mut app = TestApp::create(build).unwrap();
    let routes = app.artisan(["route:list", "--json"]).await;
    routes.assert_successful();
    assert!(routes.stdout.contains("api/orders"), "{routes:?}");
    assert!(routes.stdout.contains("api/assignments"), "{routes:?}");
    assert!(routes.stdout.contains("api/roles"), "{routes:?}");
    assert!(routes.stdout.contains("api/tickets"), "{routes:?}");
    assert!(routes.stdout.contains("api/categories/{id}"), "{routes:?}");
    assert!(routes.stdout.contains("api/sets"), "{routes:?}");
}

#[tokio::test]
async fn collection_members_use_declared_types_and_preserve_strict_json_values() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let send_json = |body, status| send(address, "/api/roles", "application/json", body, status);

    let success = r#"{"roles":["member","01","Owner"],"priorities":[1,3],"flags":{"en":true,"fr":false},"raw":[1,"1",true],"toggles":{"fr":[true]}}"#;
    assert_eq!(
        send_json(success, 200).await,
        serde_json::from_str::<Value>(success).unwrap()
    );
    let rejected = send_json(
        r#"{"roles":["member","1","owner"],"priorities":[1,2,2],"flags":{"en":true,"fr":true},"raw":["1"],"toggles":{"fr":[false]}}"#,
        422,
    )
    .await;
    for path in ["roles", "priorities", "flags", "raw", "toggles.fr"] {
        assert!(rejected["errors"][path].is_array(), "{path}: {rejected}");
    }
    assert_eq!(rejected["errors"]["roles"].as_array().unwrap().len(), 2);
    assert_eq!(
        rejected["errors"]["roles"][0],
        "Pick the required account roles."
    );
    let too_long = send_json(
        r#"{"roles":["member","01","Contributor"],"priorities":[1],"flags":{"en":true},"raw":[1],"toggles":{}}"#,
        422,
    ).await;
    assert_eq!(
        too_long["errors"]["roles.2"][0],
        "Role #3 exceeds 8 characters."
    );
    let mismatch = send_json(
        r#"{"roles":["member","01"],"priorities":[1],"flags":{"en":true},"raw":[1],"toggles":{},"primary":"editor","confirmation":"author"}"#,
        422,
    ).await;
    assert_eq!(
        mismatch["errors"]["confirmation"][0],
        "Confirmed role must match primary role."
    );
    assert_eq!(
        rejected["errors"]["priorities"].as_array().unwrap().len(),
        2
    );

    let form = "roles%5B%5D=member&roles%5B%5D=01&priorities%5B%5D=01&priorities%5B%5D=1&flags%5Ben%5D=1&raw%5B%5D=1&toggles%5Bfr%5D%5B%5D=yes";
    let rejected = send(
        address,
        "/api/roles",
        "application/x-www-form-urlencoded",
        form,
        422,
    )
    .await;
    assert!(rejected["errors"]["priorities"].is_array(), "{rejected}");
    assert!(rejected["errors"]["raw"].is_array(), "{rejected}");
    assert!(rejected["errors"]["flags"].is_null(), "{rejected}");
    assert!(rejected["errors"]["toggles"].is_null(), "{rejected}");
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn label_only_fields_are_excluded_from_validated_data() {
    use openrust::{
        contracts::validation::{Factory as _, Validator as _},
        validation::{Data, Factory, Validate},
    };

    #[derive(Validate, serde::Serialize)]
    struct Account {
        #[validate(required)]
        name: String,
        #[validate(label = "internal note")]
        note: Option<String>,
    }

    let mut validator = Factory::default()
        .make(
            Data::new(json!({"name":"Ada","note":"private"})).unwrap(),
            Account::declared_rules().unwrap(),
            Default::default(),
            Default::default(),
        )
        .unwrap();
    let validated = validator.validate().await.unwrap().into_value();
    assert_eq!(validated, json!({"name":"Ada"}));
}

#[tokio::test]
async fn collection_limits_stop_database_rules_and_maps_validate_each_value() {
    let root = tempfile::tempdir().unwrap();
    std::fs::File::create(root.path().join("db.sqlite")).unwrap();
    let mut app = build(Application::configure_at(root.path().to_owned())).create();
    app.boot().await.unwrap();
    let db = app
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });

    let send_json = |body, status| {
        send(
            address,
            "/api/assignments",
            "application/json",
            body,
            status,
        )
    };
    // 表尚未创建。若执行逐项 exists，查询错误会使这次请求返回 500。
    let failure = send_json(r#"{"tags":[1,2,3],"titles":{"en":null}}"#, 422).await;
    assert_eq!(failure["errors"].as_object().unwrap().len(), 1);
    assert!(failure["errors"]["tags"].is_array(), "{failure}");
    assert_eq!(failure["errors"]["tags"][0], "Choose at most 2 tags.");
    let failure = send_json(r#"{"tags":["oops",2,3],"titles":{"en":null}}"#, 422).await;
    assert_eq!(failure["errors"].as_object().unwrap().len(), 1);
    assert_eq!(failure["errors"]["tags"][0], "Choose at most 2 tags.");
    let failure = send_json(r#"{"tags":[],"titles":{"en":null}}"#, 422).await;
    assert!(failure["errors"]["tags"].is_array(), "{failure}");

    db.statement("CREATE TABLE tags (id INTEGER PRIMARY KEY)", &[])
        .await
        .unwrap();
    db.statement("INSERT INTO tags VALUES (1), (2)", &[])
        .await
        .unwrap();
    let failure = send_json(r#"{"tags":[1,9],"titles":{"fr":"abcdef"}}"#, 422).await;
    for field in ["tags.1", "titles", "titles.fr"] {
        assert!(failure["errors"][field].is_array(), "{field}: {failure}");
    }
    assert_eq!(failure["errors"]["tags.1"][0], "Unknown tag at 2.");
    let failure = send_json(r#"{"tags":[1],"titles":{"en":null,"de":null}}"#, 422).await;
    assert!(failure["errors"]["titles"].is_array(), "{failure}");
    let response = send_json(r#"{"tags":[1,2],"titles":{"en":null,"fr":"Texte"}}"#, 200).await;
    assert_eq!(
        response,
        json!({"tags":[1,2],"titles":{"en":null,"fr":"Texte"}})
    );
    let response = send(
        address,
        "/api/assignments",
        "application/x-www-form-urlencoded",
        "tags%5B%5D=2&titles%5Ben%5D=Text",
        200,
    )
    .await;
    assert_eq!(response, json!({"tags":[2],"titles":{"en":"Text"}}));
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn wrong_types_use_declared_messages_for_validation_and_parsing() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let media = "application/json";
    for uri in ["/api/tickets", "/api/tickets-preview"] {
        let failure = send(address, uri, media, r#"{"quantity":"two"}"#, 422).await;
        assert_eq!(
            failure["errors"]["quantity"][0],
            "Enter a whole ticket quantity."
        );
        let failure = send(
            address,
            uri,
            media,
            r#"{"quantity":2,"batches":[{"fr":"many"}]}"#,
            422,
        )
        .await;
        assert_eq!(
            failure["errors"]["batches.0.fr"][0],
            "Count in batch 1 is invalid."
        );
        let failure = send(
            address,
            uri,
            media,
            r#"{"quantity":2,"batches":["many"]}"#,
            422,
        )
        .await;
        assert_eq!(failure["errors"]["batches.0"][0], "Batch 1 must be a map.");
        let failure = send(address, uri, media, "{}", 422).await;
        assert_ne!(
            failure["errors"]["quantity"][0],
            "Enter a whole ticket quantity."
        );
        let success = send(
            address,
            uri,
            "application/x-www-form-urlencoded",
            "quantity=2&batches%5B0%5D%5Bfr%5D=5",
            200,
        )
        .await;
        assert_eq!(success, json!({"quantity":2,"batches":[{"fr":5}]}));
    }
    for uri in ["/api/tickets", "/api/tickets-preview"] {
        let multiple = send(
        address,
        uri,
        media,
        r#"{"quantity":"two","batches":[{"fr":"many"}],"requestedSeats":"several","extra":"ff"}"#,
        422,
    )
    .await;
        assert_eq!(
            multiple["errors"]["quantity"][0],
            "Enter a whole ticket quantity."
        );
        assert_eq!(
            multiple["errors"]["batches.0.fr"][0],
            "Count in batch 1 is invalid."
        );
        assert_eq!(
            multiple["errors"]["requestedSeats"][0],
            "The seat count must be a whole number."
        );
        assert!(multiple["errors"]["extra"].is_null(), "{multiple}");
        let form = send(
            address,
            uri,
            "application/x-www-form-urlencoded",
            "quantity=two&batches%5B0%5D%5Bfr%5D=many&requestedSeats=several&extra=ff",
            422,
        )
        .await;
        assert_eq!(form["errors"], multiple["errors"]);

        for (input, content_type) in [
            (
                r#"{"quantity":"two","extra":"zz","second-extra":"xyz"}"#,
                "application/json",
            ),
            (
                "quantity=two&extra=zz&second-extra=xyz",
                "application/x-www-form-urlencoded",
            ),
        ] {
            let failure = send(address, uri, content_type, input, 422).await;
            assert_eq!(
                failure["errors"]["quantity"][0], "Enter a whole ticket quantity.",
                "{failure}"
            );
            assert_eq!(
                failure["errors"]["extra"][0], "Enter a hexadecimal extra value.",
                "{failure}"
            );
            assert_eq!(
                failure["errors"]["second-extra"][0], "Enter a hexadecimal second value.",
                "{failure}"
            );
        }

        let nested = send(address, uri, media,
            r#"{"quantity":2,"batches":[{"fr.CA":"many","en":"none"},null,{"de":"two"}],"contact":{"seat-id":"first","notify":"eventually"}}"#,
            422).await;
        for (key, message) in [
            ("batches.0.fr.CA", "Count in batch 1 is invalid."),
            ("batches.0.en", "Count in batch 1 is invalid."),
            ("batches.1", "Batch 2 must be a map."),
            ("batches.2.de", "Count in batch 3 is invalid."),
            ("contact.seat-id", "Enter a whole seat identifier."),
            ("contact.notify", "Choose a contact preference."),
        ] {
            assert_eq!(nested["errors"][key][0], message, "{nested}");
        }
        let nested_form = send(
            address,
            uri,
            "application/x-www-form-urlencoded",
            "quantity=2&batches%5B0%5D%5Bfr.CA%5D=many&batches%5B0%5D%5Ben%5D=none&batches%5B1%5D=broken&batches%5B2%5D%5Bde%5D=two&contact%5Bseat-id%5D=first&contact%5Bnotify%5D=eventually",
            422,
        )
        .await;
        assert_eq!(nested_form["errors"], nested["errors"]);

        let many = json!({"quantity":2, "batches":vec![json!({"fr":"many"});40]}).to_string();
        let reported = send(address, uri, media, &many, 422).await;
        assert_eq!(reported["errors"].as_object().unwrap().len(), 40);
        assert!(reported["errors"]["batches.39.fr"].is_array());
    }
    let alias = send(
        address,
        "/api/tickets",
        media,
        r#"{"ticketCount":3,"recipient":{"seat-id":1,"notify":true,"display":"Ada"}}"#,
        200,
    )
    .await;
    assert_eq!(
        alias,
        json!({"quantity":3,"batches":[],"contact":{"id":1,"notify":true,"name":"Ada"}})
    );
    let failure = send(
        address,
        "/api/tickets",
        media,
        r#"{"ticketCount":3,"recipient":{"seat-id":1,"notify":true,"display":"A"}}"#,
        422,
    )
    .await;
    assert!(
        failure["errors"]["recipient.display"].is_array(),
        "{failure}"
    );
    assert!(failure["errors"]["contact.name"].is_null(), "{failure}");
    let failure = send(
        address,
        "/api/tickets",
        media,
        r#"{"ticketCount":null}"#,
        422,
    )
    .await;
    assert!(failure["errors"]["ticketCount"].is_array(), "{failure}");
    send(
        address,
        "/api/tickets",
        media,
        r#"{"ticketCount":3,"quantity":4}"#,
        422,
    )
    .await;
    let multipart = |content: &str| {
        format!(
            "--document\r\nContent-Disposition: form-data; name=\"payload[attachment]\"; filename=\"receipt.txt\"\r\nContent-Type: text/plain\r\n\r\n{content}\r\n--document--\r\n"
        )
    };
    let media = "multipart/form-data; boundary=document";
    let valid = send(
        address,
        "/api/aliased-upload",
        media,
        &multipart("hello"),
        200,
    )
    .await;
    assert_eq!(valid, json!({"text":null}));
    let indexed = multipart("hello").replace(
        "--document--\r\n",
        concat!(
            "--document\r\nContent-Disposition: form-data; name=\"files[10]\"; filename=\"ten.txt\"\r\n",
            "Content-Type: text/plain\r\n\r\nten\r\n",
            "--document\r\nContent-Disposition: form-data; name=\"files[2]\"; filename=\"two.txt\"\r\n",
            "Content-Type: text/plain\r\n\r\ntwo\r\n--document--\r\n",
        ),
    );
    let valid = send(address, "/api/aliased-upload", media, &indexed, 200).await;
    assert_eq!(valid["files"], json!(["two.txt", "ten.txt"]));
    let rejected = send(
        address,
        "/api/aliased-upload",
        media,
        &multipart(&"x".repeat(1200)),
        422,
    )
    .await;
    assert!(
        rejected["errors"]["payload.attachment"].is_array(),
        "{rejected}"
    );
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn scalar_enum_and_newtype_follow_serde_and_validate_the_backing_value() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let media = "application/json";
    let post = |body, status| send(address, "/api/posts", media, body, status);

    let result = post(
        r#"{"visibility":"live","category_id":12,"related":[2,3]}"#,
        200,
    )
    .await;
    assert_eq!(
        result,
        json!({"visibility":"published","category":12,"related":[2,3]})
    );
    let result = post(
        r#"{"visibility":"draft","category_id":0,"related":[0,0]}"#,
        422,
    )
    .await;
    for field in [
        "visibility",
        "category_id",
        "related",
        "related.0",
        "related.1",
    ] {
        assert!(result["errors"][field].is_array(), "{field}: {result}");
    }
    let result = post(
        r#"{"visibility":"team_only","category_id":123,"related":[]}"#,
        422,
    )
    .await;
    assert!(result["errors"]["category_id"].is_array(), "{result}");
    assert!(result["errors"]["visibility"].is_null(), "{result}");
    let result = post(
        r#"{"visibility":"TeamOnly","category_id":10,"related":[]}"#,
        422,
    )
    .await;
    assert_eq!(
        result["errors"]["visibility"][0], "The selected visibility is invalid.",
        "{result}"
    );
    let result = send(
        address,
        "/api/posts",
        "application/x-www-form-urlencoded",
        "visibility=bad-choice&category_id=12&related%5B%5D=20",
        422,
    )
    .await;
    assert_eq!(
        result["errors"]["visibility"][0], "The selected visibility is invalid.",
        "{result}"
    );
    assert!(!result.to_string().contains("bad-choice"), "{result}");
    let result = post(
        r#"{"visibility":"published","category_id":1,"related":[],"history":["live","published"]}"#,
        422,
    )
    .await;
    assert!(result["errors"]["history"].is_array(), "{result}");

    let result = send(
        address,
        "/api/posts",
        "application/x-www-form-urlencoded",
        "visibility=team_only&category_id=12&related%5B%5D=20&title=%C3%9F",
        200,
    )
    .await;
    assert_eq!(
        result,
        json!({"visibility":"team_only","category":12,"related":[20],"title":"SS"})
    );
    assert_eq!(
        send(address, "/api/categories/34", media, "{}", 200).await,
        34
    );
    let link = send(address, "/api/category-links/34", media, "{}", 200).await;
    assert!(
        link.as_str().unwrap().ends_with("/api/categories/34"),
        "{link}"
    );
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn set_limits_compare_submitted_count_and_duplicates_compare_decoded_count() {
    let root = tempfile::tempdir().unwrap();
    let app = build(Application::configure_at(root.path().to_owned())).create();
    let mut kernel = Kernel::new(app);
    kernel.bootstrap().await.unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let kernel = Arc::new(kernel);
    let service = axum::Router::new()
        .fallback(move |request: axum::extract::Request| kernel.clone().handle_transport(request));
    let server = tokio::spawn(async move { axum::serve(listener, service).await.unwrap() });
    let saved = send(
        address,
        "/api/contacts",
        "application/json",
        r#"{"contacts":[{"id":1,"name":"Ada"},{"id":1,"name":"x"}]}"#,
        200,
    )
    .await;
    assert_eq!(saved, json!(["Ada"]));
    let invalid = send(
        address,
        "/api/contacts",
        "application/x-www-form-urlencoded",
        "contacts[2][id]=1&contacts[2][name]=x&contacts[5][id]=1&contacts[5][name]=Ada",
        422,
    )
    .await;
    assert!(invalid["errors"]["contacts.2.name"].is_array(), "{invalid}");
    assert!(invalid["errors"]["contacts.5.name"].is_array(), "{invalid}");
    let sparse = send(
        address,
        "/api/group-list",
        "application/x-www-form-urlencoded",
        "groups[9][contacts][2][id]=1&groups[9][contacts][2][name]=x&groups[9][contacts][5][id]=1&groups[9][contacts][5][name]=Ada",
        422,
    ).await;
    for field in ["groups.9.contacts.2.name", "groups.9.contacts.5.name"] {
        assert!(sparse["errors"][field].is_array(), "{sparse}");
    }
    let malformed = send(
        address,
        "/api/group-list",
        "application/x-www-form-urlencoded",
        concat!(
            "groups[9][contacts][31][id]=bad&groups[9][contacts][31][name]=Ada",
            "&groups[9][contacts][2][id]=1&groups[9][contacts][2][name]=Ada",
            "&groups[9][contacts][10][id]=bad&groups[9][contacts][10][name]=Ada",
        ),
        422,
    )
    .await;
    for field in ["groups.9.contacts.10.id", "groups.9.contacts.31.id"] {
        assert!(malformed["errors"][field].is_array(), "{malformed}");
    }
    assert!(malformed["errors"].get("groups.9.contacts.2.id").is_none());
    let saved = send(
        address,
        "/api/directory",
        "application/json",
        r#"{"groups":[{"contacts":[{"id":1,"name":"Ada"},{"id":1,"name":"x"}]}]}"#,
        200,
    )
    .await;
    assert_eq!(saved, "Ada");
    let invalid = send(address, "/api/directory", "application/x-www-form-urlencoded",
        "groups[3][contacts][2][id]=1&groups[3][contacts][2][name]=x&groups[3][contacts][5][id]=1&groups[3][contacts][5][name]=Ada", 422).await;
    assert!(
        invalid["errors"]["groups.3.contacts.2.name"].is_array(),
        "{invalid}"
    );
    assert!(
        invalid["errors"]["groups.3.contacts.5.name"].is_array(),
        "{invalid}"
    );

    let accepted = send(
        address,
        "/api/member-sets",
        "application/json",
        r#"{"members":[{"title":"zz"},{"title":"ab"},{"title":"AB"}]}"#,
        200,
    )
    .await;
    assert_eq!(accepted, json!(["AB", "ZZ"]));
    for (content, body, expected) in [
        (
            "application/json",
            r#"{"members":[{"title":"OK"},{"title":"a"},{"title":"A"}]}"#,
            ["members.1.title", "members.2.title"],
        ),
        (
            "application/x-www-form-urlencoded",
            "members[3][title]=OK&members[5][title]=a&members[6][title]=A",
            ["members.5.title", "members.6.title"],
        ),
    ] {
        let reply = send(address, "/api/member-sets", content, body, 422).await;
        let errors = reply["errors"].as_object().unwrap();
        assert_eq!(errors.len(), expected.len(), "{reply}");
        assert!(
            expected.iter().all(|key| errors.contains_key(*key)),
            "{reply}"
        );
    }

    let accepted = send(
        address,
        "/api/text-sets",
        "application/json",
        r#"{"names":["AB","ab"],"codes":["\u00df","ss","us"]}"#,
        200,
    )
    .await;
    assert_eq!(accepted, json!({"names":["ab"],"codes":["SS","US"]}));
    for (content, body, expected) in [
        (
            "application/json",
            r#"{"names":["OK","a","A"],"codes":["\u00df","b","B"]}"#,
            ["names.1", "names.2", "codes.1", "codes.2"],
        ),
        (
            "application/x-www-form-urlencoded",
            "names[4]=OK&names[5]=a&names[6]=A&codes[2]=%C3%9F&codes[8]=b&codes[9]=B",
            ["names.5", "names.6", "codes.8", "codes.9"],
        ),
    ] {
        let reply = send(address, "/api/text-sets", content, body, 422).await;
        let errors = reply["errors"].as_object().unwrap();
        assert_eq!(errors.len(), expected.len(), "{reply}");
        assert!(
            expected.iter().all(|key| errors.contains_key(*key)),
            "{reply}"
        );
    }

    for (content, body, expected) in [
        (
            "application/json",
            r#"{"group":{"tags":["ok"]},"options":[9,0,0]}"#,
            ["options.1", "options.2"],
        ),
        (
            "application/x-www-form-urlencoded",
            "group[tags][]=ok&options[3]=9&options[7]=0&options[8]=0",
            ["options.7", "options.8"],
        ),
    ] {
        let reply = send(address, "/api/sets", content, body, 422).await;
        assert_eq!(
            reply["errors"]
                .as_object()
                .unwrap()
                .keys()
                .collect::<Vec<_>>(),
            expected
        );
    }

    let rejected = send(
        address,
        "/api/sets",
        "application/json",
        r#"{"group":{"tags":["Red","red","BLUE"]},"options":[1,1]}"#,
        422,
    )
    .await;
    assert_eq!(
        rejected["errors"]["group.tags"],
        json!(["Submit at most 2 tags.", "Tags must be distinct."])
    );
    assert!(rejected["errors"]["options"].is_array(), "{rejected}");
    let rejected = send(
        address,
        "/api/sets",
        "application/x-www-form-urlencoded",
        "group%5Btags%5D%5B%5D=Red&group%5Btags%5D%5B%5D=red&options%5B%5D=1&options%5B%5D=2",
        422,
    )
    .await;
    assert_eq!(
        rejected["errors"]["group.tags"],
        json!(["Tags must be distinct."])
    );
    let success = send(
        address,
        "/api/sets",
        "application/json",
        r#"{"group":{"tags":["Red","BLUE"]},"options":[1,2]}"#,
        200,
    )
    .await;
    assert_eq!(success, json!({"tags":["blue","red"],"options":[1,2]}));
    server.abort();
    assert!(server.await.unwrap_err().is_cancelled());
}

#[tokio::test]
async fn nested_set_rules_preserve_sparse_list_indices_and_map_keys_after_transform() {
    use openrust::testing::MakesHttpRequests as _;

    let fixture = TestApp::create(build).unwrap();
    let submit = |media, body| {
        fixture
            .app()
            .request(openrust::http::Method::POST, "/api/nested-text-sets")
            .header("content-type", media)
            .header("accept", "application/json")
            .body(body)
            .send()
    };
    let accepted = submit(
        "application/json",
        r#"{"arrays":[["ok"],["OK"]],"maps":[{"MiXeD":"OK"},{"MiXeD":"Ok"}]}"#,
    )
    .await
    .unwrap();
    assert_eq!(
        accepted.assert_ok().json(),
        json!({"arrays":[["OK"]],"maps":[{"MiXeD":"ok"}]})
    );

    let rejected = submit(
        "application/x-www-form-urlencoded",
        "arrays[4][1]=ok&arrays[7][3]=x&arrays[9][3]=X&maps[3][MiXeD]=OK&maps[6][KeepKey]=x&maps[8][KeepKey]=X",
    )
    .await
    .unwrap();
    assert_eq!(
        rejected.assert_status(422).json()["errors"]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<Vec<_>>(),
        [
            "arrays.7.3",
            "arrays.9.3",
            "maps.6.KeepKey",
            "maps.8.KeepKey"
        ],
    );
}

#[tokio::test]
async fn explicit_numeric_bounds_use_the_existing_exponent_limit() {
    use openrust::{
        contracts::validation::{Factory as _, Validator as _},
        validation::{Data, Factory, RuleSet, ValidationError},
    };

    let mut validator = Factory::default()
        .make(
            Data::new(json!({"value":"1e1001"})).unwrap(),
            RuleSet::new().field("value", [Rule::min_value(1)]).unwrap(),
            Default::default(),
            Default::default(),
        )
        .unwrap();
    let ValidationError::Invalid(error) = validator.validate().await.unwrap_err() else {
        panic!("expected a validation error");
    };
    assert!(error.errors().has("value"));
}
