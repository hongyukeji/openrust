use super::*;
use calamine::{Reader, Xlsx};
use rust_xlsxwriter::{Formula, Workbook};
use std::io::Cursor;

pub(super) fn upload(rows: &[(&str, &str)], header: &str) -> http::Request<Body> {
    let mut book = Workbook::new();
    let sheet = book.add_worksheet();
    sheet
        .write_string(0, 0, "title")
        .unwrap()
        .write_string(0, 1, header)
        .unwrap();
    for (i, (title, content)) in rows.iter().enumerate() {
        let row = i as u32 + 1;
        if *title == "formula" {
            sheet.write_formula(row, 0, Formula::new("=1+1")).unwrap();
        } else {
            sheet.write_string(row, 0, *title).unwrap();
        }
        sheet.write_string(row, 1, *content).unwrap();
    }
    let mut data=b"--sheet\r\nContent-Disposition: form-data; name=\"file\"; filename=\"records.xlsx\"\r\nContent-Type: application/vnd.openxmlformats-officedocument.spreadsheetml.sheet\r\n\r\n".to_vec();
    data.extend(book.save_to_buffer().unwrap());
    data.extend_from_slice(b"\r\n--sheet--\r\n");
    http::Request::post("/service/admin/v1/articles/import?7")
        .header("accept", "application/json")
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "multipart/form-data; boundary=sheet")
        .body(Body::from(data))
        .unwrap()
}

#[tokio::test]
async fn field_permissions_also_apply_to_spreadsheets() {
    let mut app = restricted_articles().await;
    app.call(upload(&[("不能写入", "测试")], "content"))
        .await
        .unwrap()
        .assert_status(403);
    let req = http::Request::post("/service/admin/v1/articles/export?7")
        .header("sec-fetch-site", "same-origin")
        .header("accept", "application/json")
        .body(Body::empty())
        .unwrap();
    let response = app.call(req).await.unwrap();
    response.assert_ok();
    let mut book = Xlsx::new(Cursor::new(response.body())).unwrap();
    let rows = book.worksheet_range_at(0).unwrap().unwrap();
    assert_eq!(rows.get_size(), (2, 2));
    assert_eq!(rows[(0, 1)].to_string(), "content");
    assert_eq!(rows[(1, 1)].to_string(), "公开正文");
}

#[tokio::test]
async fn excel_honors_grid_scope_create_rules_and_atomicity() {
    let mut app = application();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("CREATE TABLE articles (id INTEGER PRIMARY KEY, title TEXT UNIQUE, content TEXT, status TEXT, author_id INTEGER)",&[]).await.unwrap();
    db.statement("CREATE TABLE users (id INTEGER PRIMARY KEY,name TEXT)", &[])
        .await
        .unwrap();
    db.statement("INSERT INTO users VALUES (7,'甲'),(9,'乙')", &[])
        .await
        .unwrap();
    db.statement(
        "INSERT INTO articles VALUES (1,'他人','隐藏','draft',9)",
        &[],
    )
    .await
    .unwrap();
    let export = |params: &str| {
        http::Request::post(format!("/service/admin/v1/articles/export?{params}"))
            .header("sec-fetch-site", "same-origin")
            .header("accept", "application/json")
            .body(Body::empty())
            .unwrap()
    };
    app.call(export("9")).await.unwrap().assert_status(403);
    for bad in [
        upload(&[("失败", "published")], "status"),
        upload(&[("formula", "正文")], "content"),
        upload(&[("合法", "正文"), ("缺正文", "")], "content"),
    ] {
        app.call(bad).await.unwrap().assert_status(422);
    }
    app.call(upload(&[("首行", "正文"), ("他人", "重复")], "content"))
        .await
        .unwrap()
        .assert_status(500);
    app.get("/service/admin/v1/articles?7")
        .await
        .unwrap()
        .assert_json_path("meta.total", 0);
    app.call(upload(&[("=1+1", "隐藏"), ("普通", "正文")], "content"))
        .await
        .unwrap()
        .assert_status(201);
    let response = app
        .call(export("7&filter[status]=draft&sort=-title"))
        .await
        .unwrap();
    response.assert_ok().assert_download("articles.xlsx");
    let mut book = Xlsx::new(Cursor::new(response.body())).unwrap();
    let range = book.worksheet_range_at(0).unwrap().unwrap();
    let data: Vec<Vec<_>> = range
        .rows()
        .map(|r| r.iter().map(ToString::to_string).collect())
        .collect();
    assert_eq!(
        data,
        [
            ["id", "title", "status", "author"],
            ["3", "普通", "draft", "甲"],
            ["2", "=1+1", "draft", "甲"]
        ]
    );
    assert!(book.worksheet_formula("Sheet1").unwrap().is_empty());
    let response = app.call(export("7&search=1")).await.unwrap();
    let mut book = Xlsx::new(Cursor::new(response.body())).unwrap();
    assert_eq!(book.worksheet_range_at(0).unwrap().unwrap().height(), 2);
    db.statement("WITH RECURSIVE batch(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM batch WHERE i<999) INSERT INTO articles(title,content,status,author_id) SELECT '批量'||i,'内容','draft',7 FROM batch",&[]).await.unwrap();
    app.call(export("7")).await.unwrap().assert_status(422);
    app.call(upload(&[("超限", "内容"); 101], "content"))
        .await
        .unwrap()
        .assert_status(422);
    app.app()
        .make::<GateRegistry>()
        .await
        .unwrap()
        .define("article.create", |_, _| {
            Box::pin(async { Ok(false.into()) })
        });
    app.call(upload(&[("无权新增", "内容")], "content"))
        .await
        .unwrap()
        .assert_status(403);
    app.app()
        .make::<GateRegistry>()
        .await
        .unwrap()
        .define("article.view_any", |_, _| {
            Box::pin(async { Ok(false.into()) })
        });
    app.call(export("7")).await.unwrap().assert_status(403);
}

