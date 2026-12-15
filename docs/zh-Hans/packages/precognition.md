# Precognition

Precognition 在最终提交前执行表单请求的授权与验证。成功返回空 `204` 和 `Precognition-Success: true`；JSON 验证失败返回 `422`，正文使用常规 `message` 与 `errors` 字段。

## 启用 Precognition

为需要预验证的路由添加内置 `precognitive` 中间件。使用注入式 `ValidatedFormRequest` 或 `ControllerDispatcher::with_form_request`，让验证在控制器动作前执行。

```rust
use openrust::{
    foundation::http::ValidatedFormRequest,
    http::{HttpError, Response, StatusCode},
    routing::{RouteGroup, RoutingError},
    support::facades::Route,
};

async fn store(form: ValidatedFormRequest<StoreUser>) -> Result<Response, HttpError> {
    Response::json(StatusCode::OK, form.validated().all())
}

fn routes() -> Result<(), RoutingError> {
    Route::group(RouteGroup::new().middleware_name("precognitive"), |router| {
        router.post("/users", store)?;
        Ok(())
    })
}
```

`StoreUser` 实现 [FormRequest](../the-basics/validation.md)。只有中间件确认精确请求头 `Precognition: true` 后，请求才进入预验证模式。`Request::is_attempting_precognition()` 检查请求头，`Request::is_precognitive()` 检查服务端确认状态。未启用中间件的路由即使收到该头，仍正常执行并保存 Session。

## 选择验证规则

通过 `Precognition-Validate-Only: name,email` 指定字段。通配符匹配展开后的属性：`users.*.email` 匹配 `users.0.email`，`users.*` 不匹配额外的 `.email` 层级。逗号分隔后不移除空格，空请求头不选择任何规则，未发送该头时验证全部规则。

对尝试预验证的请求，中间件添加 `Precognition: true` 响应头；所有响应（包括普通请求、验证失败和授权失败）均向 `Vary` 追加 `Precognition`。其他中间件提前返回时保留原状态，不会被改成验证成功。

## 类型化输入的局部验证 {#typed-partial-validation}

使用 `Valid<T>` 或 `ValidRequest<T>` 或 `BorrowedValidRequest<'_, T>` 的路由按声明的序列化名称选择字段。选中的字段执行 JSON 或表单解码及声明规则，解码错误使用实际提交的名称，包括 Serde 别名。选中整个集合可检查其形状，也可以用通配符选择集合中的元素。

```rust
use openrust::{routing::RoutingError, support::facades::Route, validation::Valid};

#[openrust::input]
#[validate(anyone)]
struct UpdateDevice {
    #[serde(alias = "legacyId", deserialize_with = "decode_hex")]
    #[validate(invalid = "Enter a hexadecimal device ID.")]
    device_id: u32,
    label: String,
}

fn decode_hex<'de, D: serde::Deserializer<'de>>(input: D) -> Result<u32, D::Error> {
    let text = <String as serde::Deserialize>::deserialize(input)?;
    u32::from_str_radix(&text, 16).map_err(serde::de::Error::custom)
}

fn register() -> Result<(), RoutingError> {
    Route::post("/devices", update_device)?.middleware_name("precognitive")?;
    Ok(())
}

async fn update_device(Valid(device): Valid<UpdateDevice>) -> String {
    format!("{}:{}", device.device_id, device.label)
}
```

发送 `Precognition: true` 和 `Precognition-Validate-Only: device_id`，请求体为 `{"legacyId":"ff"}` 时，无需提交 `label` 即可得到 204。无效的设备编号在 `legacyId` 下返回 422。局部预验证不会构造完整输入、调用其动态规则或执行路由处理器。

## 请求生命周期与副作用

中间件、控制器构造、表单构造、输入准备与授权仍会执行。注入式表单验证成功后，在动作执行前短路。存在 `Precognition-Validate-Only` 时，成功钩子还会跳过 `passed_validation`；未发送该头时，先执行 `passed_validation` 再停止分发。避免在这些钩子和依赖工厂中进行非预期写入。

确认的预验证请求正常启动并读取 Session、返回 Cookie，但不保存 Session，也不更新上一页 URL。因此闪存被保留，中间件的常规 Session 修改不会持久化。Precognition 不回滚中间件、依赖构造、自定义验证规则、外部服务或显式 Session 操作产生的写入。

## 文件与动态规则

服务端按常规[文件规则](../the-basics/validation.md)验证实际上传的文件。前端 helper 默认省略文件，需要实时上传验证时调用 `validateFiles()`。客户端省略必填文件后，除非调整规则，否则仍会触发 `required`。

重写 `FormRequest::validation_rules(&self, request: &Request)`，根据 `request.is_precognitive()` 选择规则。默认实现委托 `rules()`。例如只在最终提交时要求密码或文件，同时保留已上传文件的类型和大小检查。

## JavaScript helper

使用官方 `laravel-precognition` 核心 helper `2.0.0` 调用配置好的 OpenRust 路由：

```js
import { client } from 'laravel-precognition';

await client.post('/api/users', { name: 'Ada' }, {
    only: ['name'],
    onPrecognitionSuccess: () => { /* valid */ },
    onValidationError: response => { console.log(response.data.errors); },
});

await client.post('/api/users', values, { precognitive: false });
```

最终提交正常执行动作。Web 路由保留 Session 与 CSRF 保护，提供常规 CSRF Cookie 或令牌；API 路由继续遵循已有认证与授权要求。另见[中间件](../the-basics/middleware.md)与[验证](../the-basics/validation.md)。
