//! Shared framework extension points.

mod arr;
pub(crate) use arr::truthy;
mod backed_enum;
mod benchmark;
pub(crate) mod calendar;
mod collection;
mod data;
mod date;
pub(crate) mod date_factory;
pub use date_factory::{
    DateComponents, DateFactory, DateGenericMacro, DateId, DateInput, DateMacro, DateMacroError,
    StrictDateComponents,
};

mod deferred_provider;
pub(crate) mod driver_registry;
mod dumping;
mod enumerable;
pub mod facades;
mod fluent;
mod helpers;
mod html_string;
pub(crate) mod input_scalars;
mod lazy_collection;
mod lottery;
pub(crate) mod markdown;
mod message_bag;
mod message_source;
mod number;
pub(crate) mod publishing;
mod service_provider;
mod sleep;
#[doc(hidden)]
pub mod source_path;
pub(crate) use publishing::PublishableResource;
mod stringable;
mod strings;
pub(crate) use strings::editing::{has_valid_url_host, normalize_url_query_brackets};
mod timebox;
mod uri;
mod value_comparison;
mod view_error_bag;

pub use crate::cache::cache;
pub use arr::{Arr, ArrValueError};
pub use backed_enum::{BackedEnum, EnumBacking};
pub use benchmark::Benchmark;
pub use calendar::{InputDate, InputInterval, IntervalError};
pub use collection::{ArrayKey, Collection, CollectionError, CollectionNumber, CollectionResult};
pub use data::{DataPathError, data_fill, data_forget, data_get, data_has, data_set};
pub(crate) use data::{
    MAX_DEPTH as DATA_MAX_DEPTH, check_depth as data_check_depth, forget as data_forget_parts,
    integer_key as data_integer_key, php_array_key, read as data_read,
    segments as data_path_segments, write as data_write,
};
pub use date::{
    Date, DateError, DateInterval, DateTimezone, MonthOverflow, days, hours, microseconds,
    milliseconds, minutes, months, now, seconds, today, weeks, years,
};
pub(crate) use date::{TestClock, frozen_utc_now, timestamp_seconds, utc_now_for};
pub use deferred_provider::DeferredProvider;
pub use dumping::{Dumped, dump};
pub use enumerable::Enumerable;
pub use fluent::{Fluent, FluentError};
pub use helpers::{Retry, blank, defer, filled, lang_path, report, storage_path};
pub use html_string::HtmlString;
pub(crate) use html_string::{decode_html_entities, escape_html};
pub use lazy_collection::{
    HigherOrderCollectionProxy, LazyCachingIterator, LazyCollection, LazyIterator, LazySource,
};
pub use lottery::{InvalidLottery, Lottery, LotteryChance};
pub use markdown::{MarkdownHtml, MarkdownOptions};
pub use message_bag::{MessageBag, MessageKeys, MessageLookup};
pub use message_source::{IntoMessageLines, MessageSource};
pub use number::{Number, NumberError, NumberValue};
pub use service_provider::{ProviderFactory, ProviderResult, ServiceProvider};
pub use sleep::{Sleep, SleepFake};
pub use stringable::{ScanError, ScanValue, Stringable};
pub use strings::{
    EmptyPasswordAlphabet, InflectionLanguage, OrderedUuidError, PasswordOptions, Str,
    WordWrapError,
};
pub use timebox::Timebox;
pub use uri::{InvalidUri, Uri, UriQueryString};
pub(crate) use value_comparison::php_loose_value_equal;
#[doc(hidden)]
pub use value_comparison::{
    php_float_cast, php_float_string, php_integer_cast, php_integer_less_than_value,
    php_loose_string_equal, php_loose_string_numeric_bucket, php_loose_string_value_equal,
    php_numeric_json_string, php_regular_compare, php_round_half_up, php_stable_sort_by,
    php_unique_regular_strings, php_value_truthy,
};
pub use view_error_bag::ViewErrorBag;

pub use crate::validation::{ValidatedInput, ValidatedInputIter};

pub(crate) use collection::NextIndex;

pub(crate) mod interacts_with_time;
pub use interacts_with_time::{InteractsWithTime, TimeDelay};
