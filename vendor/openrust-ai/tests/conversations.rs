use std::sync::Arc;

use futures_util::StreamExt;
use openrust::{
    database::{Db, Value, migrations::MigrationEntry},
    filesystem::{Storage, Visibility},
    foundation::configuration::Routing,
    http::{HttpError, HttpFuture, Response, StatusCode},
    json_schema::{JsonSchemaTypeFactory, types::ObjectType},
    pagination::Cursor,
    support::facades::{Config, Route},
    testing::TestApp,
};
use openrust_ai::{
    Agent, AgentResponse, Ai, AiError, AiResult, Attachment, ConversationMessageStatus,
    ConversationPage, ConversationParticipant, ConversationStore, DocumentAttachment,
    HasStructuredOutput, Message, PromptOptions, RemembersConversations, StoredMessage,
    StreamEventData, Usage,
};
use serde_json::json;

#[path = "../database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs"]
mod migration;

static MIGRATIONS: &[MigrationEntry] = &[MigrationEntry::new(
    "database/migrations/2026_01_11_000001_create_agent_conversation_tables.rs",
    &migration::Definition,
)];

struct ReadOnlyConversation {
    owner: ConversationParticipant,
}

impl ConversationStore for ReadOnlyConversation {
    fn conversation_belongs_to<'a>(
        &'a self,
        conversation: &'a str,
        participant: &'a ConversationParticipant,
    ) -> HttpFuture<'a, AiResult<bool>> {
        Box::pin(async move { Ok(conversation == "notice" && participant == &self.owner) })
    }

    fn latest_conversation_id<'a>(
        &'a self,
        participant: &'a ConversationParticipant,
        _agent: &'a str,
    ) -> HttpFuture<'a, AiResult<Option<String>>> {
        Box::pin(async move { Ok((participant == &self.owner).then(|| "notice".into())) })
    }

    fn get_latest_conversation_messages<'a>(
        &'a self,
        conversation: &'a str,
        participant: &'a ConversationParticipant,
        _limit: u64,
    ) -> HttpFuture<'a, AiResult<Option<Vec<Message>>>> {
        Box::pin(async move {
            Ok(self
                .conversation_belongs_to(conversation, participant)
                .await?
                .then(|| vec![Message::assistant("九点开放")]))
        })
    }

    fn paginate_conversation_messages<'a>(
        &'a self,
        conversation: &'a str,
        participant: &'a ConversationParticipant,
        per_page: u64,
        cursor: Option<&'a Cursor>,
    ) -> HttpFuture<'a, AiResult<Option<ConversationPage>>> {
        Box::pin(async move {
            assert_eq!(per_page, 1);
            assert!(cursor.is_none());
            let Some(messages) = self
                .get_latest_conversation_messages(conversation, participant, 1)
                .await?
            else {
                return Ok(None);
            };
            Ok(Some(ConversationPage {
                messages: messages
                    .into_iter()
                    .map(|message| StoredMessage {
                        id: "notice-1".into(),
                        agent: "support".into(),
                        message,
                        status: ConversationMessageStatus::Completed,
                        usage: json!({}),
                        meta: json!({}),
                        steps: json!([]),
                        created_at: 1,
                    })
                    .collect(),
                next_cursor: None,
                previous_cursor: None,
            }))
        })
    }

    fn store_turn<'a>(
        &'a self,
        _conversation: &'a str,
        _participant: &'a ConversationParticipant,
        _agent: &'a str,
        _existing: bool,
        _prompt: &'a str,
        _response: &'a AgentResponse,
    ) -> HttpFuture<'a, AiResult<bool>> {
        Box::pin(async { Err(AiError::ConversationStorageUnavailable) })
    }
}

#[tokio::test]
async fn http_consumer_can_replace_conversation_store()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| {
        builder
            .with_providers(openrust_ai::package_providers())
            .with_config(|_, _| {
                Ok([("app".into(), json!({"locale":"en","fallback_locale":"en"}))].into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/notice-history", || async {
                    let owner = ConversationParticipant::new("customer", 1);
                    let other = ConversationParticipant::new("customer", 2);
                    Ai::set_conversation_store(Arc::new(ReadOnlyConversation {
                        owner: owner.clone(),
                    }))
                    .unwrap();
                    let store = Ai::conversation_store().unwrap();
                    let id = store
                        .latest_conversation_id(&owner, "support")
                        .await
                        .unwrap()
                        .unwrap();
                    let page = store
                        .paginate_conversation_messages(&id, &owner, 1, None)
                        .await
                        .unwrap()
                        .unwrap();
                    assert!(
                        store
                            .paginate_conversation_messages(&id, &other, 1, None)
                            .await
                            .unwrap()
                            .is_none()
                    );
                    Response::json(StatusCode::OK, json!(page))
                })?;
                Ok(())
            }))
    })?;
    let response = app.get("/notice-history").await?;
    response.assert_ok();
    let page: serde_json::Value = response.try_json()?;
    assert_eq!(page["messages"][0]["id"], "notice-1");
    assert_eq!(page["messages"][0]["message"]["content"], "九点开放");
    assert_eq!(page["messages"][0]["status"], "completed");
    Ok(())
}

