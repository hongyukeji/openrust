use crate::resources::Registry;
use openrust::{
    auth::{AuthIdentifier, access::GateRegistry},
    console::{
        ArtisanCommand, CommandDefinition, CommandIo, ConsoleError, ConsoleFuture, Input, Output,
    },
    contracts::{
        container::Container as _, foundation::Application as _, validation::Validator as _,
    },
    database::{
        DatabaseError, DatabaseManager, Value,
        query::{Expression, Values},
    },
    foundation::Application,
    support::{
        ProviderResult,
        facades::{App, Artisan, Db, Hash, Schema, Validator},
    },
    validation::{Data, RuleSet},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
};

#[derive(Default)]
struct Grants(Mutex<BTreeMap<i64, BTreeSet<String>>>);

pub(crate) const ABILITIES: &[&str] = &[
    "admin.access",
    "admin.roles.manage",
    "admin.users.manage",
    "admin.users.reset_password",
    "admin.sessions.view",
    "admin.sessions.revoke",
    #[cfg(feature = "excel")]
    "admin.users.export",
    "admin.menus.manage",
    "admin.dictionaries.manage",
    "admin.media.view",
    "admin.media.upload",
    "admin.media.delete",
    "admin.media.manage_all",
    "admin.organization.manage",
    "admin.tasks.dispatch",
    "admin.messages.manage",
    "admin.messages.dispatch",
    "admin.announcements.manage",
    "admin.announcements.all",
    "admin.system.view",
    "admin.cache.invalidate",
    #[cfg(feature = "settings")]
    "admin.maintenance.control",
    "admin.queue.view",
    "admin.queue.control",
    "admin.workers.restart",
    "admin.failures.view",
    "admin.failures.retry",
    "admin.failures.delete",
    "admin.batches.view",
    "admin.batches.cancel",
    "admin.batches.retry",
    "admin.schedule.run",
    "admin.schedule.view",
    "admin.schedule.control",
    "admin.generator.view",
    "admin.schema.view",
    "admin.routes.view",
    "admin.routes.inspect",
    "admin.docs.view",
    "admin.console.view",
    "admin.packages.view",
    #[cfg(feature = "activitylog")]
    "admin.audit.view",
    #[cfg(feature = "activitylog")]
    "admin.audit.respond",
    #[cfg(all(feature = "telescope", feature = "activitylog"))]
    "admin.exceptions.view",
    #[cfg(all(feature = "telescope", feature = "activitylog"))]
    "admin.exceptions.trace",
    #[cfg(all(feature = "telescope", feature = "activitylog"))]
    "admin.exceptions.resolve",
    #[cfg(all(feature = "activitylog", feature = "excel"))]
    "admin.audit.export",
];

pub async fn register(app: &Application) -> ProviderResult {
    app.container()
        .scoped::<Grants, _>(|_| Ok(Arc::new(Grants::default())))?;
    let gates = app.make::<GateRegistry>().await?;
    define(&gates, ABILITIES.iter().map(|s| s.to_string()));
    Ok(())
}

pub(crate) fn define(gates: &Arc<GateRegistry>, names: impl IntoIterator<Item = String>) {
    for ability in names {
        if gates.for_user(None).has(&ability) {
            continue;
        }
        gates.define(ability.clone(), move |user, _| {
            let ability = ability.clone();
            Box::pin(async move {
                let id = match user.get_auth_identifier() {
                    AuthIdentifier::Integer(id) => id,
                    AuthIdentifier::UnsignedInteger(id) if id <= i64::MAX as u64 => id as i64,
                    _ => return Ok(false.into()),
                };
                let grants = App::make::<Grants>().await?;
                if let Some(names) = grants.0.lock().expect("后台权限锁中毒").get(&id) {
                    return Ok(names.contains(&ability).into());
                }
                let names: BTreeSet<_> = Db::table("admin_role_users")?
                    .join_columns(
                        "admin_role_permissions",
                        "admin_role_users.role_id",
                        "=",
                        "admin_role_permissions.role_id",
                    )
                    .join_columns(
                        "admin_roles",
                        "admin_roles.id",
                        "=",
                        "admin_role_users.role_id",
                    )
                    .r#where("admin_role_users.user_id", "=", id)
                    .pluck::<String>("admin_role_permissions.ability")
                    .await?
                    .into_iter()
                    .collect();
                let permitted = names.contains(&ability);
                grants.0.lock().expect("后台权限锁中毒").insert(id, names);
                Ok(permitted.into())
            })
        });
    }
}

