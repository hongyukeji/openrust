mod urls {

    // DOC unsubscribe
    pub fn register(
        router: &mut openrust::routing::Router,
    ) -> Result<(), openrust::routing::RoutingError> {
        router.get("/unsubscribe", unsubscribe).name("unsubscribe");
        router.get("/link", async || {
            let url = openrust::support::facades::Url::signed_route(
                "unsubscribe",
                &[openrust::routing::RouteParameter::named(
                    "email",
                    "signed@example.test",
                )],
                None,
                openrust::routing::SignatureMode::Absolute,
            )
            .expect("生成签名链接");
            openrust::http::Response::json(openrust::http::StatusCode::OK, url)
        });
        Ok(())
    }
}
mod validation {

    // DOC store

    mod messages {

        // DOC store_with_messages
    }
    mod unknown_fields {

        // DOC store_strict
    }
    mod callbacks {

        // DOC store_callback
    }
    mod implicit {

        // DOC store_implicit
    }
    mod translated {

        // DOC localized_failure

        pub(super) fn store(
            request: &mut openrust::http::Request,
        ) -> openrust::http::HttpFuture<
            '_,
            Result<openrust::http::Response, openrust::http::HttpError>,
        > {
            Box::pin(async move {
                let rule = openrust::validation::Rule::custom(
                    |context: &openrust::validation::RuleContext<'_>,
                     _: &str,
                     _: Option<&serde_json::Value>| {
                        Ok(vec![localized_failure(context)])
                    },
                );
                let rules = openrust::validation::RuleSet::new().field("title", [rule])?;
                let data = request.validate(rules).await?;
                openrust::http::Response::json(openrust::http::StatusCode::OK, data.into_value())
            })
        }
    }

    mod choices {

        // DOC store_choice
    }
    mod foreach {

        // DOC store_each
    }
    mod safe {

        // DOC store_safe
    }
    mod enums {

        // DOC store_status
    }
    mod fluent {

        // DOC store_policy
    }
    mod aware {

        // DOC store_aware
    }
    mod factories {

        // DOC store_factories
    }
    mod positions {

        // DOC store_photos
    }
    mod email {

        // DOC store_email
    }
    pub fn register(
        router: &mut openrust::routing::Router,
    ) -> Result<(), openrust::routing::RoutingError> {
        router.get("/email-test-dns", async || {
            email::configure_email_tests().expect("启用测试 DNS");
            openrust::http::Response::json(openrust::http::StatusCode::OK, true)
        });
        router.post("/email-posts", email::store_email);
        router.post("/native-email-posts", email::store_native_email);
        router.post("/custom-email-posts", email::store_custom_email);
        router.post("/photo-posts", positions::store_photos);
        router.post("/factory-posts", factories::store_factories);
        router.post("/posts", store);
        router.post("/aware-posts", aware::store_aware);
        router.post("/policy-posts", fluent::store_policy);
        router.post("/typed-posts", fluent::store_typed);
        router.post("/condition-posts", fluent::store_condition);
        router.post("/status-posts", enums::store_status);
        router.post("/zone-posts", enums::store_zone);
        router.post("/safe-posts", safe::store_safe);
        router.post("/custom-posts", messages::store_with_messages);
        router.post("/strict-posts", unknown_fields::store_strict);
        router.post("/callback-posts", callbacks::store_callback);
        router.post("/implicit-posts", implicit::store_implicit);
        router.post("/translated-posts", translated::store);
        router.post("/choice-posts", choices::store_choice);
        router.post("/contact-posts", choices::store_contact);
        router.post("/each-posts", foreach::store_each);
        router.post("/bulk-posts", foreach::store_bulk);
        router.post("/nested-posts", foreach::store_nested);
        Ok(())
    }
}
pub fn register(
    _: &openrust::foundation::Application,
) -> Result<openrust::routing::Router, openrust::routing::RoutingError> {
    let mut router = openrust::routing::Router::new();
    urls::register(&mut router)?;
    validation::register(&mut router)?;
    Ok(router)
}