async fn assert_mcp_approval() -> &'static str {
    use openrust_ai::{
        ApprovalResponse, Decision, Decisions, McpServerTool, McpTool, Tool, ToolCall,
    };
    use rmcp::{
        RoleClient,
        model::{CallToolResult, ContentBlock},
        service::serve_directly,
    };
    use std::sync::Arc;
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

    struct McpAgent(Arc<dyn Tool>);

    impl Agent for McpAgent {
        fn instructions(&self) -> &str {
            "查询目录"
        }

        fn tools(&self) -> Vec<Arc<dyn Tool>> {
            vec![self.0.clone()]
        }
    }

    impl RemembersConversations for McpAgent {}

    let (transport, server) = tokio::io::duplex(4096);
    let client = serve_directly::<RoleClient, _, _, _, _>((), transport, None);
    let definition: rmcp::model::Tool = serde_json::from_value(json!({
        "name":"lookup", "inputSchema":{"type":"object"}
    }))
    .unwrap();
    let remote = McpTool::new(client.peer().clone(), definition.clone())
        .unwrap()
        .require_approval(Some("审核远程查询".into()));
    let local = McpServerTool::new(definition, |request| async move {
        assert_eq!(request.name, "lookup");
        assert_eq!(request.arguments.unwrap()["key"], "demo");
        Ok(CallToolResult::success(vec![ContentBlock::text("查到了")]))
    })
    .unwrap();
    let fake = McpAgent::fake_with(|prompt| {
        if let Some(result) = prompt
            .steps
            .iter()
            .flat_map(|step| &step.tool_results)
            .next()
        {
            assert_eq!(result.id, "mcp-call");
            assert_eq!(result.text(), "查到了");
            return Ok("完成".into());
        }
        Ok(ToolCall {
            id: "mcp-call".into(),
            name: prompt.text.clone(),
            arguments: json!({"key":"demo"}).as_object().unwrap().clone(),
            result_id: None,
        }
        .into())
    })
    .unwrap();
    let owner = ConversationParticipant::new("Customer", "McpApproval");
    let local = local.require_approval(Some("审核本地查询".into()));
    let mut server = BufReader::new(server);
    for (tool, name, reason) in [
        (
            Arc::new(remote) as Arc<dyn Tool>,
            "mcp_tools_lookup",
            "审核远程查询",
        ),
        (Arc::new(local) as Arc<dyn Tool>, "lookup", "审核本地查询"),
    ] {
        let agent = McpAgent(tool);
        let request = Box::pin(
            agent
                .for_participant(owner.clone())
                .prompt_with_approvals(name, PromptOptions::default()),
        )
        .await
        .unwrap();
        let ApprovalResponse::Pending(pending) = request.response else {
            panic!("工具应暂停等待审批");
        };
        assert_eq!(pending.approvals[0].id, "mcp-call");
        assert_eq!(pending.approvals[0].tool, name);
        assert_eq!(pending.approvals[0].reason.as_deref(), Some(reason));
        if name == "mcp_tools_lookup" {
            let mut line = String::new();
            assert!(
                tokio::time::timeout(
                    std::time::Duration::from_millis(20),
                    server.read_line(&mut line),
                )
                .await
                .is_err()
            );
            let peer = tokio::spawn(async move {
                server.read_line(&mut line).await.unwrap();
                let request: serde_json::Value = serde_json::from_str(&line).unwrap();
                assert_eq!(request["method"], "tools/call");
                assert_eq!(request["params"]["name"], "lookup");
                assert_eq!(request["params"]["arguments"], json!({"key":"demo"}));
                let response = json!({"jsonrpc":"2.0","id":request["id"],"result":{
                    "content":[{"type":"text","text":"查到了"}]
                }});
                server
                    .write_all(format!("{response}\n").as_bytes())
                    .await
                    .unwrap();
                server
            });
            let resume = || agent.r#continue(&request.conversation_id, owner.clone());
            let decisions = Decisions::new([("mcp-call", Decision::approve())]).unwrap();
            let resumed = Box::pin(resume().resume_approval(&pending.id, decisions.clone()))
                .await
                .unwrap();
            assert!(
                matches!(resumed.response, ApprovalResponse::Completed(result) if result.text == "完成")
            );
            assert!(matches!(
                Box::pin(resume().resume_approval(&pending.id, decisions)).await,
                Err(AiError::ApprovalConsumed)
            ));
            server = peer.await.unwrap();
            let mut duplicate = String::new();
            assert!(
                tokio::time::timeout(
                    std::time::Duration::from_millis(20),
                    server.read_line(&mut duplicate),
                )
                .await
                .is_err()
            );
        }
    }
    let definition = serde_json::from_value(json!({
        "name":"lookup", "inputSchema":{"type":"object"}
    }))
    .unwrap();
    let local = McpServerTool::new(definition, |_| async {
        Ok(CallToolResult::success(vec![ContentBlock::text("查到了")]))
    })
    .unwrap()
    .with_approval(|_| panic!("已清除的动态审批不得执行"))
    .without_approval();
    let response = Box::pin(
        McpAgent(Arc::new(local))
            .for_participant(owner)
            .prompt_with_approvals("lookup", PromptOptions::default()),
    )
    .await
    .unwrap();
    assert!(
        matches!(response.response, ApprovalResponse::Completed(result) if result.text == "完成")
    );
    fake.assert_prompted_times(3);
    client.cancel().await.unwrap();
    "verified"
}

