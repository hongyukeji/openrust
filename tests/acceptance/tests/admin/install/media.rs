use super::*;
const BRAND: &str = "settings/ui_brand";
const SITE: &str = "settings/website";
const UPLOADS: &str = "settings/ui_uploads";
fn dimensions(bytes: &[u8]) -> (u32, u32) {
    assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
    (
        u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
        u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
    )
}
pub(super) fn upload(c: &Client, png: &[u8], status: u16, folder: Option<u64>) -> Option<u64> {
    let mut data=b"--image-test\r\nContent-Disposition: form-data; name=\"file\"; filename=\"brand-test.png\"\r\nContent-Type: image/png\r\n\r\n".to_vec();
    data.extend_from_slice(png);
    data.extend_from_slice(b"\r\n--image-test--\r\n");
    let url = folder.map_or_else(|| "media".to_owned(), |id| format!("media?folder_id={id}"));
    let (_, body) = c.fetch(
        "POST",
        &url,
        &[status],
        &[
            ("Content-Type", "multipart/form-data; boundary=image-test"),
            ("X-CSRF-TOKEN", &c.token),
            ("Accept", "application/json"),
        ],
        &data,
    );
    let result: Value = serde_json::from_slice(&body).unwrap();
    if status == 201 {
        Some(number(&result["data"]["id"]))
    } else {
        assert!(result["errors"].get("file").is_some());
        None
    }
}
fn bytes(c: &Client, path: &str) -> Vec<u8> {
    c.raw("GET", path, &[200], Null, "")
}
fn library(c: &Client, filters: &str) -> u64 {
    number(&c.read(&format!("media?{filters}"))["meta"]["total"])
}
fn refs(c: &Client, filters: &str) -> Vec<String> {
    let mut refs = array(&c.get(&format!("media?{filters}"))[0]["references"])
        .iter()
        .map(|v| text(v).to_owned())
        .collect::<Vec<_>>();
    refs.sort();
    refs
}
fn policy(c: &Client, baseline: &Value, png: &[u8]) -> (u64, u64) {
    assert_eq!(baseline["disk"], "local");
    for invalid in [
        json!({"disk":"public"}),
        json!({"disk":"other"}),
        json!({"directory":"../public"}),
        json!({"max_kib":5121}),
        json!({"jpeg":false,"png":false,"webp":false,"pdf":false}),
    ] {
        c.write(
            "PATCH",
            UPLOADS,
            422,
            json!({"original":baseline,"values":invalid}),
        );
    }
    let target = c.host.root.join("storage/app/private/admin");
    fs::create_dir_all(&target).unwrap();
    fs::write(target.join("blocked"), "file").unwrap();
    let blocked = json!({"original":baseline,"values":{"directory":"blocked"}});
    c.write("POST", "settings/ui_uploads/test", 503, blocked.clone());
    c.write("PATCH", UPLOADS, 503, blocked);
    let draft = json!({"original":baseline,"values":{"directory":"news","max_kib":1,"png":false}});
    c.write("POST", "settings/ui_uploads/test", 204, draft.clone());
    assert_eq!(fs::read_dir(target.join("news")).unwrap().count(), 0);
    assert_eq!(&c.get(UPLOADS)["values"], baseline);
    for status in [204, 409] {
        c.write("PATCH", UPLOADS, status, draft.clone());
    }
    assert_eq!(
        c.get("media/policy"),
        json!({"max_kib":1,"extensions":["jpg","jpeg","webp","pdf"]})
    );
    assert_eq!(upload(c, png, 422, None), None);
    let current = updated(baseline, draft["values"].clone());
    c.write(
        "PATCH",
        UPLOADS,
        204,
        json!({"original":current,"values":{"png":true}}),
    );
    assert_eq!(upload(c, &[png, &[b'x'; 1024]].concat(), 422, None), None);
    let started = now();
    let id = upload(c, png, 201, None).unwrap();
    assert_eq!(fs::read_dir(target.join("news/1")).unwrap().count(), 1);
    c.write(
        "POST",
        "settings/ui_uploads/reset",
        204,
        json!({"original":updated(&current,json!({"png":true}))}),
    );
    assert_eq!(bytes(c, &format!("media/{id}")), png);
    assert!(
        array(&c.get("audit?event=admin.api.settings.ui_uploads.test")["items"])
            .iter()
            .any(|r| r["status"] == 204)
    );
    (id, started)
}
fn crop(c: &Client, baseline: &Value, wide: &[u8], private: &str) -> Value {
    let id = upload(c, wide, 201, None).unwrap();
    let url = format!("media/{id}");
    let thumb = format!("{url}/thumbnail");
    assert_eq!(dimensions(&bytes(c, &thumb)), (192, 64));
    let region = json!({"x":192,"y":0,"width":192,"height":128});
    for invalid in [
        json!({"x":193}),
        json!({"width":0}),
        json!({"y":-1}),
        json!({"user_id":2}),
    ] {
        c.write(
            "POST",
            &format!("{url}/crop"),
            422,
            updated(&region, invalid),
        );
    }
    let copy = c.insert(&format!("{url}/crop"), region.clone());
    assert_eq!(dimensions(&bytes(c, &format!("media/{copy}"))), (192, 128));
    assert_eq!(bytes(c, &url), wide);
    assert!(
        array(&c.get("audit?event=admin.api.media.crop")["items"])
            .iter()
            .any(|r| r["ids"] == json!([copy]))
    );
    c.write("DELETE", "media", 204, json!({"ids":[id,copy]}));
    c.deny(&thumb, 404);
    c.write(
        "PATCH",
        UPLOADS,
        204,
        json!({"original":baseline,"values":{"png":false}}),
    );
    c.write(
        "POST",
        &format!("{private}/crop"),
        422,
        json!({"x":0,"y":0,"width":1,"height":1}),
    );
    c.write(
        "POST",
        "settings/ui_uploads/reset",
        204,
        json!({"original":updated(baseline,json!({"png":false}))}),
    );
    region
}
struct Image<'a> {
    id: u64,
    private: String,
    public: String,
    signed: String,
    png: &'a [u8],
    stamp: u64,
}
fn links<'a>(c: &Client, id: u64, started: u64, png: &'a [u8]) -> Image<'a> {
    let private = format!("media/{id}");
    let public = format!("branding/{id}");
    let url = format!("{private}/link");
    for bad in [
        json!({"minutes":0}),
        json!({"minutes":61}),
        json!({"minutes":5,"public":true}),
    ] {
        c.write("POST", &url, 422, bad);
    }
    let deadline = now() + 900;
    let link = c.write("POST", &url, 200, json!({"minutes":15}));
    let signed = text(&link["data"]["url"]).to_owned();
    assert!(signed.starts_with(&endpoint(&format!("{private}/temporary?"))));
    assert!((deadline..=now() + 900).contains(&number(&link["data"]["expires_at"])));
    assert_eq!(bytes(c, &signed), png);
    c.deny(&format!("{private}/temporary"), 403);
    c.deny(&format!("{signed}&extra=1"), 403);
    Client::new(c.host).deny(&signed, 401);
    let log = c.get("audit?event=admin.api.media.link");
    assert!(
        array(&log["items"])
            .iter()
            .any(|r| r["record"] == id && r["actor"] == "1" && r["status"] == 200)
    );
    assert!(!log["items"].to_string().contains("signature"));
    let media = c.get("media");
    let first = &media[0];
    assert_eq!(first["width"], 1);
    assert_eq!(first["height"], 1);
    let stamp = number(&first["uploaded_at"]);
    assert!((started..=now()).contains(&stamp));
    assert_eq!(
        library(
            c,
            &format!(
                "uploaded_from={stamp}&uploaded_before={}&type=image",
                stamp + 1
            )
        ),
        1
    );
    assert_eq!(library(c, &format!("uploaded_before={stamp}")), 0);
    assert_eq!(library(c, &format!("uploaded_from={}", stamp + 1)), 0);
    for invalid in [
        "uploaded_from=-1",
        "uploaded_before=bad",
        "uploaded_from=5&uploaded_before=5",
        "uploaded_from=6&uploaded_before=5",
        "user_id=0",
        "user_id=abc",
        "usage=unknown",
        "type=html",
    ] {
        c.deny(&format!("media?{invalid}"), 422);
    }
    assert_eq!(
        library(c, "user_id=1&type=image&usage=unused&search=brand-test"),
        1
    );
    for filter in ["user_id=2", "usage=used", "type=pdf"] {
        assert_eq!(library(c, filter), 0);
    }
    c.deny(&public, 404);
    Image {
        id,
        private,
        public,
        signed,
        png,
        stamp,
    }
}
fn authorize(c: &Client, file: &Image, original: &Value, region: &Value) -> Value {
    let h = c.host;
    let admin = h.rows("SELECT id FROM admin_roles WHERE name='administrator'")[0][0].clone();
    for (owner, ability, status) in [
        (2, "admin.media.manage_all", 404),
        (1, "admin.media.view", 403),
    ] {
        h.change(
            "UPDATE admin_media SET user_id=? WHERE id=?",
            &json!([[owner, file.id]]),
        );
        h.change(
            "DELETE FROM admin_role_permissions WHERE ability=?",
            &json!([[ability]]),
        );
        if owner == 2 {
            assert_eq!(library(c, "user_id=2&usage=unused"), 0);
            assert_eq!(library(c, &format!("uploaded_from={}", file.stamp)), 0);
        } else {
            c.deny("media?usage=used", 403);
        }
        c.deny(&file.signed, status);
        c.deny(&format!("{}/thumbnail", file.private), status);
        c.write(
            "POST",
            &format!("{}/crop", file.private),
            status,
            region.clone(),
        );
        c.write(
            "POST",
            &format!("{}/link", file.private),
            status,
            json!({"minutes":1}),
        );
        c.write(
            "PATCH",
            BRAND,
            status,
            json!({"original":original,"values":{"logo":format!("media:{}",file.id)}}),
        );
    }
    h.change(
        "INSERT INTO admin_role_permissions(role_id,ability) VALUES (?,?)",
        &json!([
            [admin, "admin.media.manage_all"],
            [admin, "admin.media.view"]
        ]),
    );
    admin
}
fn folders(c: &Client, f: &Image) {
    let folders = "media/folders";
    for name in ["..", "a/b", "   ", &"a".repeat(81)] {
        c.write("POST", folders, 422, json!({"name":name}));
    }
    c.deny("media?folder_id=-1", 422);
    let id = c.insert(folders, json!({"name":"Logos"}));
    let path = format!("{folders}/{id}");
    let list = format!("folder_id={id}");
    c.write("POST", folders, 409, json!({"name":" Logos "}));
    c.write("PUT", &path, 200, json!({"name":"Identity"}));
    assert_eq!(
        c.get(folders),
        json!([{"id":id,"user_id":1,"name":"Identity"}])
    );
    let second = upload(c, f.png, 201, Some(id)).unwrap();
    assert_eq!(library(c, &list), 1);
    assert_eq!(library(c, "folder_id=0"), 1);
    let target = format!("{path}/move");
    c.write("POST", &target, 422, json!({"ids":[f.id,f.id]}));
    c.write("POST", &target, 404, json!({"ids":[f.id,999999]}));
    assert_eq!(library(c, "folder_id=0"), 1);
    let pair = json!({"ids":[f.id,second]});
    c.write("POST", &target, 204, pair.clone());
    assert_eq!(library(c, &list), 2);
    assert_eq!(library(c, &format!("{list}&usage=used")), 1);
    assert_eq!(
        c.get(&format!("media?{list}&usage=used"))[0]["uploaded_at"],
        f.stamp
    );
    for url in [&f.public, &f.private, &f.signed] {
        assert_eq!(bytes(c, url), f.png);
    }
    c.write("DELETE", &path, 409, json!({}));
    let events = c.get("audit?event=admin.api.media.folders.move");
    assert!(
        array(&events["items"])
            .iter()
            .any(|e| e["destination"] == id && e["ids"] == pair["ids"] && e["actor"] == "1")
    );
    c.write("POST", "media/folders/0/move", 204, pair);
    c.write("DELETE", &path, 204, json!({}));
    c.write("POST", &target, 404, json!({"ids":[f.id]}));
    let delete = |id, status| c.write("DELETE", "media", status, json!({"ids":[second,id]}));
    for (last, status) in [(f.id, 409), (second, 422), (999999, 404)] {
        delete(last, status);
    }
    assert_eq!(bytes(c, &f.private), f.png);
    assert_eq!(bytes(c, &format!("media/{second}")), f.png);
    let third = upload(c, f.png, 201, None).unwrap();
    let root = c
        .host
        .root
        .join("storage/app/private")
        .canonicalize()
        .unwrap();
    let paths = [second, third].map(|id| {
        let rows = c
            .host
            .query("SELECT path FROM admin_media WHERE id=?", &json!([id]));
        let path = root.join(text(&rows[0][0])).canonicalize().unwrap();
        assert!(path.starts_with(&root));
        path
    });
    let cleanup = "media/cleanup";
    c.host.sql("CREATE TRIGGER refuse_media BEFORE DELETE ON admin_media BEGIN SELECT RAISE(ABORT,'fixture'); END");
    delete(third, 500);
    for path in &paths {
        assert_eq!(fs::read(path).unwrap(), f.png);
    }
    assert_eq!(c.get(cleanup), json!([]));
    c.host.sql("DROP TRIGGER refuse_media");
    let blocked = &paths[1];
    let saved = blocked.with_extension("saved");
    fs::rename(blocked, &saved).unwrap();
    fs::create_dir(blocked).unwrap();
    assert_eq!(delete(third, 202)["data"], json!({"pending":[third]}));
    assert!(!paths[0].exists());
    assert_eq!(c.get(cleanup), json!([third]));
    c.deny(&format!("media/{third}"), 404);
    fs::remove_dir(blocked).unwrap();
    fs::rename(saved, blocked).unwrap();
    c.write("POST", cleanup, 404, json!({"ids":[second,third]}));
    assert_eq!(fs::read(blocked).unwrap(), f.png);
    c.write("POST", cleanup, 204, json!({"ids":[third]}));
    assert!(!blocked.exists());
    assert_eq!(c.get(cleanup), json!([]));
    let entries = c.get("audit?event=admin.api.media.bulk_delete");
    assert!(
        array(&entries["items"])
            .iter()
            .any(|e| e["ids"] == json!([second, third]) && e["status"] == 202)
    );
    assert!(!entries["items"].to_string().contains("brand-test.png"));
    c.write("DELETE", &f.private, 409, json!({}));
}
fn branding(c: &Client, f: &Image, original: &Value, image: &str) -> Value {
    c.write(
        "PATCH",
        BRAND,
        404,
        json!({"original":original,"values":{"logo":image,"background":"media:999999"}}),
    );
    c.deny(&f.public, 404);
    assert_eq!(original["layout"], "side");
    assert_eq!(original["watermark"], false);
    let change = json!({"original":original,"values":{"title":"研发 <后台>","primary":"#189456","logo":image,"background":image,"layout":"mixed","watermark":true}});
    for invalid in [
        json!({"layout":"floating"}),
        json!({"watermark":"yes"}),
        json!({"primary":"#123"}),
    ] {
        c.write(
            "PATCH",
            BRAND,
            422,
            json!({"original":original,"values":invalid}),
        );
    }
    for status in [204, 409] {
        c.write("PATCH", BRAND, status, change.clone());
    }
    assert_eq!(c.get(BRAND)["values"], change["values"]);
    let (headers, body) = Client::new(c.host).fetch("GET", &f.public, &[200], &[], &[]);
    assert_eq!(body, f.png);
    for header in ["content-type: image/png", "cache-control: no-store"] {
        assert!(
            headers
                .lines()
                .any(|line| line.eq_ignore_ascii_case(header))
        );
    }
    assert_eq!(
        refs(c, "type=image&search=brand-test"),
        ["ui_brand.background", "ui_brand.logo"]
    );
    assert_eq!(library(c, "usage=used&type=image"), 1);
    assert_eq!(library(c, "usage=unused"), 0);
    folders(c, f);
    let site = c.get(SITE)["values"].take();
    c.write(
        "PATCH",
        SITE,
        204,
        json!({"original":site,"values":{"icon":image}}),
    );
    assert!(
        array(&c.get("audit?event=admin.api.settings.ui_brand.update")["items"])
            .iter()
            .any(|r| r["actor"] == "1" && r["status"] == 204)
    );
    if !c.host.mode.api {
        let html = String::from_utf8(bytes(c, "/admin/settings")).unwrap();
        for tag in [
            "<title>研发 &lt;后台&gt;</title>",
            "data-primary=\"#189456\"",
            "data-layout=\"mixed\"",
            "data-watermark=\"true\"",
        ] {
            assert!(html.contains(tag));
        }
        for key in ["data-logo", "data-background", "rel=\"icon\" href"] {
            assert!(html.contains(&format!("{key}=\"{}\"", endpoint(&f.public))));
        }
    }
    assert_eq!(c.get(BRAND)["resettable"], true);
    let brand = c.get(BRAND);
    assert_eq!(
        brand["parameters"]["logo"],
        json!({"default":"","overridden":true,"locked":false})
    );
    let reset = "settings/ui_brand/reset/logo";
    c.write(
        "POST",
        "settings/ui_brand/reset/hidden",
        404,
        snapshot(&brand),
    );
    c.write("POST", reset, 422, json!({"original":brand["values"]}));
    c.write("POST", reset, 204, snapshot(&brand));
    let partial = c.get(BRAND);
    assert_eq!(
        partial["values"],
        updated(&change["values"], json!({"logo":""}))
    );
    assert_eq!(partial["parameters"]["logo"]["overridden"], false);
    assert_eq!(
        refs(c, "type=image"),
        ["ui_brand.background", "website.icon"]
    );
    assert_eq!(bytes(c, &f.public), f.png);
    c.write(
        "PATCH",
        BRAND,
        204,
        updated(&snapshot(&partial), json!({"values":{"logo":image}})),
    );
    c.write("POST", reset, 409, snapshot(&brand));
    c.write(
        "PATCH",
        BRAND,
        409,
        updated(&snapshot(&brand), json!({"values":{"title":"stale"}})),
    );
    assert!(
        array(&c.get("audit?event=admin.api.settings.ui_brand.reset_parameter")["items"])
            .iter()
            .any(|r| r["status"] == 204 && r["action"] == "logo")
    );
    let reset = "settings/ui_brand/reset";
    c.write("POST", reset, 422, change.clone());
    c.write("POST", reset, 409, json!({"original":original}));
    c.write("POST", reset, 204, json!({"original":change["values"]}));
    assert_eq!(&c.get(BRAND)["values"], original);
    assert_eq!(bytes(c, &f.public), f.png);
    c.write("DELETE", &f.private, 409, json!({}));
    site
}
fn avatars(c: &Client, f: &Image, site: &Value, image: &str, wide: &[u8]) {
    let path = "me/avatar";
    c.write(
        "PUT",
        path,
        if c.host.mode.fortify { 404 } else { 204 },
        json!({"original":null,"media_id":f.id}),
    );
    assert_eq!(bytes(c, &f.public), f.png);
    c.write(
        "PATCH",
        SITE,
        204,
        json!({"original":updated(site,json!({"icon":image})),"values":{"icon":""}}),
    );
    c.deny(&f.public, 404);
    if !c.host.mode.fortify {
        let url = format!("avatars/1/{}", f.id);
        assert_eq!(dimensions(&bytes(c, &url)), (1, 1));
        let id = upload(c, wide, 201, None).unwrap();
        c.write("PUT", path, 204, json!({"original":f.id,"media_id":id}));
        c.deny(&url, 404);
        assert_eq!(dimensions(&bytes(c, &format!("avatars/1/{id}"))), (192, 64));
        c.write("PUT", path, 409, json!({"original":f.id,"media_id":null}));
        c.write("PUT", path, 204, json!({"original":id,"media_id":null}));
        c.write("DELETE", &format!("media/{id}"), 204, json!({}));
    }
    assert_eq!(library(c, "usage=unused"), 1);
    assert_eq!(library(c, "usage=used"), 0);
    c.deny(&f.public, 404);
    assert_eq!(bytes(c, &f.private), f.png);
    if !c.host.mode.browser {
        c.write("DELETE", &f.private, 204, json!({}));
    }
    assert!(
        array(&c.get("audit?event=admin.api.settings.ui_brand.reset")["items"])
            .iter()
            .any(|r| r["actor"] == "1" && r["status"] == 204)
    );
    if !c.host.mode.api {
        assert!(
            !String::from_utf8(bytes(c, "/admin"))
                .unwrap()
                .contains("研发 &lt;后台&gt;")
        );
    }
}
pub(super) fn check(c: &Client, context: &mut Value) {
    let original = c.get(BRAND)["values"].take();
    let baseline = c.get(UPLOADS)["values"].take();
    let pixel = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
    // 384 × 128 的无损 PNG，左半红、右半绿。与裁剪和拖放用例共用同一张图。
    let landscape = include_str!("landscape.base64").trim();
    let png = B64.decode(pixel).unwrap();
    let wide = B64.decode(landscape).unwrap();
    assert_eq!(dimensions(&wide), (384, 128));
    let (id, started) = policy(c, &baseline, &png);
    let region = crop(c, &baseline, &wide, &format!("media/{id}"));
    let f = links(c, id, started, &png);
    let image = format!("media:{id}");
    let admin = authorize(c, &f, &original, &region);
    let site = branding(c, &f, &original, &image);
    avatars(c, &f, &site, &image, &wide);
    *context = updated(
        context,
        json!({"imageId":id,"image":image,"landscape":landscape,"pixel":pixel,"baseline":baseline,"adminRole":admin,"uploads":endpoint(UPLOADS),"privateUrl":endpoint(&f.private),"publishedUrl":endpoint(&f.public)}),
    );
}
