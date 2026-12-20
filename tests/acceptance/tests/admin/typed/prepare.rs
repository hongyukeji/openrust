//! 只改动独立副本的博客模型和迁移，同步编译开发文档中的表单工具原例。
use std::{
    fs,
    path::{Path, PathBuf},
};
fn migration(root: &Path, name: &str) -> PathBuf {
    let files = fs::read_dir(root.join("modules/blog/database/migrations"))
        .unwrap()
        .map(|i| i.unwrap().path())
        .filter(|p| p.file_name().unwrap().to_str().unwrap().ends_with(name))
        .collect::<Vec<_>>();
    let [file] = files.as_slice() else {
        panic!("应当只有一个 {name}")
    };
    file.clone()
}
use super::host::HostFile;
pub(super) fn apply(root: &Path) -> Vec<HostFile> {
    assert_eq!(root, acceptance::source());
    let mut edits = std::collections::BTreeMap::new();
    let mut change = |file: &Path, before: &str, after: &str| {
        let body = edits
            .entry(file.to_path_buf())
            .or_insert_with(|| fs::read_to_string(file).unwrap());
        assert_eq!(
            body.matches(before).count(),
            1,
            "{} 中无法唯一定位 {before}",
            file.display()
        );
        assert!(!body.contains(after));
        *body = body.replace(before, after);
    };
    let article = root.join("modules/blog/src/admin/resources/articles.rs");
    let docs = fs::read_to_string(root.join("docs/zh-Hans/packages/admin.md")).unwrap();
    let example = docs
        .split_once("{#tool-forms}")
        .unwrap()
        .1
        .split_once("```rust")
        .unwrap()
        .1
        .split_once("```")
        .unwrap()
        .0;
    // 密码字段不能进入导入管线。仅变更本次表单夹具，保留导出和操作队列。
    change(
        &article,
        "const IMPORT: bool = true;",
        "const IMPORT: bool = false;",
    );
    change(
        &article,
        "const QUEUED_IMPORT: bool = true;",
        "const QUEUED_IMPORT: bool = false;",
    );
    change(
        &article,
        "pub struct Articles;",
        &format!("pub struct Articles;\nmod tool_fixture {{\n{example}\n}}\n"),
    );
    change(
        &article,
        "    fn grid()",
        r##"    fn display(field:&Field,value:&Value)->Option<String>{
        match field.name {
            "pieces"=>Some(format!("<b>Units {value}</b>")),
            "citizen"=>Some("Restricted".into()),
            _=>None
        }
    }
    fn grid()"##,
    );
    change(
        &article,
        r##"RANGE_FILTERS: &'static [&'static str] = &["id"]"##,
        r##"RANGE_FILTERS: &'static [&'static str] = &["visited_on","id"]"##,
    );
    change(
        &article,
        r##"&["title", "summary"]).columns(2)"##,
        r##"&["title", "priority", "pieces", "summary"]).columns(2)"##,
    );
    change(
        &article,
        r##"&["category_id", "tag_ids"]"##,
        r##"&["category_id","sub_id","tag_ids"]"##,
    );
    change(
        &article,
        "        openrust_admin::RelationSelect::new::<super::tags::Tags>(",
        r##"        openrust_admin::RelationSelect::new::<super::categories::Categories>(
            "sub_id","下级分类","name",openrust_admin::Link::BelongsTo,
        ).depends_on("category_id","parent_id"),
        openrust_admin::RelationSelect::new::<super::tags::Tags>("##,
    );
    change(&article, r##"&["title"];"##, r##"&["title","priority"];"##);
    change(
        &article,
        "    const ACTIONS:",
        r##"    const QUEUED_ACTIONS: &'static [&'static str]=&["annotate"];
    const ACTIONS:"##,
    );
    change(
        &article,
        r##"        name: "restore","##,
        r##"        name:"annotate",
        label:"Annotate",
        fields:&[Field::new("note","Note").writable("required|string|max:60")],
        handle:|query,input|Box::pin(async move{
            if input.values["note"].as_str().and_then(|s|s.parse::<i64>().ok())==Some(input.id){return Err(openrust::abort(422).into())}
            let note=input.values["note"].as_str().ok_or_else(||openrust::abort(422))?;
            query.update(Values::new().set("summary",note.to_owned())).await?;
            Ok(())
        }),
    },Action{
        name: "restore","##,
    );
    change(
        &article,
        r##"    const BULK_ACTIONS: &'static [&'static str] = &["move_category"];"##,
        r##"    const BULK_ACTIONS: &'static [&'static str] = &["move_category","restore","annotate"];"##,
    );
    change(
        &article,
        r##"fields: &[Field::new("source_revision","##,
        r##"fields: &[
            Field::new("notify","通知").checkbox().writable("required|boolean:strict"),
            Field::new("reason","说明").only_when_required().writable("nullable|required_if:notify,true|string|max:120"),
            Field::new("channel","渠道").radio().writable("required|string")
                .options(&[("local","站内"),("mail","邮件")]).initial_option("local"),
            Field::new("source_revision","##,
    );
    change(
        &article,
        r##"Field::new("summary", "摘要").writable("nullable|string|max:500"),"##,
        r##"Field::new("priority", "加急").checkbox().writable("sometimes|boolean:strict"),
        Field::new("weighting","权重").slider(-10,10).writable("nullable"),
        Field::new("keywords","关键词").tags(2).writable("nullable"),
        Field::new("instructions","步骤").repeater(2).writable("nullable"),
        Field::new("attributes","属性").key_value(2).writable("nullable"),
        Field::new("formats","父格式").transfer(2,&[("pdf","PDF"),("epub","EPUB"),("txt","TXT")]).writable("required"),
        Field::new("glyph","图标").options(&[("roles","用户角色"),("settings","系统设置"),("articles","文章图标")])
            .icon_picker().writable("nullable").initial_option("roles"),
        Field::new("catalog","目录").options(&[("journal","期刊"),("book","出版物"),("art","艺术"),("design","设计")])
            .tree_select(&[("art","book"),("design","art")]).writable("nullable").initial_option("journal"),
        Field::new("origin_code","来源").hidden("backoffice"),
        Field::new("password","业务密码").password(),
        Field::new("cellphone","手机").mobile().writable("nullable"),
        Field::new("citizen","证件").id_card().writable("nullable"),
        Field::new("region_code","配送地区").options(&[("01","北区"),("0101","一街"),("02","南区"),("0202","二街")])
            .region(&[("0101","01"),("0202","02")]).writable("nullable").filterable(),
        Field::new("market","区域").options(&[("hz","杭州"),("cn","中国"),("zj","浙江")])
            .cascader(&[("hz","zj"),("zj","cn")]).writable("nullable"),
        Field::new("shade","颜色").color().writable("nullable"),
        Field::new("formatted","富文本").rich_text().writable("nullable"),
        Field::new("settings_text","附加信息").json().writable("nullable|max:3000"),
        Field::new("cost","费用").money("CNY",2).writable("nullable"),
        Field::new("weight","重量").decimal(5).writable("nullable"),
        Field::new("visited_on","访问日").kind(FieldType::Date).writable("nullable"),
        Field::new("leaving_on","离开日").kind(FieldType::Date).after_or_equal("visited_on").writable("nullable"),
        Field::new("alert_time","提醒时刻").kind(FieldType::Time).writable("nullable"),
        Field::new("alert_until","提醒截止").kind(FieldType::Time).after_or_equal("alert_time").writable("nullable"),
        Field::new("pieces", "件数").kind(FieldType::Integer).writable("sometimes|integer:strict"),
        Field::new("summary", "摘要").only_when_required().writable("nullable|required_if:priority,true|required_if:pieces,10,20|string|max:500"),"##,
    );
    change(
        &article,
        "    const EXPORT:",
        r##"    const PROTECTED_FIELDS: &'static [&'static str] = &["cellphone","citizen","password"];
    const EXPORT:"##,
    );
    change(
        &article,
        r##"f.name != "content""##,
        r##"!matches!(f.name,"content"|"cellphone"|"citizen"|"password"|"origin_code")"##,
    );
    change(
        &article,
        r##"Field::new("url","##,
        r##"Field::new("verified","已核对").checkbox().writable("required|boolean:strict"),
            Field::new("formats","格式").multi_select(2,&[("pdf","PDF"),("epub","EPUB"),("txt","TXT")]).writable("nullable"),
            Field::new("snippet","片段").code().writable("nullable|max:2000"),
            Field::new("commendation","推荐理由").only_when_required().writable("nullable|required_if:stars,5|string|max:100"),
            Field::new("stars","评分").rating().writable("nullable"),
            Field::new("progress","进度").percent(2).writable("nullable"),
            Field::new("expires_at","到期时间").kind(FieldType::UtcDateTime).after_or_equal("verified_at").writable("nullable"),
            Field::new("from_time","开始").kind(FieldType::Time).writable("nullable"),
            Field::new("until_time","截止").kind(FieldType::Time).after_or_equal("from_time").writable("nullable"),
            Field::new("verified_at","核对时间").kind(FieldType::UtcDateTime).writable("nullable"),
            Field::new("proof","依据").only_when_required().writable("nullable|required_if:verified,true|string|max:60"),
            Field::new("url","##,
    );
    let table = migration(root, "_create_blog_articles.rs");
    change(
        &table,
        r##"table.string("title", 160);"##,
        r##"table.string("title", 160);
                    table.big_integer("weighting").nullable();
                    table.text("keywords").nullable();
                    table.text("instructions").nullable();
                    table.text("attributes").nullable();
                    table.text("formats").nullable();
                    table.string("glyph",30).nullable();
                    table.string("catalog",30).nullable();
                    table.unsigned_big_integer("sub_id").nullable();
                    table.string("origin_code",32).nullable();
                    table.string("password",255).nullable();
                    table.string("cellphone",16).nullable();
                    table.string("citizen",18).nullable();
                    table.string("region_code",30).nullable();
                    table.string("market",30).nullable();
                    table.string("shade",7).nullable();
                    table.text("formatted").nullable();
                    table.text("settings_text").nullable();
                    table.string("cost",64).nullable();
                    table.string("weight",64).nullable();
                    table.string("visited_on",10).nullable();
                    table.string("leaving_on",10).nullable();
                    table.string("alert_time",8).nullable();
                    table.string("alert_until",8).nullable();
                    table.boolean("priority").default(false);
                    table.big_integer("pieces").default(1_i64);"##,
    );
    let table = migration(root, "_create_blog_references.rs");
    change(
        &table,
        "table.id();",
        r##"table.id();
                    table.text("formats").nullable();
                    table.text("snippet").nullable();
                    table.string("commendation",100).nullable();
                    table.big_integer("stars").nullable();
                    table.string("progress",16).nullable();
                    table.string("verified_at",20).nullable();
                    table.string("expires_at",20).nullable();
                    table.string("from_time",8).nullable();
                    table.string("until_time",8).nullable();
                    table.boolean("verified").default(false);
                    table.string("proof",60).nullable();"##,
    );
    // 三个文件只在隔离快照编译期间改写，离开作用域即恢复。复用同一路径的框架缓存。
    edits
        .into_iter()
        .map(|(file, updated)| {
            let original = fs::read_to_string(&file).unwrap();
            HostFile::edit(file, &[(&original, &updated)])
        })
        .collect()
}