async fn assert_similarity_search_approval() -> &'static str {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use openrust_ai::{ApprovalResponse, Decision, Decisions, SimilaritySearch, Tool, ToolCall};

    struct SearchAgent(Arc<SimilaritySearch>);

    impl Agent for SearchAgent {
        fn instructions(&self) -> &str {
            "检索文档"
        }

        fn tools(&self) -> Vec<Arc<dyn Tool>> {
            vec![self.0.clone()]
        }
    }

    impl RemembersConversations for SearchAgent {}

    let executions = Arc::new(AtomicUsize::new(0));
    let observed = executions.clone();
    let search = SimilaritySearch::using(move |query| {
        observed.fetch_add(1, Ordering::Relaxed);
        Box::pin(async move { Ok(vec![json!({"title":query})]) })
    })
    .require_approval(Some("审核检索".into()));
    let agent = SearchAgent(Arc::new(search));
    let fake = SearchAgent::fake_with(|prompt| {
        if let Some(result) = prompt
            .steps
            .iter()
            .flat_map(|step| &step.tool_results)
            .next()
        {
            assert_eq!(result.id, "search-call");
            let (_, json) = result.text().split_once("\n\n").unwrap();
            assert_eq!(
                serde_json::from_str::<serde_json::Value>(json).unwrap(),
                serde_json::json!([{"title":"policy"}])
            );
            return Ok("检索完成".into());
        }
        Ok(ToolCall {
            id: "search-call".into(),
            name: "SimilaritySearch".into(),
            arguments: json!({"query":"policy"}).as_object().unwrap().clone(),
            result_id: None,
        }
        .into())
    })
    .unwrap();
    let owner = ConversationParticipant::new("Customer", "SearchApproval");
    let first = Box::pin(
        agent
            .for_participant(owner.clone())
            .prompt_with_approvals("检索", PromptOptions::default()),
    )
    .await
    .unwrap();
    let ApprovalResponse::Pending(pending) = first.response else {
        panic!("检索应暂停等待审批");
    };
    assert_eq!(pending.approvals.len(), 1);
    assert_eq!(pending.approvals[0].id, "search-call");
    assert_eq!(pending.approvals[0].reason.as_deref(), Some("审核检索"));
    assert_eq!(executions.load(Ordering::Relaxed), 0);

    let resumed_agent = SearchAgent(agent.0.clone());
    let resume = || resumed_agent.r#continue(&first.conversation_id, owner.clone());
    let decision = Decisions::new([("search-call", Decision::approve())]).unwrap();
    let resumed = Box::pin(resume().resume_approval(&pending.id, decision.clone()))
        .await
        .unwrap();
    let ApprovalResponse::Completed(response) = resumed.response else {
        panic!("审批后应完成检索");
    };
    assert_eq!(response.text, "检索完成");
    let duplicate = Box::pin(resume().resume_approval(&pending.id, decision)).await;
    assert!(matches!(duplicate, Err(AiError::ApprovalConsumed)));
    assert_eq!(executions.load(Ordering::Relaxed), 1);
    fake.assert_prompted_times(1);
    "verified"
}

async fn assert_child_agent_approval() -> &'static str {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use openrust_ai::{AgentTool, ApprovalResponse, Decision, Decisions, Tool, ToolCall};

    struct Child;
    impl Agent for Child {
        fn instructions(&self) -> &str {
            "执行委托"
        }
    }

    struct ParentAgent(Arc<AgentTool<Child>>);

    impl Agent for ParentAgent {
        fn instructions(&self) -> &str {
            "委托文档"
        }

        fn tools(&self) -> Vec<Arc<dyn Tool>> {
            vec![self.0.clone()]
        }
    }

    impl RemembersConversations for ParentAgent {}

    let executions = Arc::new(AtomicUsize::new(0));
    let observed = executions.clone();
    let child = Child::fake_with(move |prompt| {
        observed.fetch_add(1, Ordering::Relaxed);
        assert_eq!(prompt.text, "检查");
        Ok("子任务完成".into())
    })
    .unwrap();
    let tool = AgentTool::new(Child).require_approval(Some("审核委托".into()));
    let agent = ParentAgent(Arc::new(tool));
    let fake = ParentAgent::fake_with(|prompt| {
        if let Some(result) = prompt
            .steps
            .iter()
            .flat_map(|step| &step.tool_results)
            .next()
        {
            assert_eq!(result.id, "child-call");
            assert_eq!(result.text(), "子任务完成");
            return Ok("委托完成".into());
        }
        Ok(ToolCall {
            id: "child-call".into(),
            name: "Child".into(),
            arguments: json!({"task":"检查"}).as_object().unwrap().clone(),
            result_id: None,
        }
        .into())
    })
    .unwrap();
    let owner = ConversationParticipant::new("Customer", "ChildApproval");
    let first = Box::pin(
        agent
            .for_participant(owner.clone())
            .prompt_with_approvals("委托", PromptOptions::default()),
    )
    .await
    .unwrap();
    assert!(first.response.has_pending_approvals());
    let ApprovalResponse::Pending(pending) = first.response else {
        panic!("委托应暂停等待审批");
    };
    assert_eq!(pending.approvals.len(), 1);
    assert_eq!(pending.approvals[0].id, "child-call");
    assert_eq!(pending.approvals[0].reason.as_deref(), Some("审核委托"));
    assert_eq!(executions.load(Ordering::Relaxed), 0);

    let resumed_agent = ParentAgent(agent.0.clone());
    let resume = || resumed_agent.r#continue(&first.conversation_id, owner.clone());
    let decision = Decisions::new([("child-call", Decision::approve())]).unwrap();
    let resumed = Box::pin(resume().resume_approval(&pending.id, decision.clone()))
        .await
        .unwrap();
    assert!(!resumed.response.has_pending_approvals());
    let ApprovalResponse::Completed(response) = resumed.response else {
        panic!("审批后应完成委托");
    };
    assert_eq!(response.text, "委托完成");
    let duplicate = Box::pin(resume().resume_approval(&pending.id, decision)).await;
    assert!(matches!(duplicate, Err(AiError::ApprovalConsumed)));
    assert_eq!(executions.load(Ordering::Relaxed), 1);
    fake.assert_prompted_times(1);
    child.assert_prompted_times(1);

    let streamed = Box::pin(
        agent
            .for_participant(owner.clone())
            .stream_with_approvals("委托", PromptOptions::default()),
    )
    .await
    .unwrap();
    let completed_batch = Arc::new(std::sync::OnceLock::new());
    let observed_batch = completed_batch.clone();
    let mut events = streamed
        .response
        .then(move |result| {
            assert!(result.has_pending_approvals());
            let pending = result.pending_approvals.as_ref().unwrap();
            assert_eq!(pending.approvals[0].id, "child-call");
            observed_batch.set(pending.id.clone()).unwrap();
        })
        .into_stream();
    let mut batch = None;
    while let Some(event) = events.next().await {
        match event.unwrap().data {
            StreamEventData::ToolApprovalRequest {
                approval_id,
                approvals,
                ..
            } => {
                assert_eq!(approvals.len(), 1);
                assert_eq!(approvals[0].id, "child-call");
                assert_eq!(approvals[0].reason.as_deref(), Some("审核委托"));
                assert!(batch.replace(approval_id).is_none());
            }
            StreamEventData::ToolResult { .. } => panic!("审批前不应返回委托结果"),
            _ => {}
        }
    }
    assert_eq!(executions.load(Ordering::Relaxed), 1);

    let id = batch.unwrap();
    assert_eq!(completed_batch.get(), Some(&id));
    let resume = || resumed_agent.r#continue(&streamed.conversation_id, owner.clone());
    let decision = Decisions::new([("child-call", Decision::approve())]).unwrap();
    let resumed = Box::pin(resume().resume_approval_stream(&id, decision.clone()))
        .await
        .unwrap();
    let mut events = resumed.response.into_stream();
    let mut result_count = 0;
    let mut text = String::new();
    while let Some(event) = events.next().await {
        match event.unwrap().data {
            StreamEventData::ToolResult { result } => {
                assert_eq!(result.id, "child-call");
                assert_eq!(result.text(), "子任务完成");
                result_count += 1;
            }
            StreamEventData::TextDelta { delta, .. } => {
                assert_eq!(result_count, 1);
                text.push_str(&delta);
            }
            StreamEventData::ToolApprovalRequest { .. } => panic!("成功恢复后不应再次请求审批"),
            _ => {}
        }
    }
    assert_eq!(result_count, 1);
    assert_eq!(text, "委托完成");
    assert!(matches!(
        Box::pin(resume().resume_approval_stream(&id, decision)).await,
        Err(AiError::ApprovalConsumed)
    ));
    assert_eq!(executions.load(Ordering::Relaxed), 2);

    let unguarded = AgentTool::new(Child)
        .require_approval(Some("审核委托".into()))
        .without_approval();
    let unguarded = ParentAgent(Arc::new(unguarded));
    let immediate = Box::pin(
        unguarded
            .for_participant(owner)
            .prompt_with_approvals("委托", PromptOptions::default()),
    )
    .await
    .unwrap();
    let ApprovalResponse::Completed(response) = immediate.response else {
        panic!("清除审批要求后应直接完成委托");
    };
    assert_eq!(response.text, "委托完成");
    assert_eq!(executions.load(Ordering::Relaxed), 3);
    fake.assert_prompted_times(3);
    child.assert_prompted_times(3);
    "verified"
}

