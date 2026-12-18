//! One short-lived, loopback-only receiver per authorization. Dropping wait()
//! closes the listener and aborts all incomplete requests (including preconnects).
use std::collections::HashMap;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinSet;
use tokio::time::timeout;

#[derive(Debug, Clone, Copy, thiserror::Error, PartialEq, Eq)]
pub enum CallbackError {
    #[error("无法接收本机授权，请重试。")]
    Unavailable,
    #[error("浏览器授权已超时，请重试。")]
    Timeout,
    #[error("未完成浏览器授权，请重试。")]
    Denied,
}

pub struct Callback {
    listener: TcpListener,
    host: String,
    path: &'static str,
}

impl Callback {
    pub async fn bind(path: &'static str) -> Result<Self, CallbackError> {
        let listener = TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
            .await
            .map_err(|_| CallbackError::Unavailable)?;
        let host = listener
            .local_addr()
            .map_err(|_| CallbackError::Unavailable)?
            .to_string();
        Ok(Self {
            listener,
            host,
            path,
        })
    }

    pub fn redirect_uri(&self) -> String {
        format!("http://{}{}", self.host, self.path)
    }

    pub async fn wait(self, state: &str) -> Result<String, CallbackError> {
        timeout(Duration::from_secs(300), self.receive(state))
            .await
            .map_err(|_| CallbackError::Timeout)?
    }

    async fn receive(self, state: &str) -> Result<String, CallbackError> {
        let mut requests = JoinSet::new();
        loop {
            tokio::select! {
                next = self.listener.accept(), if requests.len() < 8 => {
                    let (mut socket,_) = next.map_err(|_|CallbackError::Unavailable)?;
                    let (host, path, expected) = (self.host.clone(), self.path, state.to_owned());
                    requests.spawn(async move {
                        let reply = timeout(Duration::from_secs(3), parse(&mut socket,&host,path,&expected)).await.ok().flatten();
                        if reply.is_none() {
                            respond(&mut socket, "400 Bad Request", "链接无效，请返回工具箱重试。").await;
                        }
                        (socket,reply)
                    });
                }
                done = requests.join_next(), if !requests.is_empty() => {
                    if let Some(Ok((mut socket,Some(reply)))) = done {
                        drop(self.listener);
                        requests.abort_all();
                        let message = if reply.is_ok() {
                            "已收到授权，请返回工具箱继续。"
                        } else {
                            "未完成授权，请返回工具箱重试。"
                        };
                        respond(&mut socket, "200 OK",message).await;
                        return reply;
                    }
                }
            }
        }
    }
}

async fn parse(
    socket: &mut TcpStream,
    host: &str,
    path: &str,
    state: &str,
) -> Option<Result<String, CallbackError>> {
    let mut buf = vec![0; 16384];
    let mut used = 0;
    loop {
        let n = socket.read(&mut buf[used..]).await.ok()?;
        if n == 0 {
            return None;
        }
        used += n;
        let mut headers = [httparse::EMPTY_HEADER; 64];
        let mut request = httparse::Request::new(&mut headers);
        if request.parse(&buf[..used]).ok()?.is_partial() {
            continue;
        }
        let mut hosts = request
            .headers
            .iter()
            .filter(|h| h.name.eq_ignore_ascii_case("Host"));
        if request.method? != "GET"
            || hosts.next()?.value != host.as_bytes()
            || hosts.next().is_some()
        {
            return None;
        }
        let (target, query) = request.path?.split_once('?')?;
        if target != path {
            return None;
        }
        let mut params = HashMap::new();
        for (key, value) in url::form_urlencoded::parse(query.as_bytes()) {
            if params.insert(key, value).is_some() {
                return None;
            }
        }
        if params.get("state")? != state {
            return None;
        }
        return match (params.get("code"), params.get("error")) {
            (Some(code), None) if !code.is_empty() => Some(Ok(code.to_string())),
            (None, Some(_)) => Some(Err(CallbackError::Denied)),
            _ => None,
        };
    }
}

async fn respond(socket: &mut TcpStream, status: &str, message: &str) {
    let body = format!(
        r#"<!doctype html><html lang="zh-CN"><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Ozon 选品工具箱</title><style>
body{{font:16px system-ui;margin:0;display:grid;place-items:center;min-height:100vh;color:#1a3444;background:#f5f9fa}}
main{{text-align:center;padding:32px}}h1{{font-size:24px;letter-spacing:-.5px}}
i{{display:inline-block;border-radius:50%;width:36px;height:36px;border:10px solid #076f93;border-right-color:#20b59e;transform:rotate(-40deg)}}
@media(prefers-color-scheme:dark){{body{{background:#102330;color:#ecf5f7}}i{{border-color:#61cee3;border-right-color:#2cc2a9}}}}
</style><main><i></i><h1>Ozon 选品工具箱</h1><p>{message}</p></main></html>"#
    );
    let response = format!("HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; frame-ancestors 'none'\r\nConnection: close\r\n\r\n{body}",body.len());
    let _ = timeout(
        Duration::from_secs(1),
        socket.write_all(response.as_bytes()),
    )
    .await;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rejects_unrelated_requests_duplicate_state_and_replay() {
        let callback = Callback::bind("/oidc/callback").await.unwrap();
        let host = callback.host.clone();
        let task = tokio::spawn(callback.wait("match"));
        let _preconnect = TcpStream::connect(&host).await.unwrap();
        for (method, target, authority, status) in [
            ("GET", "/favicon.ico", &host, 400),
            ("POST", "/oidc/callback?state=match&code=c", &host, 400),
            (
                "GET",
                "/oidc/callback?state=match&code=c",
                &"localhost".to_string(),
                400,
            ),
            (
                "GET",
                "/oidc/callback?state=match&code=c&error=e",
                &host,
                400,
            ),
            (
                "GET",
                "/oidc/callback?state=match&state=match&code=c",
                &host,
                400,
            ),
            ("GET", "/oidc/callback?state=bad&code=c", &host, 400),
            ("GET", "/oidc/callback?state=match&code=a%2Bb", &host, 200),
        ] {
            let mut socket = TcpStream::connect(&host).await.unwrap();
            let request = format!("{method} {target} HTTP/1.1\r\nHost: {authority}\r\n\r\n");
            socket.write_all(request.as_bytes()).await.unwrap();
            let mut reply = String::new();
            socket.read_to_string(&mut reply).await.unwrap();
            assert!(reply.starts_with(&format!("HTTP/1.1 {status}")));
            assert!(!reply.contains("state="));
        }
        assert_eq!(task.await.unwrap().unwrap(), "a+b");
        assert!(TcpStream::connect(&host).await.is_err());
    }
}
