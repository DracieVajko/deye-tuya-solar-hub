//! MCP tools against a fake hub (random loopback port, never the live hub).

use super::*;
use std::sync::Mutex;

type Log = Arc<Mutex<Vec<String>>>;

const SECRET: &str = "sk-FAKEHUBSECRET-987654";

async fn fake_hub() -> (String, Log) {
    let log: Log = Arc::new(Mutex::new(Vec::new()));
    let seen = log.clone();
    let app = axum::Router::new().fallback(move |request: axum::extract::Request| {
        let seen = seen.clone();
        async move {
            let method = request.method().to_string();
            let path = request.uri().path().to_string();
            let body = axum::body::to_bytes(request.into_body(), 1 << 20)
                .await
                .unwrap_or_default();
            seen.lock()
                .unwrap()
                .push(format!("{method} {path} {}", String::from_utf8_lossy(&body)));
            let reply = match path.as_str() {
                "/api/v1/healthz" => json!({"ok": true}),
                "/api/v1/energy/overview" => json!({"values": {"pv_power": {"value": 1200}}}),
                "/api/v1/config" => json!({"ai": {"model": "m", "api_key": SECRET, "api_key_set": true}}),
                "/api/v1/update/check" => json!({"current_version": "1.0.0", "latest_version": "1.0.1", "update_available": true}),
                "/api/v1/update/status" => json!({"state": "running"}),
                "/api/v1/maintenance/temp" => json!({"bytes": 2048, "files": 2}),
                _ => json!({"ok": true, "path": path}),
            };
            axum::Json(reply)
        }
    });
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    (format!("http://{addr}"), log)
}

fn calls(log: &Log, prefix: &str) -> usize {
    log.lock()
        .unwrap()
        .iter()
        .filter(|l| l.starts_with(prefix))
        .count()
}

async fn call(server: &McpServer, name: &str, args: Value) -> (bool, String) {
    let reply = server
        .handle_message(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": {"name": name, "arguments": args}}))
        .await
        .unwrap();
    let result = &reply["result"];
    (
        result["isError"] == true,
        result["content"][0]["text"]
            .as_str()
            .unwrap_or("")
            .to_string(),
    )
}

fn names(server: &McpServer) -> Vec<String> {
    server
        .tools()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect()
}

#[tokio::test]
async fn e2e_initialize_list_and_read_tool() {
    let (base, _log) = fake_hub().await;
    let server = McpServer::new(&base, "");
    let init = server
        .handle_message(&json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {}}))
        .await
        .unwrap();
    assert_eq!(init["result"]["serverInfo"]["name"], "solarhub");
    let list = server
        .handle_message(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/list"}))
        .await
        .unwrap();
    let tools = list["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().all(|t| t["inputSchema"]["type"] == "object"
        && !t["description"].as_str().unwrap().is_empty()
        && t["annotations"]["readOnlyHint"].is_boolean()));
    let (error, text) = call(&server, "energy_status", json!({})).await;
    assert!(!error);
    assert!(text.contains("1200"));
    // Notifications get no reply.
    assert!(
        server
            .handle_message(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
            .await
            .is_none()
    );
}

#[tokio::test]
async fn gated_tools_are_hidden_by_default() {
    let (base, _log) = fake_hub().await;
    let server = McpServer::new(&base, "").with_control(false);
    let list = names(&server);
    for expected in [
        "capabilities",
        "get_config",
        "update_config",
        "update_check",
        "update_apply",
        "temp_files",
        "temp_clean",
    ] {
        assert!(list.contains(&expected.to_string()), "{expected}");
    }
    assert!(!list.contains(&"set_device_property".to_string()));
    assert!(!list.contains(&"service_restart".to_string()));
    let (error, text) = call(
        &server,
        "set_device_setting",
        json!({"device_id": "d", "setting": "s", "value": 1, "confirm": true}),
    )
    .await;
    assert!(error && text.contains(CONTROL_ENV));
}

#[tokio::test]
async fn capabilities_reports_disabled_tools() {
    let (base, _log) = fake_hub().await;
    let server = McpServer::new(&base, "").with_control(false);
    let (error, text) = call(&server, "capabilities", json!({})).await;
    assert!(!error);
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["hub_reachable"], true);
    assert!(text.contains(CONTROL_ENV));
    let down = McpServer::new("http://127.0.0.1:9", "");
    let (_, text) = call(&down, "capabilities", json!({})).await;
    assert!(text.contains("\"hub_reachable\": false"));
    assert!(text.contains("solarhub service start"));
}