async fn assert_fake_approvals() -> &'static str {
    use openrust::http::HttpFuture;
    use openrust_ai::{
        AgentMiddleware, Approval, ApprovalResponse, Decision, Decisions, FakeTextResult, NextStep,
        NextStreamStep, PendingStep, StepResponse, StepResult, Tool, ToolCall, ToolRequest,
    };
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    struct Approver {
        registered: Arc<Review>,
        selected: Arc<Review>,
        max_tokens: u32,
    }
    impl Agent for Approver {
        fn instructions(&self) -> &str {
            "处理审批"
        }
        fn tools(&self) -> Vec<Arc<dyn Tool>> {
            vec![self.registered.clone()]
        }
        fn middleware(&self) -> Vec<Arc<dyn AgentMiddleware>> {
            vec![Arc::new(SelectReview(self.selected.clone()))]
        }
        fn max_steps(&self) -> Option<usize> {
            Some(4)
        }
        fn generation_options(&self) -> openrust_ai::TextGenerationOptions {
            openrust_ai::TextGenerationOptions {
                max_tokens: Some(self.max_tokens),
                ..Default::default()
            }
        }
    }
    impl RemembersConversations for Approver {}

    struct SelectReview(Arc<Review>);
    impl AgentMiddleware for SelectReview {
        fn handle<'a, 'step: 'a>(
            &'a self,
            step: PendingStep<'step>,
            next: NextStep<'a, 'step>,
        ) -> HttpFuture<'a, openrust_ai::AiResult<StepResponse>> {
            Box::pin(async move { next.run(step.with_tools(vec![self.0.clone()])?).await })
        }

        fn handle_stream<'a, 'step: 'a>(
            &'a self,
            step: PendingStep<'step>,
            next: NextStreamStep<'a, 'step>,
        ) -> HttpFuture<'a, openrust_ai::AiResult<StepResult>> {
            Box::pin(async move { next.run(step.with_tools(vec![self.0.clone()])?).await })
        }
    }

    #[derive(Default)]
    struct Review(AtomicUsize);
    impl Tool for Review {
        fn name(&self) -> &str {
            "review"
        }
        fn description(&self) -> &str {
            "审核输入"
        }
        fn schema(&self, schema: JsonSchemaTypeFactory) -> ObjectType {
            schema.object([("value", schema.string().required(true).into())])
        }
        fn should_request_approval(&self, _: &ToolRequest<'_>) -> Option<Approval> {
            Some(Approval::new(None))
        }
        fn handle<'a>(
            &'a self,
            request: ToolRequest<'a>,
        ) -> openrust::http::HttpFuture<'a, openrust_ai::AiResult<String>> {
            Box::pin(async move {
                self.0.fetch_add(1, Ordering::Relaxed);
                Ok(request.get("value").unwrap().as_str().unwrap().to_owned())
            })
        }
    }
    let fake = Approver::fake_with(|prompt| {
        assert_eq!(prompt.text, "review");
        assert_eq!(prompt.options.max_tokens, Some(32));
        let results: Vec<_> = prompt
            .steps
            .iter()
            .flat_map(|step| &step.tool_results)
            .collect();
        let next = match results.as_slice() {
            [] => "approve",
            [approved] => {
                assert_eq!(approved.text(), "original");
                "edit"
            }
            [_, edited] => {
                assert_eq!(edited.text(), "changed");
                "reject"
            }
            [_, _, rejected] => {
                assert!(rejected.denied);
                assert_eq!(rejected.text(), "declined");
                return Ok(FakeTextResult::from("complete"));
            }
            _ => panic!("意外的审批结果"),
        };
        Ok(ToolCall {
            id: next.into(),
            name: "review".into(),
            result_id: None,
            arguments: json!({"value":"original"}).as_object().unwrap().clone(),
        }
        .into())
    })
    .unwrap();
    let owner = ConversationParticipant::new("Customer", "ApprovalFake");
    let registered = Arc::new(Review::default());
    let approver = Approver {
        registered: registered.clone(),
        selected: registered.clone(),
        max_tokens: 32,
    };
    let resumed_agent = Approver {
        registered: registered.clone(),
        selected: registered.clone(),
        max_tokens: 64,
    };
    let first = Box::pin(
        approver
            .for_participant(owner.clone())
            .prompt_with_approvals("review", PromptOptions::default()),
    )
    .await
    .unwrap();
    let ApprovalResponse::Pending(mut pending) = first.response else {
        panic!("应暂停等待审批")
    };
    let resume = || resumed_agent.r#continue(&first.conversation_id, owner.clone());
    for (call, decision) in [
        ("approve", Decision::approve()),
        (
            "edit",
            Decision::edit(json!({"value":"changed"}).as_object().unwrap().clone()),
        ),
        ("reject", Decision::reject(Some("declined".into()))),
    ] {
        let id = pending.id.clone();
        assert_eq!(pending.approvals[0].id, call);
        let decision = Decisions::new([(call, decision)]).unwrap();
        let response = Box::pin(resume().resume_approval(&id, decision.clone()))
            .await
            .unwrap();
        let duplicate = Box::pin(resume().resume_approval(&id, decision)).await;
        match response.response {
            ApprovalResponse::Pending(next) => {
                assert_eq!(next.id, id);
                assert!(matches!(duplicate, Err(AiError::InvalidApprovalDecisions)));
                pending = next;
            }
            ApprovalResponse::Completed(response) => {
                assert!(matches!(duplicate, Err(AiError::ApprovalConsumed)));
                assert_eq!(call, "reject");
                assert_eq!(response.text, "complete");
                fake.assert_prompted_times(1);
                break;
            }
        }
    }
    Box::pin(assert_streamed_fake_approval(
        &approver,
        &resumed_agent,
        owner.clone(),
        &fake,
    ))
    .await;
    let executions = registered.0.load(Ordering::Relaxed);
    assert_eq!(executions, 3);
    Approver::fake_with(|_| {
        Ok(ToolCall {
            id: "unrestorable".into(),
            name: "review".into(),
            result_id: None,
            arguments: json!({"value":"original"}).as_object().unwrap().clone(),
        }
        .into())
    })
    .unwrap();
    let replacement = Arc::new(Review::default());
    let approver = Approver {
        registered: registered.clone(),
        selected: replacement.clone(),
        max_tokens: 32,
    };
    let invalid = Box::pin(
        approver
            .for_participant(owner.clone())
            .prompt_with_approvals("review", PromptOptions::default()),
    )
    .await;
    assert!(
        matches!(invalid, Err(AiError::ApprovalNotResumable { pending }) if pending[0].id == "unrestorable")
    );
    let streamed = Box::pin(
        approver
            .for_participant(owner)
            .stream_with_approvals("review", PromptOptions::default()),
    )
    .await
    .unwrap();
    let mut events = streamed.response.into_stream();
    let mut rejected = false;
    while let Some(event) = events.next().await {
        match event {
            Err(AiError::ApprovalNotResumable { pending }) => {
                assert_eq!(pending[0].id, "unrestorable");
                rejected = true;
            }
            Ok(event) => assert!(!matches!(
                event.data,
                StreamEventData::ToolApprovalRequest { .. }
            )),
            Err(error) => panic!("意外的流式审批错误：{error}"),
        }
    }
    assert!(rejected);
    assert_eq!(replacement.0.load(Ordering::Relaxed), 0);
    assert_eq!(registered.0.load(Ordering::Relaxed), executions);
    "verified"
}

