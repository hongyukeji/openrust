use crate::resource::Registry;
use openrust::{
    auth::{AuthIdentifier, access::GateRegistry},
    console::{ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
    contracts::{container::Container as _, foundation::Application as _},
    database::{DatabaseError, DatabaseManager, Value, query::Values},
    foundation::Application,
    support::{
        ProviderResult,
        facades::{App, Artisan, Db},
    },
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
    "admin.menus.manage",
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
        .about("为已有用户授予后台管理角色")
        .arg(
            clap::Arg::new("id")
                .help("已有用户编号，省略时交互输入")
                .value_parser(clap::value_parser!(i64).range(1..)),
        );
    Artisan::add(Box::new(Grant(CommandDefinition::new(syntax))))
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
            let id = match input.matches().get_one::<i64>("id") {
                Some(id) => *id,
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
                    id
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
            db.transaction(async |tx| {
                if !tx.table("users").r#where("id", "=", id).exists().await? {
                    return Err(DatabaseError::InvalidQuery("用户不存在"));
                }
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
                Ok(())
            })
            .await
            .map_err(|e| ConsoleError::new(e.to_string()))?;
            output.info(&format!("已为用户 {id} 授予后台管理角色。\n"));
            Ok(0)
        })
    }
}
