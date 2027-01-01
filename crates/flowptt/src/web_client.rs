use std::{io, sync::Arc, thread};

use futures::{SinkExt, TryStreamExt, channel::mpsc, channel::oneshot, future::BoxFuture};
use gpui::http_client::{
    AsyncBody, HttpClient, Request, RequestTimeout, Response, Url, http::HeaderValue,
};
use tokio::runtime::{Builder, Handle};

const PIECES_READ_AHEAD: usize = 4;

pub struct WebClient {
    client: reqwest::Client,
    runtime: Handle,
}

impl WebClient {
    pub fn start() -> Result<Arc<Self>, Box<dyn std::error::Error>> {
        let runtime = Builder::new_current_thread().enable_all().build()?;
        let handle = runtime.handle().clone();
        let client = reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .https_only(true)
            .referer(false)
            .build()?;
        thread::Builder::new()
            .name("web-client".to_owned())
            .spawn(move || runtime.block_on(std::future::pending::<()>()))?;
        Ok(Arc::new(Self {
            client,
            runtime: handle,
        }))
    }
}

impl HttpClient for WebClient {
    fn user_agent(&self) -> Option<&HeaderValue> {
        None
    }

    fn proxy(&self) -> Option<&Url> {
        None
    }

    fn send(
        &self,
        request: Request<AsyncBody>,
    ) -> BoxFuture<'static, gpui::Result<Response<AsyncBody>>> {
        let (head, _) = request.into_parts();
        let mut asked = self
            .client
            .request(head.method, head.uri.to_string())
            .headers(head.headers);
        if let Some(RequestTimeout(timeout)) = head.extensions.get() {
            asked = asked.timeout(*timeout);
        }
        let (answer, answered) = oneshot::channel();
        self.runtime.spawn(async move {
            let mut response = match asked.send().await {
                Ok(response) => response,
                Err(error) => {
                    let _ = answer.send(Err(without_the_address(error).into()));
                    return;
                }
            };
            let (mut pieces, body) = mpsc::channel(PIECES_READ_AHEAD);
            let mut head = Response::builder().status(response.status());
            if let Some(headers) = head.headers_mut() {
                *headers = response.headers().clone();
            }
            let reader = body.into_async_read();
            let sent = answer.send(
                head.body(AsyncBody::from_reader(reader))
                    .map_err(Into::into),
            );
            if sent.is_err() {
                return;
            }
            loop {
                let piece = match response.chunk().await {
                    Ok(Some(piece)) => Ok(piece),
                    Ok(None) => return,
                    Err(error) => Err(without_the_address(error)),
                };
                let is_the_last = piece.is_err();
                if pieces.send(piece).await.is_err() || is_the_last {
                    return;
                }
            }
        });
        Box::pin(async move { answered.await? })
    }
}

fn without_the_address(error: reqwest::Error) -> io::Error {
    let kind = if error.is_timeout() {
        io::ErrorKind::TimedOut
    } else {
        io::ErrorKind::Other
    };
    io::Error::new(kind, error.without_url())
}
