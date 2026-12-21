use super::*;
use acceptance::run;
const PATH: &str = "maintenance";
const PREPARE: &str = "maintenance/prepare";
fn ticket(actor: &mut Session) -> Value {
    actor.call("POST", PREPARE, json!({"current_password":PASSWORD}), 200)
}
pub(super) fn check(site: &Site, backend: &str, store: &str, redis: Option<&str>) {
    let command = || {
        let mut cmd = site.command();
        cmd.env("APP_MAINTENANCE_DRIVER", backend)
            .env("APP_MAINTENANCE_STORE", store)
            .env("CACHE_STORE", store)
            .env("CACHE_PREFIX", format!("admin_{backend}_{store}_"))
            .env(
                "APP_STORAGE_PATH",
                site.root.join(format!("maintenance-{backend}-{store}")),
            );
        if let Some(url) = redis {
            cmd.env("REDIS_URL", url);
        }
        cmd
    };
    let proof = json!({"current_password":PASSWORD});
    {
        let first = http::Server::launch(&mut command());
        let second = http::Server::launch(&mut command());
        let mut manager = Session::login(&first, "admin");
        let mut peer = Session::login(&second, "admin");
        let admin = one(
            &site.db,
            "SELECT id FROM admin_roles WHERE name='administrator'",
        );
        assert_eq!(
            get(&mut manager, PATH),
            json!({"driver":backend,"active":false,"control":true,"operation":null})
        );
        manager.call("POST", PREPARE, json!({"current_password":"wrong"}), 422);
        let response = manager.request("POST", PREPARE, proof.clone());
        assert_eq!(response.status(), 200);
        let original = manager.accept(&response)["data"].take();
        fields(&original, &["ticket"]);
        peer.call("POST", PATH, original.clone(), 409);
        let bypass = response
            .values("set-cookie")
            .find(|s| s.starts_with("maintenance_bypass="))
            .unwrap();
        assert!(
            bypass
                .split(';')
                .any(|v| v.trim().eq_ignore_ascii_case("httponly"))
        );
        let cookie = manager.cookies.remove("maintenance_bypass").unwrap();
        let value = cookie.split_once('=').unwrap().1;
        manager.call("POST", PATH, original, 409);
        assert_eq!(get(&mut manager, PATH)["active"], false);
        let fresh = ticket(&mut manager);
        site.db.fixture_write(&format!("DELETE FROM admin_role_permissions WHERE role_id={admin} AND ability='admin.maintenance.control'"));
        assert_eq!(get(&mut manager, PATH)["control"], false);
        manager.call("POST", PATH, fresh.clone(), 403);
        site.db.fixture_write(&format!("INSERT INTO admin_role_permissions(role_id,ability) VALUES({admin},'admin.maintenance.control')"));
        manager.call("POST", PATH, fresh.clone(), 204);
        peer.call("GET", "me", Null, 503);
        manager.server = &second;
        let live = get(&mut manager, PATH);
        assert!(live["active"] == true && live["control"] == true && live.get("secret").is_none());
        manager.call("DELETE", PATH, json!({"operation":"a".repeat(40)}), 409);
        peer.call("GET", "me", Null, 503);
        manager.call("DELETE", PATH, json!({"operation":live["operation"]}), 204);
        manager.call("POST", PATH, fresh.clone(), 409);
        get(&mut peer, "me");
        let logs = get(&mut manager, "audit?event=admin.api.maintenance.down");
        let entries = &logs["items"];
        assert!(
            entries
                .as_array()
                .unwrap()
                .iter()
                .any(|row| row["status"] == 204 && row["actor"] == "1")
        );
        for secret in [PASSWORD, fresh["ticket"].as_str().unwrap(), value] {
            assert!(!entries.to_string().contains(secret));
        }
        manager.server = &first;
        let a = ticket(&mut manager);
        let b = ticket(&mut peer);
        let winner = race(
            [&manager, &peer],
            "POST",
            [PATH; 2],
            [a.clone(), b],
            204,
            &[409, 503],
        );
        let (owner, guest) = if winner == a {
            (&mut manager, &mut peer)
        } else {
            (&mut peer, &mut manager)
        };
        assert_eq!(get(owner, PATH)["active"], true);
        guest.call("GET", "me", Null, 503);
        assert!(run(command().args(["artisan", "up"]), 45).success());
        get(&mut peer, "me");
        assert_eq!(get(&mut manager, PATH)["active"], false);
    }
    if backend == "file" {
        let server = http::Server::launch(
            command()
                .env("APP_MAINTENANCE_DRIVER", "cache")
                .env("APP_MAINTENANCE_STORE", "array")
                .env("CACHE_STORE", "array"),
        );
        let mut manager = Session::login(&server, "admin");
        assert_eq!(get(&mut manager, PATH)["control"], false);
        manager.call("POST", PREPARE, proof, 409);
        assert_eq!(get(&mut manager, PATH)["active"], false);
    }
}
