use crate::resources::Registry;
use openrust::{
    auth::{AuthIdentifier, access::GateRegistry},
    console::{ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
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
    "admin.system.view",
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
    "admin.routes.view",
    "admin.packages.view",
    #[cfg(feature = "activitylog")]
    "admin.audit.view",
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
    Artisan::add(Box::new(Grant(CommandDefinition::new(syntax))))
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
