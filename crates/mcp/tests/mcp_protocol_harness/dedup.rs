use super::*;

struct Client {
    writer: tokio::io::DuplexStream,
    reader: tokio::io::Lines<BufReader<tokio::io::DuplexStream>>,
    next: usize,
}

impl Client {
    async fn request(&mut self, method: &str, params: Value) -> Value {
        self.next += 1;
        send_json_line(
            &mut self.writer,
            &json!({"jsonrpc":"2.0","id":self.next,"method":method,"params":params}),
        )
        .await;
        let resp = read_json_line(&mut self.reader).await;
        assert_eq!(resp["id"], self.next);
        assert!(resp.get("error").is_none(), "{resp}");
        resp["result"].clone()
    }
    async fn call(&mut self, name: &str, args: Value) -> Value {
        let result = self
            .request("tools/call", json!({"name":name,"arguments":args}))
            .await;
        serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap()
    }
}

#[tokio::test]
async fn daily_dedup_protocol_over_stdio() {
    let service = setup_service().await;
    let server = OzonSelectionMcpServer::new(Arc::new(DirectToolExecutor::new(service.clone())));
    let (writer, srv_read) = tokio::io::duplex(64 * 1024);
    let (srv_write, reader) = tokio::io::duplex(64 * 1024);
    let handle = tokio::spawn(async move {
        let _ = serve_stdio_compat(server, srv_read, srv_write).await;
    });
    let mut c = Client {
        writer,
        reader: BufReader::new(reader).lines(),
        next: 0,
    };
    c.request("initialize",json!({"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"dedup","version":"1.0"}})).await;
    let tools = c.request("tools/list", json!({})).await;
    for (name, field) in [
        ("get_run_context", "candidates"),
        ("get_run_context", "attempt_id"),
        ("save_recommendations", "batch_id"),
        ("save_recommendations", "attempt_id"),
        ("report_run_status", "attempt_id"),
    ] {
        let schema = &tools["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|t| t["name"] == name)
            .unwrap()["inputSchema"];
        assert!(schema["properties"][field].is_object(), "{name}.{field}");
        assert!(!schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s == field));
    }
    let legacy = c.call("get_run_context", json!({"purpose":"daily"})).await;
    assert!(legacy.get("dedup_version").is_none());
    let start = json!({"purpose":"daily","candidates":[]});
    let a = c.call("get_run_context", start.clone()).await;
    assert_eq!(a["dedup_version"], 1);
    assert_eq!(a["daily_plan"]["remaining"], 30);
    let item = json!({"product_key":"ozon:123","sku":"123","category_id":"pet-products","title_ru":"title",
        "sales_30d":500,"tier":"main","scores":{"demand":3,"trend":3,"comp":5,"proof":3,"after":3,"window":3,"ship":3},"total_score":3.4});
    let preview = json!({"purpose":"daily","candidates":[item],"attempt_id":a["attempt_id"]});
    let checked = c.call("get_run_context", preview.clone()).await;
    assert_eq!(checked["item_results"][0]["eligible"], true);
    let mut req = json!({"attempt_id":a["attempt_id"],"batch_id":"one","run_date":a["run_date"],"requested":30,
        "skill_version":"2.4","items":[item]});
    let saved = c.call("save_recommendations", req.clone()).await;
    assert_eq!(saved["added_count"], 1, "{saved}");
    assert_eq!(saved["item_results"][0]["action"], "added");
    assert_eq!(saved["daily_plan"]["remaining"], 29);
    assert_eq!(c.call("save_recommendations", req.clone()).await, saved);
    let refreshed = c.call("get_run_context", preview).await;
    assert_eq!(refreshed["item_results"][0]["reason"], "already_selected");
    let b = c.call("get_run_context", start).await;
    req["attempt_id"] = b["attempt_id"].clone();
    let updated = c.call("save_recommendations", req).await;
    assert_eq!(updated["updated_count"], 1);
    assert_eq!(updated["added_count"], 0);
    let late = c
        .call(
            "report_run_status",
            json!({"run_type":"daily","run_date":a["run_date"],
        "attempt_id":a["attempt_id"],"status":"failed"}),
        )
        .await;
    assert_eq!(late["error"]["code"], "CONFLICT");
    let report = service.list_rec_runs(1).await.unwrap().remove(0);
    assert_eq!(
        (report.actual_count, report.status.as_str()),
        (1, "partial")
    );
    drop(c);
    handle.await.unwrap();
}

#[tokio::test]
async fn direct_dispatch_rejects_invalid_previews_without_writes() {
    let svc = setup_service().await;
    for args in [
        json!({"purpose":"research","candidates":[]}),
        json!({"purpose":"daily","candidates":{}}),
        json!({"purpose":"daily","candidates":[{"product_key":"ozon:3","sku":"3"}]}),
        json!({"purpose":"daily","attempt_id":22,"candidates":[]}),
    ] {
        let response = dispatch_tool(&svc, "get_run_context", args, CALLER).await;
        assert!(response["error"].is_object(), "{response}");
    }
    assert!(svc.list_rec_runs(10).await.unwrap().is_empty());
}
