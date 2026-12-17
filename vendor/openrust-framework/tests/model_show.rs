use openrust::testing::TestApp;
use serde_json::{Value, json};

mod app {
    pub mod models {
        pub mod admin {
            pub mod author {
                use openrust::model::{HasMany, model};

                #[model(table = "authors")]
                struct Author {
                    id: i64,
                    #[has_many(foreign_key = "author_id")]
                    books: HasMany<Book>,
                }

                #[model(table = "books")]
                struct Book {
                    id: i64,
                    author_id: i64,
                }
            }
        }

        pub mod person {
            use openrust::database::eloquent::{
                CreateBuilder, Model, ModelMetadata, ModelState, model_fields,
            };

            struct Person(ModelState);
            model_fields! { Person { ID = "id"; NAME = "display_name"; } }

            impl Model for Person {
                type Key = i64;
                type Create = CreateBuilder<Self>;
                fn metadata() -> &'static ModelMetadata {
                    static META: ModelMetadata = ModelMetadata::new("people").connection("offline");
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
            }
        }
    }
}

#[tokio::test]
async fn inspect_models_without_resolving_connections() {
    let mut app = TestApp::create(|builder| builder).unwrap();
    let author = app.artisan(["model:show", "Admin/Author", "--json"]).await;
    author.assert_successful();
    let author: Value = serde_json::from_str(&author.stdout).unwrap();
    assert_eq!(author["relations"], json!(["books"]));
    assert_eq!(author["columns"], json!(["id"]));
    let person = app.artisan(["model:show", "Person", "--json"]).await;
    person.assert_successful();
    let person: Value = serde_json::from_str(&person.stdout).unwrap();
    assert_eq!(person["connection"], "offline");
    assert_eq!(person["columns"], json!(["id", "display_name"]));
}