async fn assert_streamed_fake_approval<A: RemembersConversations>(
    agent: &A,
    resumed_agent: &A,
    owner: ConversationParticipant,
    fake: &openrust_ai::FakeTextGateway,
) {
    use openrust_ai::{Decision, Decisions};
    let streamed = Box::pin(
        agent
            .for_participant(owner.clone())
            .stream_with_approvals("review", PromptOptions::default()),
    )
    .await
    .unwrap();
    let mut events = streamed.response.into_stream();
    let mut batch = None;
    while let Some(event) = events.next().await {
        if let StreamEventData::ToolApprovalRequest {
            approval_id,
            approvals,
            ..
        } = event.unwrap().data
        {
            assert_eq!(approvals[0].id, "approve");
            batch = Some(approval_id);
        }
    }
    let id = batch.unwrap();
    let resume = || resumed_agent.r#continue(&streamed.conversation_id, owner.clone());
    let resumed = Box::pin(resume().resume_approval_stream(
        &id,
        Decisions::new([("approve", Decision::approve())]).unwrap(),
    ))
    .await
    .unwrap();
    let mut events = resumed.response.into_stream();
    let mut markers = Vec::new();
    while let Some(event) = events.next().await {
        match event.unwrap().data {
            StreamEventData::ToolResult { result } => {
                assert_eq!(result.text(), "original");
                markers.push("result");
            }
            StreamEventData::ToolApprovalRequest {
                approval_id,
                approvals,
                ..
            } => {
                assert_eq!(approval_id, id);
                assert_eq!(approvals[0].id, "edit");
                markers.push("pending");
            }
            _ => {}
        }
    }
    assert_eq!(markers, ["result", "pending"]);
    fake.assert_prompted_times(2);
    let replacement = A::fake(["unexpected provider call".to_owned()]).unwrap();
    let edit = Decisions::new([("edit", Decision::approve())]).unwrap();
    assert!(matches!(
        Box::pin(resume().resume_approval_stream(&id, edit)).await,
        Err(AiError::ApprovalNotFound)
    ));
    replacement.assert_prompted_times(0);
}

