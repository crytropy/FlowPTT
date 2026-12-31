use std::{io, sync::Arc, time::Duration};

use async_channel::Sender;
use futures::AsyncReadExt;
use gpui::http_client::{
    AsyncBody, HttpClient, HttpRequestExt, RedirectPolicy, Request, Response,
    http::{
        StatusCode,
        header::{CONTENT_LENGTH, HeaderName, LOCATION},
    },
};

const MOST_REDIRECTS: usize = 5;
const BYTES_READ_AT_ONCE: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub read: u64,
    pub whole: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotDownloaded {
    TooLarge,
    TimedOut,
    Broken,
}

pub enum NotAnswered {
    NotReached(NotDownloaded),
    Refused(Response<AsyncBody>),
    Redirected,
}

pub trait ListedAddress: Sized {
    fn as_str(&self) -> &str;

    fn redirected_to(&self, location: &str) -> Option<Self>;

    fn instead_of_a_missing_one(&self) -> Option<Self> {
        None
    }
}

pub async fn ask_within_the_list(
    client: &Arc<dyn HttpClient>,
    mut address: impl ListedAddress,
    headers: &[(HeaderName, &str)],
    longest: Duration,
) -> Result<Response<AsyncBody>, NotAnswered> {
    for _ in 0..=MOST_REDIRECTS {
        let response = ask(client, address.as_str(), headers, longest)
            .await
            .map_err(NotAnswered::NotReached)?;
        let status = response.status();
        if status.is_success() {
            return Ok(response);
        }
        let location = response.headers().get(LOCATION);
        let next = if let Some(location) = location.filter(|_| status.is_redirection()) {
            let location = location.to_str().ok();
            let next = location.and_then(|location| address.redirected_to(location));
            Some(next.ok_or(NotAnswered::Redirected)?)
        } else if status == StatusCode::NOT_FOUND {
            address.instead_of_a_missing_one()
        } else {
            None
        };
        match next {
            Some(next) => address = next,
            None => return Err(NotAnswered::Refused(response)),
        }
    }
    Err(NotAnswered::Redirected)
}

pub async fn download_an_answer(
    client: Arc<dyn HttpClient>,
    address: String,
    headers: &[(HeaderName, &str)],
    most_bytes: u64,
    longest: Duration,
) -> Result<Vec<u8>, NotDownloaded> {
    let response = ask(&client, &address, headers, longest).await?;
    let status = response.status();
    if status != StatusCode::OK {
        tracing::warn!("an answer was refused with {status}");
        return Err(NotDownloaded::Broken);
    }
    let (progress, _) = async_channel::bounded(1);
    read_all(response, most_bytes, &progress).await
}

async fn ask(
    client: &Arc<dyn HttpClient>,
    address: &str,
    headers: &[(HeaderName, &str)],
    longest: Duration,
) -> Result<Response<AsyncBody>, NotDownloaded> {
    let mut request = Request::get(address);
    for (name, value) in headers {
        request = request.header(name, *value);
    }
    let request = request
        .follow_redirects(RedirectPolicy::NoFollow)
        .timeout(longest)
        .body(AsyncBody::empty())
        .map_err(|_| NotDownloaded::Broken)?;
    client.send(request).await.map_err(|error| {
        tracing::warn!("a download could not be asked for: {error:#}");
        error
            .downcast_ref::<io::Error>()
            .map_or(NotDownloaded::Broken, why_it_broke)
    })
}

pub async fn read_all(
    response: Response<AsyncBody>,
    most_bytes: u64,
    progress: &Sender<Progress>,
) -> Result<Vec<u8>, NotDownloaded> {
    let announced = response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<u64>().ok());
    if announced.is_some_and(|length| length > most_bytes) {
        return Err(NotDownloaded::TooLarge);
    }
    let mut bytes = Vec::new();
    let mut body = response.into_body().take(most_bytes + 1);
    let mut part = vec![0; BYTES_READ_AT_ONCE];
    loop {
        let read = body.read(&mut part).await.map_err(|error| {
            tracing::warn!("a download stopped halfway: {error}");
            why_it_broke(&error)
        })?;
        if read == 0 {
            break;
        }
        bytes.extend_from_slice(&part[..read]);
        let _ = progress.force_send(Progress {
            read: bytes.len() as u64,
            whole: announced,
        });
    }
    if bytes.len() as u64 > most_bytes {
        return Err(NotDownloaded::TooLarge);
    }
    Ok(bytes)
}

fn why_it_broke(error: &io::Error) -> NotDownloaded {
    if error.kind() == io::ErrorKind::TimedOut {
        NotDownloaded::TimedOut
    } else {
        NotDownloaded::Broken
    }
}