struct TaggedRows;
impl Resource for TaggedRows {
    const PATH: &'static str = Articles::PATH;
    const ABILITY: &'static str = Articles::ABILITY;
    const IMPORT: bool = true;
    const EXPORT: bool = true;
    const FIELDS: &'static [Field] = &[
        Field::new("id", "编号").kind(FieldType::Integer),
        Field::new("title", "标题").writable("required|string"),
        Field::new("content", "关键词").tags(2).writable("required"),
    ];
    fn scope(actor: &Value, op: Operation) -> Result<Builder<'static>, HttpError> {
        Articles::scope(actor, op)
    }
    fn creating(actor: &Value, values: Values) -> Result<Values, HttpError> {
        Articles::creating(actor, values)
    }
}

#[tokio::test]
async fn collection_import_rejects_non_lists_and_duplicates_before_inserting_any_row() {
    let mut app = resource_app::<TaggedRows, false>();
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    let db = app
        .app()
        .make::<DatabaseManager>()
        .await
        .unwrap()
        .connection(None)
        .unwrap();
    db.statement("CREATE TABLE articles (id INTEGER PRIMARY KEY, title TEXT, content TEXT, status TEXT, author_id INTEGER)",&[]).await.unwrap();
    let tags = r#"["=1+1","中,文"]"#;
    for invalid in [
        "null",
        "{}",
        "abc",
        r#"["same","same"]"#,
        r#"["x","y","z"]"#,
    ] {
        app.call(upload(
            &[("不能部分保存", tags), ("错误输入", invalid)],
            "content",
        ))
        .await
        .unwrap()
        .assert_status(422);
    }
    app.call(upload(&[("保留原值", tags)], "content"))
        .await
        .unwrap()
        .assert_status(201);
    let req = http::Request::post("/service/admin/v1/articles/export?7")
        .header("sec-fetch-site", "same-origin")
        .header("accept", "application/json")
        .body(Body::empty())
        .unwrap();
    let response = app.call(req).await.unwrap();
    response.assert_ok();
    let mut book = Xlsx::new(Cursor::new(response.body())).unwrap();
    let rows = book.worksheet_range_at(0).unwrap().unwrap();
    assert_eq!(rows.get_size(), (2, 3));
    assert_eq!(rows[(1, 1)].to_string(), "保留原值");
    assert_eq!(rows[(1, 2)].to_string(), tags);
    assert!(book.worksheet_formula("Sheet1").unwrap().is_empty());
}