struct Grant(CommandDefinition);
pub fn commands() -> Result<(), ConsoleError> {
    let syntax = clap::Command::new("admin:user")
        .about("创建后台管理员或为已有用户授予后台管理角色")
        .arg(
            clap::Arg::new("create")
                .long("create")
                .action(clap::ArgAction::SetTrue)
                .conflicts_with("id")
                .help("交互创建用户并授予管理员角色"),
        )
        .arg(
            clap::Arg::new("id")
                .help("已有用户编号，省略时交互输入")
                .value_parser(clap::value_parser!(i64).range(1..)),
        );
    Artisan::add(Box::new(Grant(CommandDefinition::new(syntax))))?;
    let reset = clap::Command::new("admin:reset-password")
        .about("在交互终端重置内置管理员的本机密码，宿主接管登录时不可用")
        .arg(
            clap::Arg::new("id")
                .help("管理员用户编号")
                .required(true)
                .value_parser(clap::value_parser!(i64).range(1..)),
        );
    Artisan::add(Box::new(ResetPassword(CommandDefinition::new(reset))))
}

// 宿主可省略时间戳列。先读取表结构，再开启建号事务，兼容单连接池。
pub async fn new_user_values() -> Result<Values, DatabaseError> {
    let columns = Schema::get_column_listing("users").await?;
    let mut values = Values::new();
    for key in ["created_at", "updated_at"] {
        if columns.iter().any(|name| name == key) {
            values = values.set(key, Expression::new("CURRENT_TIMESTAMP"));
        }
    }
    Ok(values)
}

enum Account {
    Existing(i64),
    New {
        name: String,
        email: String,
        hash: String,
    },
}

async fn create_account(input: &Input, output: &mut Output) -> Result<Account, ConsoleError> {
    let mut io = input.io(output);
    let name = io.ask("姓名").required(true).await?.trim().to_owned();
    let email = io.ask("邮箱").required(true).await?.trim().to_lowercase();
    let invalid = |_| ConsoleError::new("请输入有效的姓名和邮箱");
    let data = Data::new(serde_json::json!({"name":name,"email":email})).map_err(invalid)?;
    let rules = RuleSet::parse([
        ("name", "required|string|max:100"),
        ("email", "required|email|max:255"),
    ])
    .map_err(|e| ConsoleError::new(e.to_string()))?;
    Validator::make(data, rules)
        .map_err(|e| ConsoleError::new(e.to_string()))?
        .validate()
        .await
        .map_err(|_| ConsoleError::new("请输入有效的姓名和邮箱"))?;
    let password = ask_password(&mut io).await?;
    if !io
        .confirm(format!(
            "创建用户 {email} 并为管理员角色授予全部已登记能力？"
        ))
        .default(false)
        .await?
    {
        return Err(ConsoleError::new("已取消创建"));
    }
    let hash = Hash::make(&password, &Default::default())
        .await
        .map_err(|_| ConsoleError::new("密码哈希失败"))?;
    Ok(Account::New { name, email, hash })
}

