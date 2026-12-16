use super::*;

#[test]
fn listener_rejects_invalid_signatures_and_options() {
    for (args, input, message) in [
        ("", "fn example() {}", "安全异步"),
        ("", "async unsafe fn example(e: Event<E>) {}", "安全异步"),
        ("", "async fn example<T>(e: Event<T>) {}", "安全异步"),
        ("", "async fn example() {}", "Event<T>"),
        ("queued", "async fn example(e: E) {}", "Event<T>"),
        (
            "queued",
            "async fn example(e: Event<E>, id: i64) {}",
            "Inject<T>",
        ),
        (
            "queued",
            "async fn example(e: Event<E>, a: &Attempt, b: &Attempt) {}",
            "只能接收一个 &Attempt",
        ),
        (
            "queued",
            "async fn example(e: Event<E>, error: &Error) {}",
            "Inject<T>",
        ),
        ("", "impl Example {}", "impl 需要 queued"),
        ("queued", "impl Example {}", "async handle"),
        (
            "queued",
            "impl Example { fn handle(e: Event<E>) {} }",
            "异步函数",
        ),
        (
            "queued",
            "impl Example { async fn handle(self) {} }",
            "Event<T>",
        ),
        (
            "queued",
            "impl<T> Example<T> { async fn handle(e: Event<E>) {} }",
            "无泛型",
        ),
        (
            "queued",
            "impl Example { async fn handle(e: Event<E>) {} async fn should_queue(e: &E) -> bool { true } }",
            "同步",
        ),
        (
            "queued",
            "impl Example { async fn handle(e: Event<E>) {} fn middleware(e: &E, f: &F) {} }",
            "同步的事件引用参数",
        ),
        (
            "queued",
            "impl Example { async fn handle(e: Event<E>) {} async fn failed(e: Event<E>, a: &Error, b: &Error) {} }",
            "只能接收一个 &Error",
        ),
        (
            "queued",
            "impl Example { async fn handle(e: Event<E>) {} fn debounce_id(e: &E) -> i64 { 1 } }",
            "debounce_id 需要 debounce_for",
        ),
        (
            "queued, max_wait = 2.minutes()",
            "async fn example(e: Event<E>) {}",
            "max_wait 需要 debounce_for",
        ),
        (
            "tries = 3",
            "async fn example(e: Event<E>) {}",
            "需要 queued",
        ),
        (
            "connection = \"redis\"",
            "async fn example(e: Event<E>) {}",
            "需要 queued",
        ),
        (
            "queued, at_dispatch",
            "async fn example(e: Event<E>) {}",
            "不能同时使用",
        ),
        ("queued, queued", "async fn example(e: Event<E>) {}", "重复"),
        (
            "queued, delay = 1, delay = 2",
            "async fn example(e: Event<E>) {}",
            "重复",
        ),
        (
            "queued, retries = 3",
            "async fn example(e: Event<E>) {}",
            "未知",
        ),
        ("after", "async fn example(e: Event<E>) {}", "未知"),
        (
            "at_dispatch = true",
            "async fn example(e: Event<E>) {}",
            "未知",
        ),
        (
            "queued, connection = redis",
            "async fn example(e: Event<E>) {}",
            "需要字符串",
        ),
        (
            "queued, tries = 0",
            "async fn example(e: Event<E>) {}",
            "大于零",
        ),
    ] {
        let error = listener(args.parse().unwrap(), syn::parse_str(input).unwrap()).unwrap_err();
        assert!(
            error.to_string().contains(message),
            "{args} {input}: {error}"
        );
    }
}

#[test]
fn event_derive_rejects_invalid_dispatch_attributes() {
    for (input, message) in [
        ("#[event(at_dispatch)] struct Example<T>(T);", "不接受泛型"),
        (
            "#[event(at_dispatch)] struct Example<'a>(&'a str);",
            "不接受泛型",
        ),
        (
            "#[event(at_dispatch, at_dispatch)] struct Example;",
            "单个 at_dispatch",
        ),
        ("#[event(unknown)] struct Example;", "单个 at_dispatch"),
    ] {
        let error = derive(syn::parse_str(input).unwrap()).unwrap_err();
        assert!(error.to_string().contains(message), "{input}: {error}");
    }
}

#[test]
fn event_derive_rejects_invalid_broadcast_declarations() {
    for (input, message) in [
        (
            "#[event(broadcast(public = \"{missing}\"))] struct Example { id: i64 }",
            "未知广播频道字段",
        ),
        (
            "#[event(broadcast(public = \"{id:?}\"))] struct Example { id: i64 }",
            "未知广播频道字段",
        ),
        (
            "#[event(broadcast(public = \"{id\"))] struct Example { id: i64 }",
            "未闭合",
        ),
        (
            "#[event(broadcast(public = \"id}\"))] struct Example { id: i64 }",
            "未匹配",
        ),
        (
            "#[event(broadcast(name = \"example\"))] struct Example;",
            "至少一个频道",
        ),
        ("#[event(broadcast)] struct Example(i64);", "具名字段"),
        (
            "#[event(broadcast(public = \"news\"))] struct Example { #[event(skip, rename = \"ignored\")] pub id: i64 }",
            "不能同时使用",
        ),
        (
            "#[event(broadcast(public = \"news\"))] struct Example { #[event(rename = \"id\")] pub other: i64, pub id: i64 }",
            "重复的广播载荷字段",
        ),
    ] {
        let error = derive(syn::parse_str(input).unwrap()).unwrap_err();
        assert!(error.to_string().contains(message), "{input}: {error}");
    }
}
