//! The bounded `tools/list` retry at MCP startup.
//!
//! Some MCP servers are flaky on the very first `tools/list` after
//! `initialize`. The fork retries a bounded number of times and then gives up;
//! these cases pin both halves with an in-process server that fails on demand.
#![cfg(test)]

use super::*;
use codex_rmcp_client::InProcessTransportFactory;
use futures::FutureExt;
use futures::future::BoxFuture;
use rmcp::ErrorData as McpError;
use rmcp::RoleServer;
use rmcp::ServerHandler;
use rmcp::ServiceExt;
use rmcp::model::ListToolsResult;
use rmcp::model::PaginatedRequestParams;
use rmcp::model::ServerCapabilities;
use rmcp::model::ServerConfig;
use rmcp::service::RequestContext;
use std::io;
use std::sync::atomic::AtomicUsize;
use tokio::io::DuplexStream;

const SERVER_NAME: &str = "flaky";

/// An MCP server that fails `tools/list` a fixed number of times before it
/// answers, and counts every listing request it receives.
#[derive(Clone)]
struct FlakyToolsServer {
    tool: rmcp::model::Tool,
    failures_before_success: usize,
    list_requests: Arc<AtomicUsize>,
}

impl ServerHandler for FlakyToolsServer {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, McpError> {
        let attempt = self.list_requests.fetch_add(1, Ordering::SeqCst) + 1;
        if attempt <= self.failures_before_success {
            return Err(McpError::internal_error(
                format!("flaky tools/list on attempt {attempt}"),
                None,
            ));
        }
        Ok(ListToolsResult::with_all_items(vec![self.tool.clone()]))
    }
}

struct FlakyToolsTransportFactory {
    server: FlakyToolsServer,
}

impl InProcessTransportFactory for FlakyToolsTransportFactory {
    fn open(&self) -> BoxFuture<'static, io::Result<DuplexStream>> {
        let server = self.server.clone();
        async move {
            let (client_stream, server_stream) = tokio::io::duplex(4096);
            tokio::spawn(async move {
                server
                    .serve(server_stream)
                    .await
                    .expect("serve flaky MCP tools")
                    .waiting()
                    .await
                    .expect("flaky MCP tools server completes");
            });
            Ok(client_stream)
        }
        .boxed()
    }
}

/// Runs one startup against a server that fails `failures_before_success`
/// listings, and returns the startup outcome with the number of listings that
/// actually reached the server.
async fn startup_against_flaky_server(
    failures_before_success: usize,
) -> (Result<ManagedClient, StartupOutcomeError>, usize) {
    let home = tempfile::tempdir().expect("temporary home");
    let list_requests = Arc::new(AtomicUsize::new(0));
    let elicitation_requests = ElicitationRequestManager::new(
        Arc::new(crate::mcp::tests::test_mcp_config(
            home.path().to_path_buf(),
        )),
        /*reviewer*/ None,
        /*lifecycle*/ None,
        Default::default(),
    );
    let server = FlakyToolsServer {
        tool: rmcp::model::Tool::new(
            "flaky_lookup".to_string(),
            "A tool served once the listing stops failing".to_string(),
            Arc::new(serde_json::Map::new()),
        ),
        failures_before_success,
        list_requests: Arc::clone(&list_requests),
    };
    let client = Arc::new(
        RmcpClient::new_in_process_client(Arc::new(FlakyToolsTransportFactory { server }))
            .await
            .expect("in-process client"),
    );
    let params = StartServerTaskParams {
        server_key: McpServerKey::unscoped(SERVER_NAME),
        publish_apps: None,
        sharing_declined: None,
        server_capabilities: Arc::default(),
        is_codex_apps_mcp_server: false,
        startup_timeout: DEFAULT_STARTUP_TIMEOUT,
        tx_event: None,
        elicitation_requests,
        codex_apps_tools_cache_context: None,
        tool_catalog_cache_context: None,
        tool_catalog_fetch_ticket: None,
        client_elicitation_capability: ElicitationCapability::default(),
        client_mcp_extensions: ClientMcpExtensions::default(),
        auth_changes: None,
        catalog_item_limit: crate::pagination::MAX_CODEX_APPS_TOOL_CATALOG_ITEMS,
    };
    let outcome = start_server_task(SERVER_NAME.to_string(), client, params).await;
    (outcome, list_requests.load(Ordering::SeqCst))
}

#[tokio::test]
async fn a_flaky_tools_list_is_retried_until_it_succeeds() -> anyhow::Result<()> {
    let (outcome, list_requests) =
        startup_against_flaky_server(/*failures_before_success*/ 2).await;
    let client = outcome.expect("the third listing succeeds, so startup must succeed");
    assert_eq!(
        list_requests, 3,
        "two failures and one success must be exactly three listings"
    );
    assert_eq!(
        client
            .tool_catalog
            .read(|catalog| catalog
                .tools
                .iter()
                .map(|tool| tool.tool.name.to_string())
                .collect::<Vec<_>>())
            .await,
        ["flaky_lookup"]
    );
    client.client.shutdown().await;
    Ok(())
}

#[tokio::test]
async fn a_tools_list_that_never_recovers_stops_after_the_bounded_attempts() {
    let (outcome, list_requests) =
        startup_against_flaky_server(/*failures_before_success*/ usize::MAX).await;
    let error = match outcome {
        Ok(_) => panic!("a server that never lists its tools cannot start"),
        Err(error) => error,
    };
    assert_eq!(
        list_requests, 3,
        "the retry is bounded: no fourth listing after three failures"
    );
    let message = match error {
        StartupOutcomeError::Failed { error, .. } => error,
        other => panic!("expected a failed startup, got {other:?}"),
    };
    assert!(
        message.contains("flaky tools/list"),
        "the startup error must keep the server's failure: {message}"
    );
}