#[tokio::test]
async fn get_config_never_returns_secrets() {
    let (base, _log) = fake_hub().await;
    let server = McpServer::new(&base, "");
    let (error, text) = call(&server, "get_config", json!({})).await;
    assert!(!error);
    assert!(!text.contains(SECRET));
    assert!(text.contains("api_key_set"));
}

#[tokio::test]
async fn update_config_dry_run_confirm_and_secret_refusal() {
    let (base, log) = fake_hub().await;
    let dir = crate::agent_cli::tests::temp_dir("mcp-audit");
    let server = McpServer::new(&base, "")
        .with_audit(Some(dir.clone()))
        .with_control(false);
    let (error, text) = call(
        &server,
        "update_config",
        json!({"section": "ai", "values": {"model": "x"}}),
    )
    .await;
    assert!(!error && text.contains("dry_run"));
    assert_eq!(calls(&log, "PUT"), 0);
    let (error, text) = call(
        &server,
        "update_config",
        json!({"section": "ai", "values": {"api_key": SECRET}, "confirm": true}),
    )
    .await;
    assert!(error && text.contains("secret"));
    assert!(!text.contains(SECRET));
    let (error, _) = call(
        &server,
        "update_config",
        json!({"section": "safety", "values": {"dry_run": false}, "confirm": true}),
    )
    .await;
    assert!(error);
    let (error, _) = call(
        &server,
        "update_config",
        json!({"section": "nope", "values": {}, "confirm": true}),
    )
    .await;
    assert!(error);
    assert_eq!(calls(&log, "PUT"), 0);
    let (error, _) = call(
        &server,
        "update_config",
        json!({"section": "pv_system", "values": {"tilt": 30}, "confirm": true}),
    )
    .await;
    assert!(!error);
    assert_eq!(calls(&log, "PUT /api/v1/config/pv"), 1);
    let audit = std::fs::read_to_string(dir.join("agent-audit.log")).unwrap();
    assert!(audit.contains("mcp:update_config"));
    assert!(!audit.contains(SECRET));
}

#[tokio::test]
async fn update_apply_and_temp_clean_need_confirm() {
    let (base, log) = fake_hub().await;
    let server = McpServer::new(&base, "");
    let (error, text) = call(&server, "update_apply", json!({})).await;
    assert!(!error && text.contains("dry_run") && text.contains("1.0.1"));
    let (_, text) = call(&server, "temp_clean", json!({"confirm": false})).await;
    assert!(text.contains("2048"));
    assert_eq!(calls(&log, "POST"), 0);
    call(&server, "update_apply", json!({"confirm": true})).await;
    call(&server, "temp_clean", json!({"confirm": true})).await;
    assert_eq!(calls(&log, "POST /api/v1/update/apply"), 1);
    assert_eq!(calls(&log, "POST /api/v1/maintenance/temp/clean"), 1);
    // Job-style progress.
    let (_, text) = call(&server, "update_status", json!({})).await;
    assert!(text.contains("running"));
}

#[tokio::test]
async fn service_tools_use_the_runner_only_when_confirmed() {
    let (base, _log) = fake_hub().await;
    let ran: Log = Arc::new(Mutex::new(Vec::new()));
    let seen = ran.clone();
    let server = McpServer::new(&base, "").with_service_runner(Arc::new(move |action: &str| {
        seen.lock().unwrap().push(action.to_string());
        Ok(format!("did {action}"))
    }));
    assert!(names(&server).contains(&"service_restart".to_string()));
    let (_, text) = call(&server, "service_status", json!({})).await;
    assert_eq!(text, "did status");
    let (_, text) = call(&server, "service_restart", json!({})).await;
    assert!(text.contains("dry_run"));
    let (error, _) = call(
        &server,
        "service_restart",
        json!({"action": "rm -rf", "confirm": true}),
    )
    .await;
    assert!(error);
    let (_, text) = call(
        &server,
        "service_restart",
        json!({"action": "start", "confirm": true}),
    )
    .await;
    assert_eq!(text, "did start");
    assert_eq!(
        *ran.lock().unwrap(),
        vec!["status".to_string(), "start".to_string()]
    );
}
