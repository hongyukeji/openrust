use super::{Field, Operation, Resource, actor, invalid, listing};
use calamine::{DataRef, Reader, Xlsx};
use openrust::http::{ApiResult, HttpError, HttpFuture, Request, Response, StatusCode};
use rust_xlsxwriter::{Workbook, XlsxError};
use serde_json::{Value, json};
use std::io::{Cursor, Read};

mod delimited;
pub(crate) mod transfers;

const EXPORT_LIMIT: u64 = 1000;
const IMPORT_LIMIT: u32 = 100;

fn workbook(fields: Vec<&Field>, rows: Vec<Value>) -> Result<Vec<u8>, XlsxError> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    for (column, field) in fields.into_iter().enumerate() {
        let col = column as u16;
        sheet.write_string(0, col, field.name)?;
        for (index, record) in rows.iter().enumerate() {
            let row = index as u32 + 1;
            match &record[field.name] {
                Value::String(text) => {
                    sheet.write_string(row, col, text)?;
                }
                Value::Array(_) if field.collection_limit().is_some() => {
                    sheet.write_string(row, col, record[field.name].to_string())?;
                }
                Value::Bool(flag) => {
                    sheet.write_boolean(row, col, *flag)?;
                }
                Value::Number(n) => {
                    sheet.write_string(row, col, n.to_string())?;
                }
                _ => {}
            }
        }
    }
    book.save_to_buffer()
}

pub(super) fn export<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let user = actor(request).await?;
        let access = super::FieldAccess::for_request::<R>(request, false).await?;
        let params = request.query(None)?.unwrap_or_default();
        let (fields, records, csv) = project_export::<R>(&user, &params, &access).await?;
        render(R::PATH, fields, records, csv).await
    })
}

// 同步导出、队列执行和下载前的权限复核使用相同筛选、可见列与关系投影。
async fn project_export<R: Resource>(
    user: &Value,
    params: &Value,
    access: &super::FieldAccess,
) -> Result<(Vec<&'static Field>, Vec<Value>, bool), HttpError> {
    let fields = access.readable(R::grid());
    let csv = csv_format(params)?;
    let query = listing::<R>(
        super::scoped::<R>(user, Operation::Index)?,
        params,
        &fields,
        user,
        access,
    )?;
    let rows = query
        .select(crate::relation::columns::<R>(&fields))
        .limit(EXPORT_LIMIT + 1)
        .get_rows()
        .await?;
    if rows.len() > EXPORT_LIMIT as usize {
        return Err(openrust::abort_with(422, "导出最多支持 1000 行，请先筛选记录").into());
    }
    let records = crate::relation::project::<R>(user, rows, &fields).await?;
    Ok((fields, records, csv))
}

fn csv_format(params: &Value) -> Result<bool, HttpError> {
    Ok(match params.get("format").and_then(Value::as_str) {
        None if params.get("format").is_none() => false,
        Some("xlsx") => false,
        Some("csv") => true,
        _ => return Err(invalid("format")),
    })
}

pub(super) fn template<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let access = super::FieldAccess::for_request::<R>(request, true).await?;
        access.check(&json!({}), false)?;
        let fields: Vec<_> = R::form()
            .into_iter()
            .filter(|field| !field.hidden_input() && !access.readonly.contains(field.name))
            .collect();
        if fields.is_empty() {
            return Err(openrust::abort(403).into());
        }
        let csv = csv_format(&request.query(None)?.unwrap_or_default())?;
        render(&format!("{}-template", R::PATH), fields, vec![], csv).await
    })
}

pub(crate) async fn render(
    name: &str,
    fields: Vec<&'static Field>,
    records: Vec<Value>,
    csv: bool,
) -> Result<Response, HttpError> {
    Ok(attachment(name, encode(fields, records, csv).await?, csv))
}

async fn encode(
    fields: Vec<&'static Field>,
    records: Vec<Value>,
    csv: bool,
) -> Result<Vec<u8>, HttpError> {
    tokio::task::spawn_blocking(move || {
        if csv {
            delimited::encode(fields, records)
        } else {
            workbook(fields, records).ok()
        }
    })
    .await
    .map_err(|_| openrust::abort(500))?
    .ok_or_else(|| openrust::abort(422).into())
}

fn attachment(name: &str, bytes: Vec<u8>, csv: bool) -> Response {
    let (ext, mime) = if csv {
        ("csv", "text/csv; charset=utf-8")
    } else {
        (
            "xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        )
    };
    Response::new(bytes)
        .with_header("content-type", mime)
        .with_header(
            "content-disposition",
            format!("attachment; filename=\"{name}.{ext}\""),
        )
        .with_header("cache-control", "private, no-store")
}

pub async fn download(
    name: &str,
    fields: Vec<&'static Field>,
    records: Vec<Value>,
) -> Result<Response, HttpError> {
    render(name, fields, records, false).await
}

// 在解析共享字符串和工作表前，校验实际解压字节数。
fn bounded(bytes: &[u8]) -> Option<()> {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).ok()?;
    let mut remaining = 8 * 1024 * 1024u64;
    if zip.len() > 128 {
        return None;
    }
    for index in 0..zip.len() {
        let file = zip.by_index(index).ok()?;
        if file.size() > remaining {
            return None;
        }
        let size = std::io::copy(&mut file.take(remaining + 1), &mut std::io::sink()).ok()?;
        remaining = remaining.checked_sub(size)?;
    }
    Some(())
}

