# Blade 模板

Blade 模板使用 `.blade.html` 后缀。普通 `.html` 视图以 UTF-8 HTML 输出。

运行 `./artisan make:view admin.users.index` 创建 `resources/views/admin/users/index.blade.html`。也可以写成 `admin/users/index`。命令保留名称大小写，拒绝路径中的符号链接。已有模板需要显式传入 `--force` 才会被覆盖。

用 `--extension=html` 生成普通 HTML 视图。运行 `./artisan stub:publish` 后，编辑 `stubs/view.stub` 可以自定义新视图的初始内容。

## 显示数据

在 `resources/views/greeting.blade.html` 中显示[路由](./views.md)传入的 `name`。

```html
<h1>Hello, {{ $name }}</h1>
```

双花括号会转义 HTML 字符。下面分别演示可信 HTML、客户端表达式和 Blade 注释。用 `@verbatim` 和 `@endverbatim` 保留整段文本。

```text
{!! $trusted !!}
@{{ client }}
{{-- comment --}}
```

使用 <code v-pre>{{ __('messages.title') }}</code> 在模板中翻译文本。替换参数、复数和语言选择见[在 Blade 中翻译](../digging-deeper/localization.md#blade-translations)。

### 算术表达式 {#arithmetic-expressions}

输出、条件、数组元素、包含视图和组件属性可使用 `+`、`-`、`*`、`/`、`%` 和 `**`。乘法优先于加法；幂运算从右向左结合，优先于一元负号。

```html
{{ 1 + 2 * 3 }}
{{ (1 + 2) * 3 }}
{{ 2 ** 3 ** 2 }}
@if ($price * $quantity >= 100)Bulk order @endif
```

前三行分别输出 `7`、`9` 和 `512`。有符号 64 位整数溢出后转为双精度浮点数。数值字符串、布尔值和 null 按 PHP 算术规则转换；非数值操作数、除零和未定义变量使渲染失败。`??`、`@isset` 和 `@empty` 允许值缺失；`&&`、`||` 和 `??` 保持短路。失败响应由应用异常策略处理。

浮点取模会将操作数截断为整数；零底数的负幂产生无穷大。这两类运算按框架异常引导机制发出弃用提示，继续渲染。通过 `logging.deprecations.channel` 保留提示；日志失败不会中断渲染。testing 环境默认跳过，`LOG_DEPRECATIONS_WHILE_TESTING` 为真时启用。可选 trace 记录原生 Rust 调用栈和异常快照；来源位置指向原生求值器，不冒充 PHP 编译模板。

直接标量输出、算术、真假判断和比较保留 `INF`、`NAN` 及有符号零。[原生视图数据](./views.md#native-view-values)在数组、包含视图、组件和自定义指令之间也保留这些值。模板不执行任意 PHP 或调用未注册函数。编译器会自动使旧表达式缓存失效。

### 模板中的数组助手 {#array-query-helpers}

`Arr::query($array)` 编码查询参数；`Arr::except($array, $keys)` 返回排除指定键或点路径后的数组副本，`$keys` 接受字符串或字符串数组。两者均不修改输入。`in_array($value, $array, true)` 严格比较候选值，省略第三个参数时使用宽松比较；提供第三个参数时必须是布尔值。

```blade
@foreach(['en', 'zh-Hans', 'zh-Hant'] as $choice)
    @if(in_array($choice, $candidates, true))
        <a href="/?{{ Arr::query([$parameter => $choice] + $query) }}">{{ __('languages.name', [], $choice) }}</a>
    @endif
@endforeach
```

将 `$query`、`$parameter` 和 `$candidates` 作为视图数据传入。使用 `Arr::except($query, [$parameter])` 只删除语言参数。保留默认转义输出：查询编码和 HTML 转义各有作用。上述助手也可用于子视图及组件属性；模板不执行任意 PHP 函数或静态方法。

### 日期格式化 {#date-helpers}

使用 `date($value)` 按 UTC 展示日期，也可使用 `date($value, '%Y-%m-%d', 'America/Chicago')` 指定格式和时区。助手接受日期字符串、时间戳及 Unix 整数秒。`for_humans($value)` 和 `compact_for_humans($value)` 按应用时钟展示相对时间。空值渲染为空字符串。

### 请求与配置读取 {#request-config-helpers}

HTTP 视图可以直接读取当前请求和已加载的配置，不必由控制器重复传入：

```blade
<title>{{ config('app.name', 'App') }}</title>
<span>{{ Config::get('app.version', '1.0.0') }}</span>
<a href="{{ request()->getBaseUrl() }}/?{{ Arr::query(request()->query()) }}">{{ request()->path() }}</a>
{{ request()->input('profile.name', '访客') }}
{{ request()->header('X-Language', 'en') }}
```

`config($key, $default)`／`Config::get($key, $default)` 读取点分隔配置键，缺键才使用默认值，已有 null、false、0 不会被替换。`Config::has($key)` 检查键是否存在。它们复用当前应用配置仓储和缓存，不重新读取 `.env`。

`request()->` 与 `Request::` 支持 `query`、`input`、`header`、`path`、`getPathInfo`、`getBaseUrl`、`url`、`fullUrl`、`method`、`secure`。`query()` 返回完整查询参数，单键查询读取顶层键；`input()` 合并请求体与查询参数，支持点路径，同名时请求体优先；两者均可传入键和缺失默认值。`header` 需要头名，可传缺失默认值。`path()` 不含两端斜杠（根路径为 `/`）；`getPathInfo()` 保留开头斜杠及编码；部署前缀单独由 `getBaseUrl()` 返回。其他方法无参数。默认转义同样适用。

请求读取通过 HTTP 响应渲染获取真实请求，子视图、组件和缓存模板共用本次请求，独立请求及应用保持隔离。离线渲染不能读取 Request；配置读取也需要有效应用作用域。这些请求与配置助手开放上述读取调用；应用对象和可调用服务见下文。模板不执行任意 PHP。业务当前语言仍使用 `app()->currentLocale()`，请求头不代表最终应用语言。

Blade 可直接调用 `app()->currentLocale()` 和 `app()->getLocale()`，读取当前应用语言，也能看到下游主动切换的结果。`Application::VERSION`、`Application::REPOSITORY` 读取框架包元信息。OpenRust 请求扩展 `request()->localeSelection()`（也支持 `Request::localeSelection()`）读取中间件选择状态，未执行时返回 `null`；其中 `supported`、`preference`、`from_query`、`query_parameter`、`can_store` 描述切换能力，不代替当前实际语言。这些值无需控制器传参：

### 应用与容器 {#application-and-container}

`app()` 和 `app(null)` 返回当前应用对象；`app('service')` 与 `app()->make('service')` 通过现有容器解析命名服务，保留别名、作用域绑定和延迟 Provider。`app('service', ['name' => 'value'])` 与 `app()->makeWith('service', ['name' => 'value'])` 传入构造参数覆盖。参数必须是数组；字符串、布尔、整数和浮点数保持 Rust 标量类型，复合值保留为 `ViewValue`，不另建服务容器。

```blade
{{ app()->currentLocale() }}
{{ app()->version() }}
{{ app('config')->get('app.name') }}
@include('footer', ['application' => app()])
```

应用对象支持 `getLocale`、`currentLocale`、`isLocale`、`getFallbackLocale`、`version`、`environment`、`basePath`、`publicPath`、`storagePath`、`configurationIsCached`、`routesAreCached`、`runningUnitTests`、`bound`、`has`、`resolved`、`isShared`、`make` 和 `makeWith`。应用版本仍使用 `config('app.version')`。配置服务开放既有的 `get`、`has`、`all`、`set`、`push`、`prepend`。`setLocale`、`setFallbackLocale` 委托应用执行，保留语言事件及错误传播；业务写操作仍建议放在控制器或服务中。

Rust 没有 PHP 的方法反射。自定义服务实现 `ViewObject` 后，通过普通容器绑定公开为 `dyn ViewObject`，或在已有类描述中添加 `class_projection!(MyService => dyn ViewObject)`。投影保留实际实例及生命周期，无需为每个服务修改编译器。简单服务示例：

```rust
use std::sync::Arc;
use openrust::view::{ViewError, ViewObject, ViewResult, ViewValue};

struct Greeting;
impl ViewObject for Greeting {
    fn call(&self, method: &str, arguments: &[ViewValue]) -> ViewResult<ViewValue> {
        match (method, arguments) {
            ("message", []) => Ok("Hello".into()),
            _ => Err(ViewError::InvalidName),
        }
    }
}
// 在 Provider 中使用既有 Container trait：
// app.container().instance_named::<dyn ViewObject>("greeting", Arc::new(Greeting))?;
```

```blade
{{ app('greeting')->message() }}
```

对象可用于链式调用、变量、子视图及组件属性，输出仍由 Blade 转义。未知服务、未公开方法和错误参数类型使渲染失败；对象不能直接打印或编码为 JSON。缓存模板只保存表达式，不保存已解析服务；请求结束后被保留的对象不能在另一请求或应用调用。

`environment()` 读取环境名称，`environment([])` 返回 `false`。 对象 `==` 和 `===` 按实际实例身份比较，不反射比较两个不同 Rust 实例的属性。

HTTP 渲染复用现有异步请求桥接，支持异步工厂及 `ViewObject::call_async`，后者默认委托 `call`。离线渲染支持有效应用作用域中的同步解析与调用；仅异步服务及语言切换需要 HTTP 渲染。这是容器访问的 Rust 适配，不执行任意 PHP，也不自动公开所有 Rust 方法。

`Config::string(key)` 要求配置存在且为字符串；缺键、null 或其他类型报错。

```blade
<html lang="{{ app()->currentLocale() }}">
<input name="{{ config('app.locale_form_field') }}">
<a href="{{ Application::REPOSITORY }}/blob/main/docs/{{ app()->currentLocale() }}/README.md">文档</a>
```

### HTML 实体编码 {#html-entity-encoding}

Blade 默认会对转义输出中的已有 HTML 实体再次编码。要保留有效的 HTML 4.01 实体，可在应用服务提供者启动时配置 Blade 编译器。调用 `withDoubleEncoding()` 可恢复默认行为。

```rust
use openrust::view::compilers::BladeCompiler;

fn configure_encoding(compiler: &BladeCompiler) {
    compiler.without_double_encoding();
}
```

### 输出 JavaScript 数据 {#rendering-json}

在脚本中用 `Js::from` 或 `@js` 将视图值序列化为 JavaScript 表达式。渲染器转义 HTML 敏感字符、引号和行分隔符。

```html
<script>
    const settings = {{ Js::from($settings) }};
</script>
```

`Js::from` 和 `@js` 拒绝 `INF`、`-INF` 和 `NAN`，包括嵌套值。渲染错误遵循应用异常策略，失败不会污染后续渲染。JSON 输出省略整数值浮点数的 `.0`，负零保留为 `-0`。

## Blade 指令

用 `@if`、`@elseif`、`@else`、`@endif`、`@unless` 和 `@endunless` 判断视图数据。用 `@foreach ($items as $item)` 和 `@endforeach` 遍历。表达式支持标量字面量、变量及 `$user->name` 等对象属性。OpenRust 使用自己的模板编译器与 Rust 编译产物格式。 可用 `@isset` 和 `@empty` 检查数据，`@forelse` 可以通过 `@empty` 处理空集合。

用 `@includeIf('partials.notice')` 跳过缺失的视图。用 `@includeWhen($showNotice, 'partials.notice')` 或 `@includeUnless($hideNotice, 'partials.notice')` 按条件渲染。子视图继承当前视图数据，包括循环变量。条件成立并选中视图时，`@includeWhen` 和 `@includeUnless` 要求该视图存在。

### 指令边界与空白 {#directive-whitespace}

内置指令名按框架编译方法忽略大小写，注册的自定义名称仍区分大小写。指令前应与 ASCII 字母、数字或下划线隔开。例如 `word@if(...)` 是文本，`<b>word</b>@if(...)` 才开始条件。HTML 注释和标点可以提供边界；Blade 注释不能隔开前面的 ASCII 单词与指令。非 ASCII 文本不属于 ASCII 单词字节。

```html
@if (true)
    <b>Visible</b>
@endif
```

指令的左括号应与名称同行，中间允许空格或制表符。未知指令及未知的 `name::member` 名称原样保留。`@@if` 输出 `@if`，单独的 `@@` 保持不变。大段原样内容使用 `@verbatim`。

Blade 复现 PHP 关闭标签的行为：生成的操作会吃掉紧随其后的一个 LF、CRLF 或 CR；换行前有空格或制表符时则保留。转义及原样输出表达式会保留其后的换行。每个编译视图移除开头的 PHP 空白字节（空格、制表符、LF、CR、垂直制表符和 NUL），换页符和不换行空格保留。普通 `.html` 视图保留原始内容。旧编译产物会自动失效。

### 注释与原样块编译 {#source-preparation}

Blade 先保护完整的 `@verbatim` 块，再从整个源码移除 <code v-pre>{{-- ... --}}</code> 注释。字符串表达式、指令名称和参数、组件属性中的注释同样会被删除。注释会连接两侧的标记，不充当空白。

```html
@i{{-- note --}}f (true)
    {{ 'a{{-- note --}}b' }}
    {{ 1 {{-- note --}} + 2 }}
@endif
```

两个回显分别输出 `ab` 和 `3`。原有原样块中的注释、回显和组件标签保持字面内容。删除注释后拼成的原样块标记不会被重新保护。`@verbatim` 后的开头空白仍遵循前述关闭标签换行规则。没有完整分隔符的未闭合注释、回显和原样块标记按文本保留。字符串表达式中的原样内容会在表达式求值及转义前恢复。旧编译产物自动重建，无需 PHP 运行时。

### 认证指令 {#authentication-directives}

在 HTTP 视图中用 `@auth` 和 `@guest` 检查配置的守卫。传入名称可以指定守卫。`@elseauth` 和 `@elseguest` 在同一区块中增加分支。

```html
@auth('staff')
    <p>Staff</p>
@elseguest
    <p>Sign in</p>
@endauth
```

### 授权指令 {#authorization-directives}

`@can` 检查当前用户是否拥有列出的全部能力。`@cannot` 在该检查失败时选中分支。`@canany` 检查是否拥有任一能力。可使用 `@elsecan`、`@elsecannot`、`@elsecanany` 或 `@else` 选择后续分支。使用与起始指令配对的结束指令闭合区块。

指令使用当前 HTTP 请求的 Gate，可以求值访客能力并执行策略回调。第二个参数可传入视图值或有序列表，普通标量和列表元素均以 `ViewValue` 传给 Gate。要选择 Rust 策略，用 `View::withGateArgument` 以专用名称附加资源。无实例的策略可传入 `PolicyTarget::of::<T>()`。受保护操作仍应在路由或处理器中校验授权。

```html
@can('update', $policyArticle)
    <a href="/articles/edit">Edit</a>
@elsecanany(['preview', 'share'], [$policyArticle])
    <a href="/articles/preview">Preview</a>
@endcan

@cannot('delete', $policyArticle)
    <p>Deletion is restricted.</p>
@endcannot
```

```rust
use openrust::view::{View, view};

struct Article {
    title: String,
}

fn article_page(article: Article) -> View {
    view("articles.show", ())
        .with("title", article.title.clone())
        .with_gate_argument("policyArticle", article)
}
```

### 环境、会话与上下文 {#environment-session-context}

用 `@production` 和 `@env` 匹配应用环境。`@env` 接受单个名称或列表，支持通配符。`@session` 和 `@context` 在各自区块内提供 `$value`。会话支持点分键，`@context` 读取公开的请求上下文。

```html
@env(['staging-*', 'local'])
    <p>Preview</p>
@endenv
@session('notice')
    <p>{{ $value }}</p>
@endsession
@context('request.id')
    <p>{{ $value }}</p>
@endcontext
```

### 包含子视图 {#including-subviews}

传入映射可覆盖继承的视图数据。`@includeFirst` 按插入顺序检查候选值，可接收模板中的列表或带键映射，也可接收视图变量。它渲染首个存在的视图，全部缺失时报告错误。`@includeIsolated` 只接收显式数据和视图工厂的共享数据。

```html
@includeFirst(['custom' => 'custom.notice', 'default' => 'partials.notice'], ['label' => $title])
@includeIsolated('partials.notice', ['label' => 'Opening soon'])
```

`@each` 为每个条目渲染一个子视图。子视图可读取 `$key`、指定名称的条目和视图共享数据。第四个参数可指定空集合视图，也可用 `raw|` 前缀传入可信的字面量。

```html
@each('partials.job', $jobs, 'job', 'partials.empty')
```

`@each` 也接受通过 `withExactSizeIterator` 或 `withIterator` 注册的集合。已知长度的迭代器直接提供条目数，并使用同一个迭代器渲染。未知长度的迭代器先完整读取以计数，非空时重新打开迭代器渲染，沿用框架`LazyCollection` 的行为。请提供有限且可重新打开的迭代器工厂。空集合回退视图只接收共享数据。

### 表达式与条件属性 {#conditional-attributes}

条件和输出表达式可使用括号、`!`、`&&`、`||`、`===`、`!==` 和 `??`。严格比较保留标量类型。PHP 的对象身份和宽松类型转换超出视图数据模型的范围。

`@class` 和 `@style` 接受字面量或 `$classes`、`$styles` 一类运行时值。列表项和数字键的值直接输出，其他键在对应值为真时输出。条目保持输入顺序，每条样式以一个分号结尾。`@checked`、`@selected`、`@disabled`、`@readonly` 和 `@required` 在条件为真时输出对应的 HTML 属性。

```html
<input @checked($ready && $count === 2) @class(['field', 'active' => $ready])>
{{ $label ?? 'Pending' }}
```

`@for` 使用有符号整数计数器，支持 `++`、`--`、`+=` 和 `-=`。`@while` 在条件为真时重复。`@break` 和 `@continue` 可接收条件或字面量嵌套层数。每次渲染中，计数循环与 `@while` 共用 100,000 次迭代上限。计数器的作用域为当前循环。

```html
@for ($index = 0; $index < 3; $index++)
    @continue($index === 1)
    {{ $index }}
@endfor
```

使用 `@switch`、`@case`、`@default` 与 `@endswitch` 按视图值分支。选中的分支会依次执行后续分支，直到 `@break` 或整个区块结束。数字字符串可匹配数字分支。`@bool` 输出 `true` 或 `false` 文本。

```html
@switch($state)
    @case('ready')
        Ready
        @break
    @default
        Pending
@endswitch
```

### 数组表达式 {#array-expressions}

用 `[value, key => value]` 或 `array(...)` 构造数组。键和值可以使用变量、嵌套数组及已支持的运算符。用 `$items[$key]` 读取元素，缺失时使渲染失败，`??`、`@isset` 和 `@empty` 访问除外。条目按插入顺序保留，重复键就地替换值。隐式整数键从零开始，之后接在当前最大整数键后。

```html
<p>{{ ['colors' => [$primary, 'blue']]['colors'][0] ?? 'blue' }}</p>
```

规范整数文本、布尔值、null 和浮点键按 PHP 规则转换。连续且从零开始的列表保留为 JSON 数组，其他数组表示为带字符串键的有序视图对象。无效键和溢出的隐式索引使渲染失败。引用和对象重载访问由应用 Rust 代码准备。

在数组表达式中用 `...$items` 展开原生列表或有序视图对象。整数键从当前最大整数键之后重新连续编号；字符串键覆盖已有值但保留原位置。展开复制值，不改变来源。展开标量会使渲染失败。PHP Traversable 的对应数据须先在 Rust 中物化为原生视图数组或对象。

```html
{{ [...['color' => 'blue'], ...['color' => 'red']]['color'] }}
```

### 循环变量 {#the-loop-variable}

`@foreach` 和 `@forelse` 均接受 `$key => $item`。数组的键是从零开始的整数。对象按视图数据映射的顺序提供字符串键。

```html
@foreach ($groups as $key => $items)
    <h2>{{ $key }}</h2>
    @foreach ($items as $item)
        <p>{{ $loop->parent->iteration }}.{{ $loop->iteration }} {{ $item }}</p>
    @endforeach
@endforeach
```

`$loop` 提供 `iteration`（从 1 开始）、`index`（从 0 开始）、`remaining`、`count`、`first`、`last`、`odd`、`even`、`depth` 和 `parent`。最外层循环的深度为 1，父循环为 null。子视图可以读取外层循环，并将其用作嵌套循环的父循环。

`withIterator` 为 `@foreach` 或 `@forelse` 的变量注册 Rust 迭代器工厂，工厂返回键值对。长度未知时，`$loop->count`、`remaining` 和 `last` 为 null。可在不推进迭代的情况下获取长度时，用 `withExactSizeIterator`。每次执行循环都会创建新迭代器，`@break` 立即停止读取。

```rust
use openrust::view::{View, view};

fn activity() -> View {
    view("activity", ()).with_iterator("items", || {
        ["first", "second"].into_iter().enumerate()
            .map(|(key, value)| (key.into(), value.into()))
    })
}
```

```html
@foreach ($items as $key => $item)
    <p>{{ $key }}: {{ $item }}</p>
    @break
@endforeach
```

### 字体 {#fonts}

在布局的 head 中使用 `@fonts`，从版本 1 的 Vite 字体清单输出预加载链接和 CSS。生产清单默认为 `public/build/fonts-manifest.json`。存在 `public/hot` 时，Blade 读取 `public/fonts-manifest.dev.json`。这些路径随应用的公开目录配置。清单缺失时输出空字符串。可以传入单个别名或别名列表来选择字体。

```html
<head>
    @fonts(['sans', 'mono'])
</head>
```

## 组件

将匿名组件 `notice` 放在 `resources/views/components/notice.blade.html`。带引号的属性是字符串，属性名前加 `:` 可以传入视图表达式。默认插槽用 `$slot` 读取，命名插槽用对应名称读取。插槽内容是已渲染的 HTML，插槽内输出的数据仍按普通规则转义。

```html
<aside><strong>{{ $heading }}</strong>{{ $slot }}</aside>
```

`:$title` 是 `:title="$title"` 的简写。`::` 前缀保留 `:class` 等客户端绑定。已注册视图命名空间的组件可用 `<x-demo::panel>` 访问。

已注册的 Rust 组件可通过 `Component::shouldRender` 控制组件和插槽是否渲染。

### 生成组件 {#generating-components}

默认命令在 `app/view/components` 生成 Rust 组件，在 `resources/views/components` 生成模板。`--inline` 将模板写入 Rust 组件，`--view` 生成匿名组件。`--path` 可指定相对于 `resources/views` 的模板目录。将生成的 Rust 组件加入应用的模块树，并通过 `Factory::component` 注册。

```shell
./artisan make:component Forms/InputField
./artisan make:component InlineNotice --inline
./artisan make:component EmptyState --view
```

### 插槽属性 {#slot-attributes}

可以用 `<x-slot:footer-actions>` 或 `<x-slot name="footerActions">` 声明带属性的插槽。通过 `$footerActions->attributes` 读取属性包，可调用 `merge`、`class`、`style`、`only` 和 `except`。

```html
<x-demo::panel :$title ::class="active">
    <x-slot:footer-actions data-role="actions">Save</x-slot>
</x-demo::panel>
```

```html
<footer {{ $footerActions->attributes->class(['toolbar']) }}>
    {{ $footerActions }}
</footer>
```

### 组件属性与属性包 {#component-attributes}

在组件模板开头用 `@props` 声明属性和默认值。调用方可以用 `display-name` 向 `displayName` 传值。声明之外的 HTML 属性可以通过 `$attributes` 读取。

```html
@props(['displayName' => 'Notice', 'variant',])
<aside {{ $attributes->merge(['class' => 'panel', 'role' => 'status']) }}>
    {{ $displayName }}{{ $slot }}
</aside>
```

使用 `{{ $attributes }}` 输出属性包。`merge` 添加默认值，普通属性以调用方的值为准，`class` 和 `style` 合并默认值与调用方的文本。HTML 属性值会转义，null 和 false 会省略。

属性包方法从左到右执行。`whereStartsWith` 和别名 `thatStartWith` 保留名称匹配的属性，`whereDoesntStartWith` 排除匹配项。可以传入单个前缀或前缀列表。插槽属性包也支持这些方法。

```html
<aside {{ $attributes->whereStartsWith(['data-', 'aria-'])->class(['panel']) }}>
    {{ $slot }}
</aside>
```

组件和插槽标签同样接受 `@class($classes)` 和 `@style($styles)`。可在属性包上调用 `class($classes)`、`style($styles)` 再筛选、合并或向子组件传递。生成的默认值放在调用方的 class 和 style 之前。渲染时会转义 HTML 属性值。

```html
<div @class($classes) @style($styles)>{{ $label }}</div>
<x-notice {{ $attributes->class($classes)->style($styles) }} />
```

#### 读取属性与插槽 {#filtering-attributes}

使用 `first` 或 `get` 读取属性值，使用 `has` 或 `hasAny` 检查属性键。在 `merge` 中使用 `prepends` 可将默认值加在属性值开头。应用可通过 `BladeCompiler::attributeFilter` 注册 Rust 谓词，并将注册名称传给 `filter`。插槽支持 `isEmpty()`、`isNotEmpty()` 和 `hasActualContent()`。最后一种判断会忽略 HTML 注释。Rust 组件通过 `Component::data` 显式提供属性。`$attributes` 和 `$slot` 由模板保留给属性包和默认插槽。

```html
<div {{ $attributes->merge(['data-controller' => $attributes->prepends('profile')]) }}>
    @if ($attributes->has('aria-label'))
        {{ $attributes->get('aria-label') }}
    @endif
    @if ($slot->hasActualContent())
        {{ $slot }}
    @endif
</div>
```

#### 作用域插槽 {#scoped-slots}

已注册的 Rust 组件可通过 `Component::data` 提供视图值。插槽通过 `$component` 读取这些值，组件模板通过普通变量读取同一份数据。组件方法的结果在 Rust 中计算后传入。

```html
<x-scoped-panel>
    <x-slot:heading>{{ $component->caption }}</x-slot:heading>
</x-scoped-panel>
```

### 读取父组件数据 {#component-parent-data}

在子组件模板开头使用 `@aware`，可与 `@props` 一起声明。最近一层组件显式传入的值优先。父组件通过 `@props` 声明的默认值只用于该父组件。

```html
@aware(['color' => 'neutral'])
<span>{{ $color }}</span>
```

### 匿名组件目录 {#anonymous-component-paths}

在应用装配时注册额外的匿名组件目录。通过命名空间指向视图根下的目录，或通过路径指定文件系统目录。`view:cache` 也会编译已注册路径中的模板。

```rust
use std::path::Path;
use openrust::view::{Factory, ViewResult};

fn configure_components(factory: &Factory, external: &Path) -> ViewResult<()> {
    factory.anonymous_component_namespace("widgets", Some("widget"))?;
    factory.anonymous_component_path(external, Some("external"))
}
```

```html
<x-widget::banner/>
<x-external::notice/>
```

### 动态组件 {#dynamic-components}

视图数据可以通过 `<x-dynamic-component>` 选择一个已注册的 Rust 组件或匿名组件。`component` 属性指定目标，其余属性和插槽传给目标组件。

```html
<x-dynamic-component :component="$componentName" :title="$label">
    <x-slot:header>{{ $app }}</x-slot:header>
    <x-dynamic-component component="badge" text="<&"/>
</x-dynamic-component>
```

`<x-accordion>` 依次查找 `components/accordion.blade.html`、`components/accordion/index.blade.html` 和 `components/accordion/accordion.blade.html`。已注册的 Rust 组件优先。

## 构建布局

在 `resources/views/layouts/app.blade.html` 中用 `@yield` 放置区段。子视图可以继承布局并填充区段，用 `@parent` 引用继承的区段内容。

```html
<main>{{ $site }}: @yield('content')</main>
```

将子模板放在 `resources/views/dashboard.blade.html`，从路由返回 `view("dashboard", ())`。

```html
@extends('layouts.app')
@section('content')
<x-notice>
    <x-slot:heading>{{ $title }}</x-slot:heading>
    <p>Ready</p>
</x-notice>
@endsection
```

用 `@hasSection` 或 `@sectionMissing` 判断区段内容，并用 `@endif` 结束。可选的第二个参数与 `@yield` 的默认值相同。已定义的区段优先，即使其内容为空。按 PHP 的规则裁剪空白后，空输出和字符串 `0` 都视为缺失。

```html
@hasSection('content', $fallback)
    @yield('content', $fallback)
@endif
```

用 `@extendsFirst` 选择第一个可用布局。两个继承指令都可显式传入视图数据。用 `@append` 追加区段或用 `@overwrite` 覆盖区段。`@stop` 与 `@endsection` 都可结束区段。

```html
@extendsFirst(['themes.card', 'layouts.app'], ['site' => 'Example Site'])
```

## 表单 {#forms}

在启用 Session 的 Web 路由中，`@csrf` 将当前会话令牌输出为隐藏的 `_token` 字段。`@error` 在有字段错误时渲染区块，并在块内用 `$message` 提供首条消息。第二个参数可指定命名错误包。

```html
<form method="post">
    @csrf
    @method('PUT')
    @error('name')
        <span>{{ $message }}</span>
    @enderror
</form>
```

浏览器 POST 表单可以提交到 PUT、PATCH 或 DELETE 路由。在 `@csrf` 后写入 `@method('PUT')`，即可输出隐藏的 `_method` 字段。路由按覆盖后的方法匹配，Web 中间件仍校验 CSRF。处理器可通过 `request.getRealMethod()` 读取原始请求方法。

POST 请求优先使用 `X-HTTP-Method-Override` 请求头，其次使用表单字段，最后读取查询参数。

## 栈 {#stacks}

用 `@push` 或 `@prepend` 收集渲染片段，再由布局通过 `@stack` 输出。`@hasStack` 可以根据栈是否有内容决定是否输出外围标记。

```html
@pushOnce('scripts', 'dashboard')
<script src="/dashboard.js" defer></script>
@endPushOnce

@hasStack('scripts')
    @stack('scripts')
@endif
```

`@pushIf` 接收条件和栈名。可用 `@elsePushIf` 添加另一个条件分支。

```html
@pushIf($showAssets, 'scripts')
    <script src="/assets/extra.js" defer></script>
@endPushIf
```

## 渲染 Blade 片段 {#rendering-blade-fragments}

用 `@fragment` 和 `@endfragment` 标记模板片段。从路由返回 `view("dashboard", ()).fragment("summary")` 即可发送该片段。

```html
@fragment('summary')
<h2>{{ $title }}</h2>
@endfragment
```

`fragments(["summary", "details"])` 按参数顺序返回指定片段。`allFragments()` 返回全部已捕获片段。可以用 `fragmentIf(condition, "summary")` 或 `fragmentsIf(condition, names)` 在条件为假时发送完整模板。每个名称都会按顺序重新渲染同一个视图，重复名称也会触发渲染。组合器在每次渲染时运行。名称缺失时返回该次渲染的完整输出。空名称列表不触发渲染。`allFragments()` 从一次渲染中收集所有片段。

命名片段缓冲区保留自身的开头空白；名称缺失时回退到经过 PHP 开头空白清理的完整视图。`allFragments()` 对应框架不传名称参数的公开 `fragments()` 调用，PHP 内部的 `allFragments` 方法受保护。

## 服务注入 {#service-injection}

通过 `Factory::registerViewService` 注册类型化服务，并返回模板所需的数据。在模板开头用 `@inject` 将已注册的服务别名绑定到变量。

```rust
use openrust::view::{Factory, ViewResult};

struct ReportSummary {
    total: u64,
}

fn expose_summary(factory: &Factory) -> ViewResult<()> {
    factory.register_view_service("report.summary", |summary: &ReportSummary| {
        Ok(summary.total.into())
    })
}
```

```html
@inject('total', 'report.summary')
<p>{{ $total }}</p>
```

## 渲染内联 Blade 模板 {#rendering-inline-blade-templates}

`Factory::renderInline(source, &data)` 在内存中渲染受信任的模板文本。子视图由同一个工厂解析。

## 扩展 Blade {#extending-blade}

在应用装配时调用 `BladeCompiler::directive` 注册自定义指令。回调接收求值后的视图数据。`DirectiveOutput::Text` 会转义，`DirectiveOutput::Html` 作为可信 HTML 输出。

```rust
use openrust::view::{ViewResult, compilers::{BladeCompiler, DirectiveOutput}};

fn configure_blade(compiler: &BladeCompiler) -> ViewResult<()> {
    compiler.directive("formatName", |arguments| {
        let name = arguments.first().and_then(|value| value.as_str()).unwrap_or_default();
        Ok(DirectiveOutput::Text(name.to_owned()))
    })
}
```

```html
<b>@formatName($name)</b>
```

### 自定义输出处理器 {#custom-echo-handlers}

在应用的 Blade 编译器上通过 `stringable` 为 Rust 类型注册格式化函数。通过 `View::withStringable` 传入类型化数据。格式化结果是文本，继续遵循 Blade 的输出转义规则。使用 `stringableIterable` 可为模板中直接输出的数组和映射注册格式化函数。

```rust
use openrust::view::{View, ViewResult, compilers::BladeCompiler, view};

struct Price(u16);

fn configure(compiler: &BladeCompiler) {
    compiler.stringable(|price: &Price| Ok(format!("USD {}", price.0)));
}

fn checkout() -> ViewResult<View> {
    view("checkout", ()).with_stringable("price", &Price(42))
}
```

```html
<strong>{{ $price }}</strong>
```

### 自定义条件 {#custom-conditions}

使用 `BladeCompiler::r#if` 注册谓词。谓词接收求值后的视图数据，也可以在 Rust 中用 `check` 调用同一谓词。

```rust
use openrust::view::{ViewResult, compilers::BladeCompiler};

fn configure_conditions(compiler: &BladeCompiler, current_zone: String) -> ViewResult<()> {
    compiler.r#if("zone", move |args| {
        Ok(args.first().and_then(|value| value.as_str()) == Some(current_zone.as_str()))
    })
}
```

```html
@zone('public')
    Public
@elsezone('staff')
    Staff
@else
    Restricted
@endzone
```

## 原生 Rust 代码块（扩展） {#native-rust-blocks}

使用 `@rust … @endrust` 编写随应用构建编译的同步 Rust 语句。渲染到对应节点时执行已构建函数，不启动 Cargo 或 rustc。模板是可信应用源码，拥有应用 Rust 代码的权限。

指令使用正式的 [Vite 字体服务](vite.md#fonts)，包括自定义路径、CSP 和预加载回调。

```blade
@rust
let name = context.get::<String>("name")?;
context.set("title", format!("<{}>", name.to_uppercase()));
@endrust
{{ $title }}
```

传入 `name = "Alice"` 时，HTML 源码输出 `&lt;ALICE&gt;`。`set` 写回普通视图值，双括号继续转义；`{!! $title !!}` 仍是显式可信 HTML 输出。Rust 的 `let` 变量仅在当前函数内可见，不会自动导出为 Blade 变量。

`context.get::<T>(key)` 返回拥有的值，缺键或类型不符则渲染失败。支持 `String`、`bool`、`i64`、`u64`、`f64`、`ViewValue`、`ViewData`、`Vec<T>` 和 `Option<T>`；`Option<T>` 接受已有的 null 值，缺键仍报错。字符串不会强制转成数字。整数读取检查有符号／无符号范围并拒绝浮点值；浮点读取沿用既有数字访问器，大整数转换成 `f64` 时可能舍入。应用可实现 `FromViewValue` 进行明确转换。动态键和类型在渲染期检查，不是整份模板的编译期类型安全。

写回值对当前指令块后续节点可见，并传给从该位置渲染的子视图。分支、每次循环、include、组件与嵌套渲染使用局部副本，返回后恢复调用方数据；循环内写回不改变下一轮或外层 `@while` 条件。可以按键读取循环变量和 `$loop` 元信息、组件属性、include 覆盖值及视图数据。Rust 局部变量和导入不跨代码块。编译后的函数表不保存请求或任务数据。

每块是返回 `NativeResult` 的函数体。实现 `Error + Send + Sync` 的错误可用 `?` 传播，失败会中止渲染并附带模板来源和代码块信息。`return Ok(())` 只结束当前原生函数；输出值通过 `context.set` 写回，直接返回字符串会编译失败。块内没有异步上下文，需要异步 I/O 时在控制器、服务或组合器中准备。生成代码属于应用 crate；应用符号使用 `crate::…`，包函数使用依赖的公开 crate 路径，不能访问包私有符号。相对 `include!` 路径及 `file!`／`line!` 对应生成的 Rust 文件，不是原模板位置。

默认应用构建已调用 `openrust_package_discovery::generate()` 并装配生成的 `PackageManifest`。构建扫描应用及实际启用的普通依赖中 `resources/views` 下的 `.blade.html`，包含 `resources/views/vendor` 中的已发布模板。运行期继续使用既有视图查找器的命名空间及覆盖优先级。额外目录可在所属包的 Cargo 配置中声明：

```toml
[package.metadata.openrust.blade]
paths = ["templates"]
```

需要时仍通过既有视图 API 注册目录；构建发现不会注册运行期命名空间或改变 `view.paths`。发现阶段拒绝符号链接条目和包外路径，不通过启动应用发现模板。

新增、修改、删除或重排原生代码块后重新构建。Cargo 追踪模板目录，包含新增文件。部署时同步更新二进制、应用及包视图，运行环境无需 Rust 工具链。即使命中缓存或代码位于未进入分支，全部原生块的原文及顺序也必须匹配当前二进制内已构建的序列；不一致会在执行模板前明确要求重建。相同的已构建源码序列可以复用，运行期内联模板不能引入新的 Rust 代码。仅修改普通 HTML 时可以继续使用原有函数。

`./artisan view:cache` 检查原生函数可用性并缓存指令树，不执行原生业务代码；`./artisan view:clear` 清除指令缓存，保留已编译函数。两者都不重新构建应用；旧版指令缓存自动失效。语法诊断提供模板和块起始位置；rustc 诊断指向带模板文件名、块号及原起始行的生成文件，不提供原模板任意行列的精确重映射。

需要原样显示 `@rust`／`@endrust` 时使用 `@@rust`／`@@endrust` 或 `@verbatim`；已有模板中的这些字面标记需要按此迁移。

## PHP 与 Rust 模板 {#php-and-rust-templates}

### 表达式运行时与编译 {#expression-runtime}

PHP 模板可以调用任意 PHP 函数和对象。OpenRust 编译 Rust 指令树，采用以下明确的对应方式。

| PHP 形式 | Rust 对应方式 |
| --- | --- |
| 函数、静态方法或可调用表达式 | 在处理器、`Factory::creator` 或 `Factory::composer` 中计算值。需要在渲染时输出时注册 `BladeCompiler::directive`；谓词使用 `r#if` 和 `check`。表达式中的 `strtoupper($name)` 等调用会被拒绝。 |
| 引用和按引用迭代 | 先在 Rust 中完成修改和依赖别名的操作，再传入 `ViewData`。ViewValue 数组拥有其值，不建立 PHP 引用别名。 |
| 数组展开与 Traversable | 原生数组或有序对象使用 `...`。迭代器先在 Rust 中物化；`withIterator` 提供 foreach 迭代，不作为数组展开来源。 |
| ArrayAccess、魔术属性和任意对象方法 | 将字段投影为 ViewValue 数组或对象，使用 `Factory::registerViewService` 配合 `@inject`，或通过 `Component::data` 暴露组件计算值。类型化文本输出使用 `stringable` 和 `View::withStringable`。 |
| PHP 语句和导入 | 使用[原生 Rust 代码块](#native-rust-blocks)编写同步语句和导入，或在应用 Rust 代码中准备数据。未注册替代回调的 `@php`、`@endphp` 和 `@use` 编译失败。需要字面量输出时，用 `@@` 转义或放进 `@verbatim`。 |

`view:cache` 解析所有分支并发布指令树，不执行视图创建器、组合器、指令回调和组件工厂。因此，不支持的语法即使位于未选中的分支也会编译失败。有效数组表达式的输入在渲染时求值：只有执行到该分支，标量展开来源才会失败。渲染失败不改变缓存树和后续数据。注册属于应用的编译器，替换回调后缓存模板使用当前回调。预编译前须注册指令和条件名称。

PHP 函数调用或 `@php` 代码块需要的值，可以在 Rust 处理器、视图创建器或组合器中准备，再传给视图。需要渲染期同步计算时，使用[原生 Rust 代码块](#native-rust-blocks)的显式上下文。PHP 类组件及其动态类发现对应 `Factory::component` 显式注册的 Rust `Component` 工厂。匿名组件从视图查找器解析。

用 `@once` 在同一渲染树中只输出一次内容。`@pushOnce` 和 `@prependOnce` 也接受可跨模板共用的可选标识。

## Blade 门面 {#blade-facade}

`openrust::support::facades::Blade` 解析应用 View 工厂实际使用的同一个 `blade.compiler`。注册指令、条件、类型格式化器或双重编码设置会影响真实视图渲染，不会另建一份编译器。

```rust
use openrust::{support::facades::Blade, view::{ViewData, ViewResult, compilers::DirectiveOutput}};

fn render_badge() -> ViewResult<String> {
    Blade::directive("badge", |_| Ok(DirectiveOutput::Html("<b>Ready</b>".into())))?;
    let compiled = Blade::compile_string("@badge")?;
    compiled.render(&ViewData::new())
}
```

`compile_string` 返回包含原生指令与扩展快照的 `CompiledTemplate`，可以重复渲染，不生成可执行 PHP 源码。`Blade::render(source, &data)` 使用当前应用的视图上下文，支持查找包含视图。`CompiledTemplate::render` 不附带视图查找；在门面之外编译且需要包含或组件时，使用 `render_with_factory`。`View::render(name, &data)` 与 `View::render_inline(source, &data)` 也提供直接的公开工厂转发。

用 `set_path` 配合 `compile(None)`，或直接调用 `compile(Some(path))`，发布正常的缓存产物。`get_compiled_path` 与 `is_expired` 读取 View 渲染所用的同一份产物。未设置路径、文件缺失或模板语法错误都会返回错误。指令和条件按应用隔离；`get_custom_directives` 返回已注册的类型回调，`check` 执行已注册条件。`strip_parentheses` 返回字节，因为源表达式契约可能按字节截断未闭合的 UTF-8 输入。

当前门面提供这里列出的原生编译与格式化接口。源码预编译器、通过 Blade 注册组件／别名／命名空间、其他转义格式与生成代码辅助接口仍待单独对齐；已有 View 组件接口继续可用。编译指令快照保留原回调及编码策略，不等同于动态 PHP 源码字符串。

验证错误包以原生视图对象公开已有读取方法和具名包。`ViewObject::properties` 可显式提供只读属性及其 JSON 投影，默认服务仍不透明且不可序列化；`property` 可覆盖动态读取。这些接口不自动公开任意 Rust 字段或方法。对象投影拒绝循环及超过 64 层对象边界，失败后恢复序列化状态，同级重复引用仍可用。错误包保留原 JSON 结构，并沿用 `Js::from` 的安全转义。