impl ArtisanCommand for Grant {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        app: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let account = match input.matches().get_one::<i64>("id") {
                Some(id) => Account::Existing(*id),
                None if input.matches().get_flag("create") => create_account(input, output).await?,
                None => {
                    let mut io = input.io(output);
                    let id = io
                        .ask("已有用户编号")
                        .required(true)
                        .await?
                        .trim()
                        .parse::<i64>()
                        .ok()
                        .filter(|id| *id > 0)
                        .ok_or_else(|| ConsoleError::new("用户编号必须是正整数"))?;
                    if !io
                        .confirm(format!(
                            "将用户 {id} 加入管理员角色并为该角色授予全部已登记能力？"
                        ))
                        .default(false)
                        .await?
                    {
                        return Err(ConsoleError::new("已取消授权"));
                    }
                    Account::Existing(id)
                }
            };
            let db = app
                .make::<DatabaseManager>()
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?
                .connection(None)
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            let abilities = app
                .make::<Registry>()
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?
                .names();
            let values = if matches!(account, Account::New { .. }) {
                new_user_values()
                    .await
                    .map_err(|e| ConsoleError::new(e.to_string()))?
            } else {
                Values::new()
            };
            let id = db
                .transaction(async |tx| {
                    let id = match account {
                        Account::Existing(id) => {
                            if tx
                                .table("users")
                                .r#where("id", "=", id)
                                .lock_for_update()
                                .first_row()
                                .await?
                                .is_none()
                            {
                                return Err(DatabaseError::InvalidQuery("用户不存在"));
                            }
                            if tx
                                .table("admin_suspensions")
                                .r#where("user_id", "=", id)
                                .exists()
                                .await?
                            {
                                return Err(DatabaseError::InvalidQuery(
                                    "请先恢复该用户的后台访问",
                                ));
                            }
                            id
                        }
                        Account::New { name, email, hash } => {
                            if tx
                                .table("users")
                                .r#where("email", "=", email.clone())
                                .exists()
                                .await?
                            {
                                return Err(DatabaseError::InvalidQuery(
                                    "邮箱已注册，请使用已有用户编号授权",
                                ));
                            }
                            tx.table("users")
                                .insert_get_id(
                                    values
                                        .set("name", name)
                                        .set("email", email)
                                        .set("password", hash),
                                    "id",
                                )
                                .await?
                        }
                    };
                    let role = match tx
                        .table("admin_roles")
                        .r#where("name", "=", "administrator")
                        .first_row()
                        .await?
                    {
                        Some(row) => row.try_get::<i64>("id")?,
                        None => {
                            tx.table("admin_roles")
                                .insert_get_id(Values::new().set("name", "administrator"), "id")
                                .await?
                        }
                    };
                    for ability in abilities {
                        tx.table("admin_role_permissions")
                            .insert_or_ignore(&[BTreeMap::from([
                                ("role_id".into(), Value::from(role)),
                                ("ability".into(), Value::from(ability)),
                            ])])
                            .await?;
                    }
                    tx.table("admin_role_users")
                        .insert_or_ignore(&[BTreeMap::from([
                            ("role_id".into(), Value::from(role)),
                            ("user_id".into(), Value::from(id)),
                        ])])
                        .await?;
                    Ok(id)
                })
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?;
            output.info(&format!("已为用户 {id} 授予后台管理角色。\n"));
            Ok(0)
        })
    }
}

async fn ask_password(io: &mut CommandIo<'_>) -> Result<String, ConsoleError> {
    let password = io.password("密码").required(true).await?;
    let policy = crate::security::current()
        .await
        .map_err(|_| ConsoleError::new("无法读取后台密码策略"))?;
    let minimum = policy.password_min;
    let rules = RuleSet::new()
        .field("password", [policy.password_rule()])
        .map_err(|e| ConsoleError::new(e.to_string()))?;
    let input = Data::new(serde_json::json!({"password":password}))
        .map_err(|_| ConsoleError::new("无法读取密码"))?;
    if password.len() > 72
        || Validator::make(input, rules)
            .map_err(|e| ConsoleError::new(e.to_string()))?
            .validate()
            .await
            .is_err()
    {
        let required = match policy.password_composition {
            crate::security::PasswordComposition::Length => "",
            crate::security::PasswordComposition::Alphanumeric => "，须含字母和数字",
            crate::security::PasswordComposition::Mixed => "，须含大小写字母和数字",
            crate::security::PasswordComposition::Strong => "，须含大小写字母、数字和符号",
        };
        return Err(ConsoleError::new(format!(
            "密码至少 {minimum} 个字符，最多 72 字节{required}"
        )));
    }
    if password != io.password("确认密码").required(true).await? {
        return Err(ConsoleError::new("两次输入的密码不一致"));
    }
    Ok(password)
}

struct ResetPassword(CommandDefinition);

async fn reset_target(
    tx: &mut openrust::database::Transaction,
    id: i64,
) -> Result<(String, String), openrust::http::HttpError> {
    let row = tx
        .table("users")
        .select(["password", "email"])
        .r#where("id", "=", id)
        .lock_for_update()
        .first_row()
        .await?
        .ok_or_else(|| openrust::abort(404))?;
    if !crate::role_api::administrator(tx, id).await?
        || tx
            .table("admin_suspensions")
            .r#where("user_id", "=", id)
            .exists()
            .await?
    {
        return Err(openrust::abort(403).into());
    }
    Ok((
        row.try_get::<String>("password")?,
        row.try_get::<String>("email")?,
    ))
}

