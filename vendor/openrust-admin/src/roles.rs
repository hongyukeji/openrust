use openrust::{
    auth::{AuthIdentifier, access::GateRegistry},
    console::{ArtisanCommand, CommandDefinition, ConsoleError, ConsoleFuture, Input, Output},
    database::{DatabaseError, DatabaseManager, Value, query::Values},
    foundation::Application,
    support::{
        ProviderResult,
        facades::{Artisan, Db},
    },
};
use std::collections::BTreeMap;

const ABILITIES: &[&str] = &[
    "admin.access",
    "admin.roles.manage",
    "admin.users.manage",
    "admin.menus.manage",
];

pub async fn register(app: &Application) -> ProviderResult {
    let gates = app.make::<GateRegistry>().await?;
    for &ability in ABILITIES {
        if gates.for_user(None).has(ability) {
            continue;
        }
        gates.define(ability, move |user, _| {
            Box::pin(async move {
                let id = match user.get_auth_identifier() {
                    AuthIdentifier::Integer(id) => id,
                    AuthIdentifier::UnsignedInteger(id) if id <= i64::MAX as u64 => id as i64,
                    _ => return Ok(false.into()),
                };
                let permitted = Db::table("admin_role_users")?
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
                    .r#where("admin_role_permissions.ability", "=", ability)
                    .exists()
                    .await?;
                Ok(permitted.into())
            })
        });
    }
    Ok(())
}

struct Grant(CommandDefinition);
pub fn commands() -> Result<(), ConsoleError> {
    let syntax = clap::Command::new("admin:user")
        .about("为已有用户授予后台管理角色")
        .arg(
            clap::Arg::new("id")
                .required(true)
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
            let id = *input
                .matches()
                .get_one::<i64>("id")
                .ok_or_else(|| ConsoleError::new("请输入用户编号"))?;
            let db = app
                .make::<DatabaseManager>()
                .await
                .map_err(|e| ConsoleError::new(e.to_string()))?
                .connection(None)
                .map_err(|e| ConsoleError::new(e.to_string()))?;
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
                for &ability in ABILITIES {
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
