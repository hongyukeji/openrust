use serde_json::json;

// 使用真实的模型发现路径，确保生成器看到的是模型声明，而非手写 JSON。
mod app {
    pub mod models {
        pub mod external_record {
            #[openrust::model::model(connection = "reporting")]
            pub struct ExternalRecord {
                pub id: i64,
            }
        }
        pub mod archived_record {
            #[openrust::model::model(soft_deletes = "removed_at")]
            pub struct ArchivedRecord {
                pub id: i64,
                pub removed_at: Option<String>,
            }
        }
        pub mod tenant_record {
            use openrust::database::{
                DatabaseResult,
                eloquent::{Builder, CreateBuilder, Model, ModelMetadata, ModelState, Scope},
            };

            pub struct TenantRecord(ModelState);
            struct CurrentTenant;

            impl Scope<TenantRecord> for CurrentTenant {
                fn apply(&self, builder: &mut Builder<'_, TenantRecord>) -> DatabaseResult<()> {
                    builder.r#where("tenant_id", "=", 7);
                    Ok(())
                }
            }

            impl Model for TenantRecord {
                type Key = i64;
                type Create = CreateBuilder<Self>;

                fn metadata() -> &'static ModelMetadata {
                    static META: ModelMetadata = ModelMetadata::new("tenant_records");
                    &META
                }

                fn from_state(state: ModelState) -> Self {
                    Self(state)
                }
                fn state(&self) -> &ModelState {
                    &self.0
                }
                fn state_mut(&mut self) -> &mut ModelState {
                    &mut self.0
                }
                fn global_scopes() -> &'static [(&'static str, &'static dyn Scope<Self>)] {
                    &[("tenant", &CurrentTenant)]
                }
            }

            openrust::model_fields! { TenantRecord { ID = "id"; TENANT_ID = "tenant_id"; } }
        }
    }
}

#[tokio::test]
async fn generator_rejects_models_that_require_explicit_query_boundaries() {
    let mut host = super::application();
    let app = host.root().join("app");
    std::fs::create_dir_all(&app).unwrap();
    let entry = app.join("mod.rs");
    let original = "// 已有应用入口\n";
    std::fs::write(&entry, original).unwrap();
    for (name, key, expected) in [
        ("ExternalRecord", "connection", json!("reporting")),
        ("ArchivedRecord", "deleted_at", json!("removed_at")),
        ("TenantRecord", "global_scopes", json!(["tenant"])),
    ] {
        let show = host.artisan(["model:show", name, "--json"]).await;
        show.assert_successful();
        let metadata: serde_json::Value = serde_json::from_str(show.output()).unwrap();
        assert_eq!(metadata[key], expected);
        for flags in [
            &[][..],
            &["--generate"],
            &["--global"],
            &["--generate", "--global", "--dry-run", "--json"],
        ] {
            let mut arguments = vec!["make:admin-resource", name];
            arguments.extend_from_slice(flags);
            let result = host.artisan(arguments).await;
            result.assert_exit_code(1);
            let message = format!("{}{}", result.output(), result.error_output());
            assert!(
                message.contains("Resource::scope"),
                "{name} {flags:?}: {message}"
            );
            assert!(!app.join("admin").exists());
            assert_eq!(std::fs::read_to_string(&entry).unwrap(), original);
        }
    }
}
