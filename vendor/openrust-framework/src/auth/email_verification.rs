//! Eloquent 邮箱验证状态的条件更新，供模型的验证能力委托使用。

use crate::{
    auth::{AuthError, AuthResult},
    contracts::auth::MustVerifyEmail,
    database::{
        Connection, Value,
        eloquent::{Attributes, Model, UpdateGuard, save_guarded_update},
    },
};

/// 仅更新主键、邮箱及原验证状态均匹配的记录。
///
/// 列名由模型映射提供；成功更新后才同步内存属性，保留幂等更新语义。
/// 声明式模型验证邮箱时执行更新钩子；撤销验证仍直接条件更新。
pub async fn set_verification<M: Model + MustVerifyEmail>(
    model: &mut M,
    verified: bool,
    email_column: &str,
    verified_at_column: &str,
    updated_at_column: &str,
) -> AuthResult<bool> {
    let connection = model.get_connection()?;
    let key = model.get_key().cloned().ok_or(AuthError::InvalidIdentity)?;
    let now =
        crate::support::utc_now_for(Connection::model_container(Some(&connection)).as_deref())
            .strftime("%Y-%m-%d %H:%M:%S")
            .to_string();
    let value = if verified {
        Value::Text(now.clone())
    } else {
        Value::Null
    };
    if verified && !M::__declared_columns().is_empty() {
        // 单独加载写库快照，避免连带保存调用方未提交的修改。
        let mut query = model.new_query_without_relationships()?.use_write_pdo();
        query.r#where(model.get_key_name(), "=", key);
        let Some(mut current) = Box::pin(query.first()).await? else {
            return Ok(false);
        };
        let email = model.get_email_for_verification();
        if current.get_email_for_verification() != email || current.has_verified_email() {
            return Ok(false);
        }
        let before = current
            .__update_snapshot()
            .ok_or(AuthError::InvalidIdentity)?;
        current.set_attribute(verified_at_column, value);
        let guard = UpdateGuard {
            expected: &Attributes::from([(verified_at_column.into(), Value::Null)]),
            exact_text: Some((email_column, email)),
            required_change: verified_at_column,
        };
        if !Box::pin(save_guarded_update(&mut current, before, guard)).await? {
            return Ok(false);
        }
        for column in [verified_at_column, updated_at_column] {
            if let Some(value) = current.get_attribute(column) {
                model.set_attribute(column, value.clone());
            }
        }
        return Ok(true);
    }
    let query = connection
        .table(model.get_table())
        .r#where(model.get_key_name(), "=", key)
        .where_exact_text(email_column, model.get_email_for_verification());
    let query = if verified {
        query.where_null(verified_at_column)
    } else {
        query.where_not_null(verified_at_column)
    };
    let changed = query
        .update(
            [
                (verified_at_column.into(), value.clone()),
                (updated_at_column.into(), now.clone().into()),
            ]
            .into(),
        )
        .await?
        != 0;
    if changed {
        model.set_attribute(verified_at_column, value);
        model.set_attribute(updated_at_column, now);
    }
    Ok(changed)
}
