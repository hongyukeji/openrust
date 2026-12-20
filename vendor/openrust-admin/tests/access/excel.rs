use super::*;
use calamine::{Reader, Xlsx};
use rust_xlsxwriter::{Formula, Workbook};
use std::io::Cursor;

fn upload_csv(contents: &[u8]) -> http::Request<Body> {
    let mut data=b"--sheet\r\nContent-Disposition: form-data; name=\"file\"; filename=\"records.csv\"\r\nContent-Type: text/csv\r\n\r\n".to_vec();
    data.extend_from_slice(contents);
    data.extend_from_slice(b"\r\n--sheet--\r\n");
    http::Request::post("/service/admin/v1/articles/import?7")
        .header("accept", "application/json")
        .header("sec-fetch-site", "same-origin")
        .header("content-type", "multipart/form-data; boundary=sheet")
        .body(Body::from(data))
        .unwrap()
}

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

fn template(format: &str) -> http::Request<Body> {
    http::Request::post(format!(
        "/service/admin/v1/articles/import/template?7&format={format}"
    ))
    .header("sec-fetch-site", "same-origin")
    .header("accept", "application/json")
    .body(Body::empty())
    .unwrap()
}
fn preview(mut req: http::Request<Body>) -> http::Request<Body> {
    *req.uri_mut() = "/service/admin/v1/articles/import/preview?7"
        .parse()
        .unwrap();
    req
}

fn report(mut req: http::Request<Body>, format: &str) -> http::Request<Body> {
    *req.uri_mut() = format!("/service/admin/v1/articles/import/failures?7&format={format}")
        .parse()
        .unwrap();
    req
}

#[tokio::test]
async fn field_permissions_also_apply_to_spreadsheets() {
    let mut app = restricted_articles().await;
    app.call(template("csv")).await.unwrap().assert_status(403);
    app.call(report(upload_csv(b"title,content\nsecret,text\n"), "csv"))
        .await
        .unwrap()
        .assert_status(403);
    app.call(preview(upload_csv(b"title,content\nsecret,text\n")))
        .await
        .unwrap()
        .assert_status(403);
    app.call(upload_csv(b"title,content\nsecret,text\n"))
        .await
        .unwrap()
        .assert_status(403);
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
    let headers = app.call(template("csv")).await.unwrap();
    headers.assert_ok().assert_download("articles-template.csv");
    assert_eq!(
        std::str::from_utf8(headers.body()).unwrap(),
        "\u{feff}\"title\",\"content\"\r\n"
    );
    let file = app.call(template("xlsx")).await.unwrap();
    file.assert_ok().assert_download("articles-template.xlsx");
    let mut book = Xlsx::new(Cursor::new(file.body())).unwrap();
    assert_eq!(
        book.worksheet_range_at(0).unwrap().unwrap().get_size(),
        (1, 2)
    );
    let check = app
        .call(preview(upload_csv(b"title,content\nA,valid\nB,\n")))
        .await
        .unwrap();
    check
        .assert_ok()
        .assert_json_path("data.total", 2)
        .assert_json_path("data.failures", json!([{"row":3,"fields":["content"]}]));
    let data = b"title,content\nA,valid\n\"private\nvalue\",\n,other\n";
    let csv = app.call(report(upload_csv(data), "csv")).await.unwrap();
    csv.assert_ok().assert_download("articles-failures.csv");
    assert_eq!(
        std::str::from_utf8(csv.body()).unwrap(),
        "\u{feff}\"row\",\"fields\"\r\n\"3\",\"content\"\r\n\"4\",\"title\"\r\n"
    );
    let result = app.call(report(upload_csv(data), "xlsx")).await.unwrap();
    result.assert_ok().assert_download("articles-failures.xlsx");
    let mut book = Xlsx::new(Cursor::new(result.body())).unwrap();
    let errors = book.worksheet_range_at(0).unwrap().unwrap();
    assert_eq!(errors.get_size(), (3, 2));
    assert_eq!(errors[(1, 0)].to_string(), "3");
    assert_eq!(errors[(2, 1)].to_string(), "title");
    app.call(report(upload_csv(data), "html"))
        .await
        .unwrap()
        .assert_status(422);
    let valid = app
        .call(report(upload(&[("ok", "valid")], "content"), "csv"))
        .await
        .unwrap();
    valid.assert_ok();
    assert_eq!(
        std::str::from_utf8(valid.body()).unwrap(),
        "\u{feff}\"row\",\"fields\"\r\n"
    );
    app.call(preview(upload(&[("ok", "valid")], "content")))
        .await
        .unwrap()
        .assert_ok()
        .assert_json_path("data.failures", json!([]));
    app.get("/service/admin/v1/articles?7")
        .await
        .unwrap()
        .assert_json_path("meta.total", 0);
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
    app.call(export("7&format=pdf"))
        .await
        .unwrap()
        .assert_status(422);
    let csv = app
        .call(export("7&format=csv&filter[status]=draft&sort=-title"))
        .await
        .unwrap();
    csv.assert_ok().assert_download("articles.csv");
    assert_eq!(
        std::str::from_utf8(csv.body()).unwrap(),
        "\u{feff}\"id\",\"title\",\"status\",\"author\"\r\n\"3\",\"普通\",\"draft\",\"甲\"\r\n\"2\",\"'=1+1\",\"draft\",\"甲\"\r\n"
    );
    for invalid in [
        &b"title,content\nA,valid\nB,\n"[..],
        b"title,content\nA,valid\nB\n",
        b"title,title\nA,valid\n",
        b"title,content\nA,\xff\n",
        b"title,status\nA,published\n",
        format!("title,content\n{}", "A,text\n".repeat(101)).as_bytes(),
    ] {
        app.call(upload_csv(invalid))
            .await
            .unwrap()
            .assert_status(422);
    }
    app.get("/service/admin/v1/articles?7")
        .await
        .unwrap()
        .assert_json_path("meta.total", 2);
    app.call(upload_csv(
        "\u{feff}title,content\r\n\"含,逗号\",\"双\"\"引号\n换行\"\r\n".as_bytes(),
    ))
    .await
    .unwrap()
    .assert_status(201);
    app.get("/service/admin/v1/articles/4?7")
        .await
        .unwrap()
        .assert_json_path("data.title", "含,逗号")
        .assert_json_path("data.content", "双\"引号\n换行");
    db.statement("WITH RECURSIVE batch(i) AS (VALUES(1) UNION ALL SELECT i+1 FROM batch WHERE i<999) INSERT INTO articles(title,content,status,author_id) SELECT '批量'||i,'内容','draft',7 FROM batch",&[]).await.unwrap();
    app.call(export("7")).await.unwrap().assert_status(422);
    app.call(export("7&format=csv"))
        .await
        .unwrap()
        .assert_status(422);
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
    app.call(template("csv")).await.unwrap().assert_status(403);
    app.call(report(upload_csv(b"title,content\nsecret,text\n"), "csv"))
        .await
        .unwrap()
        .assert_status(403);
    app.call(preview(upload(&[("ok", "valid")], "content")))
        .await
        .unwrap()
        .assert_status(403);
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
