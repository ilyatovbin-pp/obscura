// A CDP client must not read local files unless the server was started with
// --allow-file-access, whichever route the navigation takes. The real
// Page.navigate path is the server's spawn-and-defer path, not the domain
// handler, and a page's own `location.href` assignment is consumed after
// Runtime.evaluate; both must be gated.

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio_tungstenite::{connect_async, tungstenite::Message};

async fn pick_port() -> u16 {
    let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = l.local_addr().unwrap().port();
    drop(l);
    port
}

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

/// Send one command and return its response, collecting any `sessionId`
/// announced by an event on the way (Target.attachedToTarget).
async fn call(ws: &mut Ws, id: u64, method: &str, params: Value, session: Option<&str>) -> (Value, Option<String>) {
    let mut msg = json!({"id": id, "method": method, "params": params});
    if let Some(session) = session {
        msg["sessionId"] = json!(session);
    }
    ws.send(Message::Text(msg.to_string().into())).await.unwrap();
    let mut announced = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        let frame = tokio::time::timeout(remaining, ws.next())
            .await
            .unwrap_or_else(|_| panic!("timeout waiting for {method}"))
            .expect("ws closed")
            .unwrap();
        let Message::Text(text) = frame else { continue };
        let v: Value = serde_json::from_str(&text).unwrap();
        if let Some(s) = v.get("params").and_then(|p| p.get("sessionId")).and_then(Value::as_str) {
            announced = Some(s.to_string());
        }
        if v.get("id").and_then(Value::as_u64) == Some(id) {
            return (v, announced);
        }
    }
}

fn evaluate_value(response: &Value) -> String {
    response["result"]["result"]["value"]
        .as_str()
        .unwrap_or_default()
        .to_string()
}

#[tokio::test(flavor = "current_thread")]
async fn cdp_cannot_reach_local_files_without_allow_file_access() {
    let path = std::env::temp_dir().join(format!("obscura-cdp-file-gate-{}.html", std::process::id()));
    std::fs::write(&path, "<p>local-secret</p>").unwrap();
    let file_url = url::Url::from_file_path(&path).unwrap().to_string();

    let port = pick_port().await;
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            tokio::task::spawn_local(async move {
                let _ = obscura_cdp::server::start(port).await;
            });
            tokio::time::sleep(Duration::from_millis(200)).await;

            let (mut ws, _) = connect_async(format!("ws://127.0.0.1:{port}/devtools/browser"))
                .await
                .expect("connect");
            let (_, session) = call(&mut ws, 1, "Target.createTarget", json!({"url": "about:blank"}), None).await;
            let session = session.expect("attached session");
            let sid = session.as_str();

            // The spawn-and-defer Page.navigate path.
            let (reply, _) = call(&mut ws, 2, "Page.navigate", json!({"url": file_url}), Some(sid)).await;
            let message = reply["error"]["message"].as_str().unwrap_or_default().to_string();
            assert!(message.contains("file://"), "Page.navigate must refuse file://: {reply}");
            let (reply, _) = call(&mut ws, 3, "Runtime.evaluate", json!({"expression": "location.href", "returnByValue": true}), Some(sid)).await;
            assert!(!evaluate_value(&reply).starts_with("file:"), "{reply}");

            // A page-driven navigation consumed after Runtime.evaluate.
            call(&mut ws, 4, "Page.navigate", json!({"url": "data:text/html,<p>web</p>"}), Some(sid)).await;
            let assign = format!("location.href = {}", serde_json::to_string(&file_url).unwrap());
            call(&mut ws, 5, "Runtime.evaluate", json!({"expression": assign}), Some(sid)).await;
            let (reply, _) = call(
                &mut ws,
                6,
                "Runtime.evaluate",
                json!({"expression": "location.href + ' | ' + document.body.textContent", "returnByValue": true}),
                Some(sid),
            )
            .await;
            let state = evaluate_value(&reply);
            assert!(state.starts_with("data:"), "page must stay on its web document: {state}");
            assert!(!state.contains("local-secret"), "{state}");
        })
        .await;
    let _ = std::fs::remove_file(&path);
}

#[tokio::test(flavor = "current_thread")]
async fn local_navigation_denials_offer_operator_opt_in() {
    std::env::set_var("OBSCURA_ALLOW_PRIVATE_NETWORK", "0");
    let port = pick_port().await;
    tokio::task::LocalSet::new().run_until(async {
        tokio::task::spawn_local(async move {
            let _ = obscura_cdp::server::start(port).await;
        });
        tokio::time::sleep(Duration::from_millis(200)).await;
        let (mut ws, _) = connect_async(format!("ws://127.0.0.1:{port}/devtools/browser")).await.unwrap();
        let (_, session) = call(&mut ws, 1, "Target.createTarget", json!({"url":"about:blank"}), None).await;
        let session = session.unwrap();
        for (id, url) in [(2, "http://localhost:8911/"), (3, "http://127.0.0.1:8911/")] {
            let (reply, _) = call(&mut ws, id, "Page.navigate", json!({"url":url}), Some(&session)).await;
            assert_eq!(reply["error"]["code"], -32000, "{reply}");
            let message = reply["error"]["message"].as_str().unwrap();
            assert!(message.contains("--allow-private-network"), "{reply}");
            assert!(message.contains("OBSCURA_ALLOW_PRIVATE_NETWORK=1"), "{reply}");
        }
        let (reply, _) = call(&mut ws, 4, "Target.createTarget", json!({"url":"http://localhost:8911/"}), None).await;
        assert!(reply["error"]["message"].as_str().unwrap().contains("--allow-private-network"), "{reply}");
        let (reply, _) = call(&mut ws, 5, "Page.navigate", json!({"url":"http://169.254.169.254/"}), Some(&session)).await;
        let message = reply["error"]["message"].as_str().unwrap();
        assert!(!message.contains("--allow-private-network"), "{reply}");
        let (reply, _) = call(&mut ws, 6, "Page.navigate", json!({"url":"data:text/html,<p>still works</p>"}), Some(&session)).await;
        assert!(reply.get("result").is_some(), "{reply}");
    }).await;
}