struct Support;

impl Agent for Support {
    fn instructions(&self) -> &str {
        "Support the customer."
    }
}

impl RemembersConversations for Support {}

async fn assert_conversation_titles() -> &'static str {
    use openrust::support::Str;
    use openrust_ai::{ConversationTitleAgent, FakeTextResult, TextModelTier};

    assert!(matches!(
        ConversationTitleAgent.model_tier(),
        TextModelTier::Cheapest
    ));
    Config::set("ai.conversations.generate_title", json!(true)).unwrap();
    Support::fake(["ready"; 4].map(str::to_owned)).unwrap();
    let fake = ConversationTitleAgent::fake_with(|prompt| {
        if prompt.text.starts_with("失败") {
            return Err(AiError::FakeExhausted);
        }
        Ok(FakeTextResult::from("工单进度"))
    })
    .unwrap();
    let owner = ConversationParticipant::new("Customer", "TitleFixture");
    let table = Config::get("ai.conversations.tables.conversations")
        .unwrap()
        .unwrap()
        .as_str()
        .unwrap()
        .to_owned();
    let connection = Db::connection(Some("agent_store")).unwrap();
    let stored_title = |id: String| {
        let query = connection.table(&table).r#where("id", "=", id);
        async move {
            let row = query.first_row().await.unwrap().unwrap();
            let Some(Value::Text(title)) = row.get("title") else {
                panic!("会话标题未写入");
            };
            title.clone()
        }
    };
    let prompt = format!("首条 {}", "内容".repeat(300));
    let first = Support
        .for_participant(owner.clone())
        .prompt(&prompt)
        .await
        .unwrap();
    let id = first.conversation_id;
    assert_eq!(stored_title(id.clone()).await, "工单进度");
    let continuation = Support
        .r#continue(&id, owner.clone())
        .prompt("续接")
        .await
        .unwrap();
    assert_eq!(continuation.conversation_id, id);
    assert_eq!(stored_title(id).await, "工单进度");
    fake.assert_prompted_times(1);
    fake.assert_prompted(|call| call.text == Str::limit(&prompt, 500, "...", false));

    let failing = format!("失败 {}", "内容".repeat(80));
    let failed_title = Support
        .for_participant(owner.clone())
        .prompt(&failing)
        .await
        .unwrap();
    assert_eq!(
        stored_title(failed_title.conversation_id).await,
        Str::limit(&failing, 100, "...", true)
    );
    fake.assert_prompted_times(2);

    Config::set("ai.conversations.generate_title", json!(false)).unwrap();
    let preview = Support
        .for_participant(owner)
        .prompt(&prompt)
        .await
        .unwrap();
    assert_eq!(
        stored_title(preview.conversation_id).await,
        Str::limit(&prompt, 50, "...", true)
    );
    fake.assert_prompted_times(2);
    "verified"
}

impl HasStructuredOutput for Support {
    fn schema(&self, schema: JsonSchemaTypeFactory) -> ObjectType {
        schema.object([("answer", schema.string().required(true).into())])
    }
}

struct ReportAgent(Vec<Attachment>);

impl Agent for ReportAgent {
    fn instructions(&self) -> &str {
        "Read the report."
    }

    fn attachments(&self) -> &[Attachment] {
        &self.0
    }
}

impl RemembersConversations for ReportAgent {}

async fn assert_individual_conversation_writes() -> Result<Response, HttpError> {
    let store = Ai::conversation_store().unwrap();
    let owner = ConversationParticipant::new("Customer", "SplitAccount");
    let other = ConversationParticipant::new("Customer", "splitaccount");
    let agent = std::any::type_name::<Support>();
    let id = store
        .store_conversation(&owner, "Split title", None)
        .await
        .unwrap();
    assert_eq!(id.len(), 36);
    assert_eq!(
        store.latest_conversation_id(&owner, agent).await.unwrap(),
        None
    );
    assert!(
        store
            .store_conversation(&other, "Duplicate", Some(&id))
            .await
            .is_err()
    );

    let attachment = DocumentAttachment::from_bytes("report.pdf", b"%PDF-1.4".as_slice()).unwrap();
    let message = Message::user_with_attachments("Read the report", [attachment]);
    assert_eq!(
        store.store_user_message(&id, &other, agent, &message).await,
        Err(AiError::ConversationNotFound)
    );
    let user_id = store
        .store_user_message(&id, &owner, agent, &message)
        .await
        .unwrap();
    let response = AgentResponse::new(
        "Partial",
        Usage::new(Some(11), Some(4)),
        "fixture",
        "fixture-model",
    );
    assert_eq!(
        store
            .store_assistant_message(&id, &other, agent, &response, None)
            .await,
        Err(AiError::ConversationNotFound)
    );
    let failed_id = store
        .store_assistant_message(&id, &owner, agent, &response, Some(&AiError::Timeout))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        store
            .latest_conversation_id(&owner, agent)
            .await
            .unwrap()
            .as_deref(),
        Some(id.as_str())
    );
    let page = store
        .paginate_conversation_messages(&id, &owner, 5, None)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(page.messages.len(), 2);
    assert_eq!(page.messages[0].id, failed_id);
    assert_eq!(page.messages[0].status, ConversationMessageStatus::Failed);
    assert_eq!(
        page.messages[0].usage,
        json!({"prompt_tokens":11,"completion_tokens":4})
    );
    assert_eq!(page.messages[0].meta["error"], AiError::Timeout.to_string());
    assert_eq!(page.messages[1].id, user_id);
    assert_eq!(page.messages[1].message, message);
    Ok(Response::empty(StatusCode::OK))
}