fn records<R: Resource>(bytes: Vec<u8>) -> Option<Vec<Value>> {
    bounded(&bytes)?;
    let mut book = Xlsx::new(Cursor::new(bytes)).ok()?;
    let sheets = book.sheet_names();
    if sheets.len() != 1 {
        return None;
    }
    let mut reader = book.worksheet_cells_reader(&sheets[0]).ok()?;
    let fields = R::form();
    let mut headers = Vec::new();
    let mut rows: Vec<Value> = Vec::new();
    let mut remaining = 8 * 1024 * 1024usize;
    while let Some(cell) = reader.next_cell_with_formula().ok()? {
        let (row, col) = cell.pos;
        if cell.formula.is_some() || row > IMPORT_LIMIT || col as usize >= fields.len() {
            return None;
        }
        let value = match cell.value {
            DataRef::SharedString(s) => Value::String(s.to_owned()),
            DataRef::String(s) => Value::String(s),
            DataRef::Bool(b) => json!(b),
            DataRef::Int(i) => json!(i),
            DataRef::Float(n) if n.fract() == 0. && n.abs() < 1e15 => json!(n as i64),
            DataRef::Empty => continue,
            _ => return None,
        };
        remaining = remaining.checked_sub(value.as_str().map_or(8, str::len))?;
        if row == 0 {
            let name = fields.iter().find(|f| Some(f.name) == value.as_str())?.name;
            if col as usize != headers.len() || headers.contains(&name) {
                return None;
            }
            headers.push(name);
        } else {
            let key = *headers.get(col as usize)?;
            if row as usize == rows.len() + 1 {
                rows.push(json!({}));
            }
            let record = rows.get_mut(row as usize - 1)?;
            if record.get(key).is_some() {
                return None;
            }
            record[key] = if fields
                .iter()
                .any(|f| f.name == key && f.collection_limit().is_some())
            {
                let list: Value = serde_json::from_str(value.as_str()?).ok()?;
                if !list.is_array() {
                    return None;
                }
                list
            } else {
                value
            };
        }
    }
    (!rows.is_empty()).then_some(rows)
}

pub(super) fn import<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(process::<R>(request, Import::Commit))
}

pub(super) fn preview<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(process::<R>(request, Import::Preview))
}

pub(super) fn failures<R: Resource>(
    request: &mut Request,
) -> HttpFuture<'_, Result<Response, HttpError>> {
    Box::pin(async move {
        let csv = csv_format(&request.query(None)?.unwrap_or_default())?;
        process::<R>(request, Import::Report { csv }).await
    })
}

enum Import {
    Commit,
    Preview,
    Report { csv: bool },
}

async fn upload(request: &mut Request) -> Result<(bool, Vec<u8>), HttpError> {
    let file = request
        .file("file")
        .await?
        .filter(|file| {
            file.size() <= 2 * 1024 * 1024
                && file.client_extension().is_some_and(|ext| {
                    ext.eq_ignore_ascii_case("xlsx") || ext.eq_ignore_ascii_case("csv")
                })
        })
        .ok_or_else(|| invalid("file"))?;
    let csv = file
        .client_extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("csv"));
    let bytes = file.bytes().await?;
    Ok((csv, bytes))
}

async fn parse<R: Resource>(csv: bool, bytes: Vec<u8>) -> Result<Vec<Value>, HttpError> {
    if bytes.len() > 2 * 1024 * 1024 {
        return Err(invalid("file"));
    }
    tokio::task::spawn_blocking(move || {
        if csv {
            delimited::records::<R>(bytes)
        } else {
            records::<R>(bytes)
        }
    })
    .await
    .ok()
    .flatten()
    .ok_or_else(|| invalid("file"))
}

async fn process<R: Resource>(request: &mut Request, mode: Import) -> Result<Response, HttpError> {
    let user = actor(request).await?;
    let (csv, bytes) = upload(request).await?;
    let rows = parse::<R>(csv, bytes).await?;
    let mut values = Vec::new();
    let access = super::FieldAccess::for_request::<R>(request, true).await?;
    let mut failures = Vec::new();
    let total = rows.len();
    for (index, row) in rows.into_iter().enumerate() {
        access.check(&row, false)?;
        let result = super::prepare::<R>(&user, row, false).await;
        if matches!(mode, Import::Commit) {
            values.push(result?);
            continue;
        }
        // 预检只返回逻辑记录序号和字段名，不回显单元格、口令或业务错误详情。
        let names = match result {
            Ok(_) => continue,
            Err(HttpError::Validation(error))
                if error.status_code() == StatusCode::UNPROCESSABLE_ENTITY =>
            {
                error
                    .errors()
                    .keys()
                    .into_iter()
                    .filter(|name| R::form().iter().any(|f| f.name == *name))
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            }
            Err(HttpError::Aborted {
                status: StatusCode::UNPROCESSABLE_ENTITY,
                ..
            }) => Vec::new(),
            Err(error) => return Err(error),
        };
        let fields = match mode {
            Import::Report { .. } => Value::String(names.join(", ")),
            _ => json!(names),
        };
        failures.push(json!({"row":index+2,"fields":fields}));
    }
    if let Import::Report { csv } = mode {
        // 仅从本次校验结果生成，不能接受客户端提交的行号和错误详情。
        const COLUMNS: [Field; 2] = [Field::new("row", "记录序号"), Field::new("fields", "字段")];
        return render(
            &format!("{}-failures", R::PATH),
            COLUMNS.iter().collect(),
            failures,
            csv,
        )
        .await;
    }
    if matches!(mode, Import::Preview) {
        return Response::json(
            StatusCode::OK,
            ApiResult::success(json!({"total":total,"failures":failures})),
        );
    }
    let ids = super::write::create::<R>(&user, values).await?;
    #[cfg(feature = "activitylog")]
    crate::audit::targets::<R>(request, ids.iter().copied());
    Response::json(StatusCode::CREATED, ApiResult::success(json!({"ids":ids})))
}