impl ArtisanCommand for ResetPassword {
    fn definition(&self) -> &CommandDefinition {
        &self.0
    }
    fn handle<'a>(
        &'a self,
        _app: &'a Application,
        input: &'a Input,
        output: &'a mut Output,
    ) -> ConsoleFuture<'a, Result<i32, ConsoleError>> {
        Box::pin(async move {
            let id = *input
                .matches()
                .get_one::<i64>("id")
                .expect("管理员编号必填");
            if !crate::role_api::local_accounts()
                .map_err(|_| ConsoleError::new("无法确认认证方式"))?
            {
                return Err(ConsoleError::new(
                    "当前登录由宿主接管，请使用宿主的密码恢复流程",
                ));
            }
            let tokens = openrust::support::facades::Config::get("auth.passwords.users")
                .map_err(|_| ConsoleError::new("无法确认密码重置服务"))?
                .unwrap_or_default();
            if openrust::support::facades::Config::string_or("auth.defaults.passwords", "users")
                != "users"
                || tokens["provider"] != "users"
                || tokens["driver"].as_str().unwrap_or("database") != "database"
                || !tokens["connection"].is_null()
                || tokens["table"] != "password_reset_tokens"
            {
                return Err(ConsoleError::new("自定义密码重置服务须由宿主处理"));
            }
            let mut io = input.io(output);
            if !io.is_interactive() {
                return Err(ConsoleError::new(
                    "请在交互终端中运行，密码不能从参数或管道传入",
                ));
            }
            let policy = crate::security::current()
                .await
                .map_err(|_| ConsoleError::new("无法加载密码策略"))?;
            if !policy.password_login {
                return Err(ConsoleError::new("后台已停用密码登录"));
            }
            let failed = || ConsoleError::new("重置失败，请检查数据库及账户状态");
            let missing = || ConsoleError::new("请检查编号，目标必须是未停用的内置管理员");
            // 等待终端输入和计算慢哈希期间不能持有数据库锁。
            let previous = {
                let mut tx = crate::role_api::begin_access_change()
                    .await
                    .map_err(|_| failed())?;
                let previous = reset_target(&mut tx, id).await.map_err(|_| missing())?;
                tx.commit().await.map_err(|_| failed())?;
                previous
            };
            let password = ask_password(&mut io).await?;
            if !io
                .confirm(format!("重置管理员用户 {id} 的密码并使旧登录失效？"))
                .default(false)
                .await?
            {
                return Err(ConsoleError::new("已取消重置"));
            }
            if Hash::check(&password, &previous.0, &Default::default())
                .await
                .map_err(|_| failed())?
            {
                return Err(ConsoleError::new("新密码须与原密码不同"));
            }
            let hash = Hash::make(&password, &Default::default())
                .await
                .map_err(|_| ConsoleError::new("密码哈希失败"))?;
            let latest = crate::security::current().await.map_err(|_| failed())?;
            if !latest.password_login
                || policy.password_min != latest.password_min
                || policy.password_composition != latest.password_composition
            {
                return Err(ConsoleError::new("密码策略已变更，请重新执行"));
            }
            let mut tx = crate::role_api::begin_access_change()
                .await
                .map_err(|_| failed())?;
            if reset_target(&mut tx, id).await.map_err(|_| missing())? != previous {
                return Err(ConsoleError::new("密码已被其他操作修改，请重新执行"));
            }
            // 与凭据原子失效，不覆盖另一条已经领取、仍在提交中的找回流程。
            if !openrust::auth::passwords::DatabaseTokenRepository::revoke_pending(
                &mut tx,
                "password_reset_tokens",
                &previous.1,
            )
            .await
            .map_err(|_| failed())?
            {
                return Err(ConsoleError::new("已有密码重置请求在处理中，请稍后重试"));
            }
            if tx
                .table("users")
                .r#where("id", "=", id)
                .update(
                    Values::new()
                        .set("password", hash)
                        .set("remember_token", Value::Null),
                )
                .await
                .map_err(|_| failed())?
                != 1
            {
                return Err(failed());
            }
            tx.commit().await.map_err(|_| failed())?;
            #[cfg(feature = "activitylog")]
            if crate::audit::password_reset(id).await.is_err() {
                output.warning("密码已重置，但审计写入失败，请检查活动日志");
            }
            output.info(&format!("已重置管理员用户 {id} 的密码，请重新登录。"));
            Ok(0)
        })
    }
}
