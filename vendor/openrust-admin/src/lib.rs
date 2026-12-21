//! 声明式业务资源、管理 API、后台页面和安装迁移。
mod console;
mod features;
pub mod panel;
mod providers;
mod public_content;
mod resources;
mod routes;

use openrust::routing::{Router, RoutingError};

pub use categories::Categories;
#[cfg(feature = "ai-gateway")]
pub use features::runtime::ai_gateway::AiGatewayStatus;
#[cfg(feature = "ai")]
pub use features::runtime::ai_providers::AiProviders;

use console::openapi;
#[cfg(feature = "passport")]
pub use features::access::passport::PassportClients;
#[cfg(feature = "cashier")]
pub use features::runtime::billing::cashier_billing::{
    CashierAccount, CashierBilling, CashierOperation, CashierScope,
};
#[cfg(feature = "pay")]
pub use features::runtime::billing::pay_orders::{PayOperation, PayOrder, PayOrders, PayScope};
#[cfg(feature = "grpc")]
pub use features::runtime::grpc_status::{GrpcCheck, GrpcScope, GrpcStatus};
#[cfg(any(feature = "search", feature = "scout"))]
pub use features::runtime::indexes::{IndexMaintenance, SearchIndexes, register_index_maintenance};
#[cfg(feature = "localization-database")]
pub use features::runtime::language_lines::{EditableMessages, LanguageLines};
#[cfg(feature = "pail")]
pub use features::runtime::log_events::LogEvents;
#[cfg(feature = "pennant")]
pub use features::runtime::pennant::{FeatureSwitches, PersonalFeatures};
#[cfg(feature = "reverb")]
pub use features::runtime::realtime::RealtimeStatus;
#[cfg(any(feature = "inertia", feature = "minijinja"))]
pub use features::runtime::rendering::{RenderingScope, RenderingStatus};
#[cfg(feature = "tinker")]
pub use features::runtime::runtime_commands::TinkerStatus;
#[cfg(feature = "evm-wallet-vanity")]
pub use features::runtime::runtime_commands::VanityStatus;
#[cfg(any(feature = "opentelemetry", feature = "new-relic"))]
pub use features::runtime::telemetry::TelemetryStatus;
#[cfg(feature = "translate")]
pub use features::runtime::translation_preview::TranslationPreview;
#[cfg(feature = "web3")]
pub use features::runtime::web3_status::{Web3Scope, Web3Status};
#[cfg(any(feature = "webhook-client", feature = "webhook-server"))]
pub use features::runtime::webhooks::WebhookScope;
#[cfg(feature = "webhook-client")]
pub use features::runtime::webhooks::inbound::WebhookReceipts;
#[cfg(feature = "webhook-server")]
pub use features::runtime::webhooks::outbound::{WebhookDeliveries, WebhookEndpoints};
use features::{access::*, runtime::*, system::*};
pub use features::{
    access::{organization, security},
    system::dictionary,
};
#[cfg(feature = "settings")]
pub use mail::send_admin_mail;
pub use notifications::{AdminRecipient, register_notifications};
pub use page::{Block, Page, ToolForm, ToolHandler, register_page};
pub use providers::{AdminServiceProvider, package_providers};
pub use public_content::{
    PublicContent, PublicContentRegistrationError, PublicContentSource, PublicContentSources,
    ReadPublicContent,
};
pub use relation::BelongsTo;
pub use resources::transfer;
pub use resources::{
    Action, ActionDisplay, ActionInput, ActionState, Change, Field, FieldControl, FieldType,
    FormLayout, FormSection, HasMany, Link, MediaKind, Operation, RelationSelect, Resource,
    ResourceChanged, ResourceHook, ResourceSlot, ScheduledAction, Tree, register,
};
use resources::{categories, page, relation};
use routes::web_group;
pub use routes::{api_group, me, register_resources};
#[cfg(feature = "settings")]
pub use settings::{SettingsPage, register_settings};
pub use todos::PersonalTodos;
#[cfg(feature = "settings")]
pub use website::Website;

#[doc(hidden)]
pub use openrust::foundation::starter::__inventory;
#[doc(hidden)]
pub struct Registration(
    pub &'static str,
    pub fn(&mut Router) -> Result<(), RoutingError>,
);
__inventory::collect!(Registration);

/// 将应用资源交给后台 Provider 在登记 API 路由时装配。
#[macro_export]
macro_rules! register_resource {
    ($resource:ty) => {
        $crate::__inventory::submit! {
            $crate::Registration(<$resource as $crate::Resource>::PATH, $crate::register::<$resource>)
        }
    };
}