#[test]
fn conversation_history_is_owned_and_paginates_newest_first()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_conversation_history("AI_CONVERSATIONS_CONNECTION=agent_store\n")
}

#[test]
fn conversation_history_uses_configured_tables()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    run_conversation_history(concat!(
        "AI_CONVERSATIONS_CONNECTION=agent_store\n",
        "AI_CONVERSATIONS_TABLE=support_threads\n",
        "AI_CONVERSATION_MESSAGES_TABLE=support_messages\n",
        "AI_CONVERSATION_ATTACHMENTS_DISK=ai_private\n",
    ))
}

fn run_conversation_history(
    env: &'static str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Windows 调试构建的审批恢复夹具需要更大的测试线程栈。
    std::thread::Builder::new()
        .stack_size(8 * 1024 * 1024)
        .spawn(move || {
            tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()?
                .block_on(assert_conversation_history(env))
        })?
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

async fn assert_conversation_history(
    env: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut app = TestApp::create(|builder| {
        builder
            .with_migrations(MIGRATIONS)
            .with_providers(openrust_ai::package_providers())
            .with_config(|base, _| {
                Ok([
                    (
                        "app".into(),
                        json!({"locale":"en","fallback_locale":"en"}),
                    ),
                    (
                        "filesystems".into(),
                        json!({"default":"public","disks":{
                            "local":{"driver":"local","root":base.join("private"),"throw":true},
                            "ai_private":{"driver":"local","root":base.join("ai-files"),"throw":true},
                        }}),
                    ),
                    (
                        "database".into(),
                        json!({
                            "default":"sqlite",
                            "connections":{
                                "sqlite":{"driver":"sqlite","database":":memory:"},
                                "agent_store":{"driver":"sqlite","database":":memory:"},
                            },
                            "migrations":{"table":"migrations"},
                        }),
                    ),
                ]
                .into())
            })
            .with_route_files(Routing::default().web(|| {
                Route::get("/approval-fake", assert_fake_approvals)?;
                Route::get("/mcp-approval", assert_mcp_approval)?;
                Route::get("/child-agent-approval", assert_child_agent_approval)?;
                Route::get("/similarity-search-approval", assert_similarity_search_approval)?;
                Route::get("/conversation-titles", assert_conversation_titles)?;
                Route::get("/conversation-writes", assert_individual_conversation_writes)?;
                Route::get("/conversation", || async {
                    Config::set("ai.conversations.max_messages", json!(2)).unwrap();
                    let fake = Support::fake(["one", "two", "three"].map(str::to_owned)).unwrap();
                    let owner = ConversationParticipant::new("Customer", "Account-A");
                    let other = ConversationParticipant::new("Customer", "account-a");
                    let first = Support
                        .for_participant(owner.clone())
                        .prompt("first")
                        .await
                        .unwrap();
                    let id = first.conversation_id;
                    let third_party = Support.r#continue(&id, other.clone()).prompt("read").await;
                    assert!(matches!(third_party, Err(AiError::ConversationNotFound)));
                    let second = Support
                        .r#continue(&id, owner.clone())
                        .prompt("second")
                        .await
                        .unwrap();
                    assert_eq!(second.response.text, "two");
                    let third = Support
                        .continue_last_conversation(owner.clone())
                        .prompt("third")
                        .await
                        .unwrap();
                    assert_eq!(third.conversation_id, id);
                    let calls = fake.recorded();
                    assert_eq!(calls.len(), 3);
                    assert_eq!(
                        calls[1].messages,
                        [Message::user("first"), Message::assistant("one")]
                    );
                    assert_eq!(
                        calls[2].messages,
                        [Message::user("second"), Message::assistant("two")]
                    );

                    let store = Ai::conversation_store().unwrap();
                    let page = store
                        .paginate_conversation_messages(&id, &owner, 2, None)
                        .await
                        .unwrap()
                        .unwrap();
                    assert_eq!(page.messages[0].message, Message::assistant("three"));
                    assert_eq!(page.messages[1].message, Message::user("third"));
                    let cursor =
                        Cursor::from_encoded(page.next_cursor.as_deref().unwrap()).unwrap();
                    let page = store
                        .paginate_conversation_messages(&id, &owner, 2, Some(&cursor))
                        .await
                        .unwrap()
                        .unwrap();
                    assert_eq!(page.messages[0].message, Message::assistant("two"));
                    assert!(
                        store
                            .paginate_conversation_messages(&id, &other, 2, None)
                            .await
                            .unwrap()
                            .is_none()
                    );
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Route::get("/conversation-files", || async {
                    let attachment =
                        DocumentAttachment::from_bytes("report.pdf", b"%PDF-1.4".as_slice())
                            .unwrap()
                            .into();
                    let fake = ReportAgent::fake(["first".into(), "second".into()]).unwrap();
                    let owner = ConversationParticipant::new("Customer", "FileAccount");
                    let first = ReportAgent(vec![attachment])
                        .for_participant(owner.clone())
                        .prompt("")
                        .await
                        .unwrap();
                    ReportAgent(Vec::new())
                        .r#continue(&first.conversation_id, owner.clone())
                        .prompt("Follow up")
                        .await
                        .unwrap();
                    let calls = fake.recorded();
                    assert_eq!(calls[1].messages[0].attachments, calls[0].attachments);
                    let store = Ai::conversation_store().unwrap();
                    let page = store
                        .paginate_conversation_messages(&first.conversation_id, &owner, 10, None)
                        .await
                        .unwrap()
                        .unwrap();
                    let source = &page.messages[3].message;
                    assert_eq!(source.attachments, calls[0].attachments);
                    assert_eq!(json!(source), json!({"role":"user","content":""}));
                    let messages = Config::get("ai.conversations.tables.messages")
                        .unwrap()
                        .unwrap()
                        .as_str()
                        .unwrap()
                        .to_owned();
                    let row = Db::connection(Some("agent_store"))
                        .unwrap()
                        .table(&messages)
                        .r#where("id", "=", page.messages[3].id.as_str())
                        .first_row()
                        .await
                        .unwrap()
                        .unwrap();
                    let Some(Value::Text(attachments)) = row.get("attachments") else {
                        panic!("attachments metadata missing");
                    };
                    let references: serde_json::Value = serde_json::from_str(attachments).unwrap();
                    let reference = &references[0];
                    assert!(reference.get("base64").is_none());
                    let selected = Config::get("ai.conversations.attachments.disk")
                        .unwrap().unwrap();
                    assert_eq!(reference["disk"], selected);
                    assert_eq!(reference["name"], "report.pdf");
                    let path = reference["path"].as_str().unwrap();
                    let disk = Storage::disk(selected.as_str()).unwrap();
                    assert_eq!(disk.get(path).await.unwrap().unwrap(), b"%PDF-1.4");
                    assert_eq!(
                        disk.get_visibility(path).await.unwrap(),
                        Visibility::Private
                    );
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Route::get("/conversation-stream", || async {
                    let fake = Support::fake(
                        [
                            r#"{"answer":"one"}"#,
                            r#"{"answer":"two"}"#,
                            "aborted",
                            "invalid",
                        ]
                        .map(str::to_owned),
                    )
                    .unwrap();
                    let owner = ConversationParticipant::new("Customer", "StreamAccount");
                    let prompt = Support
                        .for_participant(owner.clone())
                        .prompt_structured("first")
                        .await
                        .unwrap();
                    assert_eq!(prompt.response.structured["answer"], "one");
                    let id = prompt.conversation_id;
                    let response = Support
                        .r#continue(&id, owner.clone())
                        .stream_structured("second", PromptOptions::default())
                        .await
                        .unwrap();
                    assert_eq!(response.conversation_id, id);
                    let mut events = response.response.into_stream();
                    let store = Ai::conversation_store().unwrap();
                    let mut ended = false;
                    while let Some(event) = events.next().await {
                        let event = event.unwrap();
                        let history = store
                            .get_latest_conversation_messages(&id, &owner, 10)
                            .await
                            .unwrap()
                            .unwrap();
                        if matches!(event.data, StreamEventData::StreamEnd { .. }) {
                            assert_eq!(history[3], Message::assistant(r#"{"answer":"two"}"#));
                            ended = true;
                        } else {
                            assert_eq!(history.len(), 2);
                        }
                    }
                    assert!(ended);
                    let response = Support
                        .for_participant(owner.clone())
                        .stream("aborted")
                        .await
                        .unwrap();
                    let mut events = response.response.into_stream();
                    assert!(events.next().await.unwrap().is_ok());
                    drop(events);
                    assert!(
                        !store
                            .conversation_belongs_to(&response.conversation_id, &owner)
                            .await
                            .unwrap()
                    );
                    assert!(matches!(
                        Support
                            .r#continue(&id, owner.clone())
                            .prompt_structured("invalid")
                            .await,
                        Err(AiError::InvalidStructuredResponse)
                    ));
                    assert_eq!(
                        store
                            .get_latest_conversation_messages(&id, &owner, 10)
                            .await
                            .unwrap()
                            .unwrap()
                            .len(),
                        4
                    );
                    let recorded = fake.recorded();
                    assert_eq!(recorded[1].messages.len(), 2);
                    assert!(recorded[0].schema.is_some() && recorded[1].schema.is_some());
                    Ok::<_, HttpError>(Response::empty(StatusCode::OK))
                })?;
                Ok(())
            }))
    })?;
    std::fs::write(app.root().join(".env.testing"), env)?;
    app.artisan(["migrate", "--force"])
        .await
        .assert_successful();
    assert_eq!(app.get("/conversation").await?.status(), StatusCode::OK);
    app.get("/approval-fake").await?.assert_ok();
    app.get("/mcp-approval").await?.assert_ok();
    app.get("/child-agent-approval").await?.assert_ok();
    app.get("/similarity-search-approval").await?.assert_ok();
    assert_eq!(
        app.get("/conversation-writes").await?.status(),
        StatusCode::OK
    );
    assert_eq!(
        app.get("/conversation-files").await?.status(),
        StatusCode::OK
    );
    assert_eq!(
        app.get("/conversation-stream").await?.status(),
        StatusCode::OK
    );
    app.get("/conversation-titles").await?.assert_ok();
    app.artisan(["migrate:rollback", "--force"])
        .await
        .assert_successful();
    Ok(())
}