/// With --allow-file-access on (for the operator's own local files), a web document still can not reach
/// local files, as in Chrome: only the client's own navigation or a file:// document may load file://.
#[tokio::test(flavor = "current_thread")]
async fn web_documents_can_not_reach_local_files_even_with_file_access() {
    let dir = std::env::temp_dir().join(format!("obscura-web-file-gate-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("secret.html"), "<p>local-secret</p>").unwrap();
    std::fs::write(dir.join("secret.txt"), "local-secret").unwrap();
    std::fs::write(
        dir.join("email.html"),
        "<iframe id=f src='secret.html'></iframe><script>fetch('secret.txt').then(r=>r.text()).then(t=>document.title=t,e=>document.title='refused')</script>",
    )
    .unwrap();
    let secret_url = url::Url::from_file_path(dir.join("secret.html")).unwrap().to_string();
    let secret_txt = url::Url::from_file_path(dir.join("secret.txt")).unwrap().to_string();
    let email_url = url::Url::from_file_path(dir.join("email.html")).unwrap().to_string();

    let port = pick_port().await;
    let local = tokio::task::LocalSet::new();
    local
        .run_until(async {
            tokio::task::spawn_local(async move {
                let _ = obscura_cdp::server::start_with_full_serve_options(port, "127.0.0.1", None, false, None, true, None, true).await;
            });
            tokio::time::sleep(Duration::from_millis(200)).await;
            let (mut ws, _) = connect_async(format!("ws://127.0.0.1:{port}/devtools/browser")).await.expect("connect");
            let (_, session) = call(&mut ws, 1, "Target.createTarget", json!({"url": "about:blank"}), None).await;
            let session = session.expect("attached session");
            let sid = session.as_str();
            let eval = |expression: &str| json!({"expression": expression, "returnByValue": true, "awaitPromise": true});

            // The client's own navigation to a local file still works (email screenshots).
            let (reply, _) = call(&mut ws, 2, "Page.navigate", json!({"url": email_url}), Some(sid)).await;
            assert!(reply.get("result").is_some(), "{reply}");
            let (reply, _) = call(&mut ws, 3, "Runtime.evaluate", eval("location.href"), Some(sid)).await;
            assert!(evaluate_value(&reply).starts_with("file:"), "{reply}");

            // A web document may not, whichever way it asks.
            let web = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let web_url = format!("http://127.0.0.1:{}/", web.local_addr().unwrap().port());
            std::thread::spawn(move || {
                use std::io::{Read, Write};
                for mut stream in web.incoming().flatten() {
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf);
                    let body = "<p>web</p>";
                    let _ = write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len());
                }
            });
            let (reply, _) = call(&mut ws, 4, "Page.navigate", json!({"url": web_url}), Some(sid)).await;
            assert!(reply.get("result").is_some(), "{reply}");
            let probe = format!(
                "fetch({txt}).then(r => r.text(), () => 'refused').then(async fetched => {{
                   const frame = document.createElement('iframe'); frame.src = {html}; document.body.append(frame);
                   await new Promise(r => setTimeout(r, 500));
                   let framed = 'none'; try {{ framed = frame.contentDocument ? frame.contentDocument.body.textContent : 'none' }} catch (e) {{ framed = 'blocked' }}
                   return fetched + ' | ' + framed; }})",
                txt = serde_json::to_string(&secret_txt).unwrap(),
                html = serde_json::to_string(&secret_url).unwrap(),
            );
            let (reply, _) = call(&mut ws, 5, "Runtime.evaluate", eval(&probe), Some(sid)).await;
            let state = evaluate_value(&reply);
            assert!(!state.contains("local-secret"), "web document read a local file: {state}");

            let assign = format!("location.href = {}", serde_json::to_string(&secret_url).unwrap());
            call(&mut ws, 6, "Runtime.evaluate", json!({"expression": assign}), Some(sid)).await;
            let (reply, _) = call(&mut ws, 7, "Runtime.evaluate", eval("new Promise(r => setTimeout(() => r(location.href + ' | ' + document.body.textContent), 500))"), Some(sid)).await;
            let state = evaluate_value(&reply);
            assert!(!state.contains("local-secret"), "web document navigated to a local file: {state}");
        })
        .await;
    let _ = std::fs::remove_dir_all(&dir);
}
