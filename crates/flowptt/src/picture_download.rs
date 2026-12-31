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

use crate::picture_address::PictureAddress;

const MOST_REDIRECTS: usize = 5;
const BYTES_READ_AT_ONCE: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub read: u64,
    pub whole: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOpened {
    TooLarge,
    TimedOut,
    Broken,
}

pub async fn download(
    client: Arc<dyn HttpClient>,
    address: PictureAddress,
    most_bytes: u64,
    longest: Duration,
    progress: Sender<Progress>,
) -> Result<Vec<u8>, NotOpened> {
    let mut address = address;
    for _ in 0..=MOST_REDIRECTS {
        let response = ask_for(&client, address.as_str(), &[], longest).await?;
        let status = response.status();
        if status.is_success() {
            return read_all(response, most_bytes, &progress).await;
        }
        if status == StatusCode::NOT_FOUND
            && let Some(other) = address.instead_of_a_missing_one()
        {
            address = other;
            continue;
        }
        let next = response
            .headers()
            .get(LOCATION)
            .filter(|_| status.is_redirection())
            .and_then(|location| address.redirected_to(location.to_str().ok()?));
        let Some(next) = next else {
            tracing::warn!("a picture was refused with {status}");
            return Err(NotOpened::Broken);
        };
        address = next;
    }
    tracing::warn!("a picture was redirected too many times");
    Err(NotOpened::Broken)
}

pub async fn download_an_answer(
    client: Arc<dyn HttpClient>,
    address: String,
    headers: &[(HeaderName, &str)],
    most_bytes: u64,
    longest: Duration,
) -> Result<Vec<u8>, NotOpened> {
    let response = ask_for(&client, &address, headers, longest).await?;
    let status = response.status();
    if status != StatusCode::OK {
        tracing::warn!("an answer was refused with {status}");
        return Err(NotOpened::Broken);
    }
    let (progress, _) = async_channel::bounded(1);
    read_all(response, most_bytes, &progress).await
}

pub(crate) async fn ask_for(
    client: &Arc<dyn HttpClient>,
    address: &str,
    headers: &[(HeaderName, &str)],
    longest: Duration,
) -> Result<Response<AsyncBody>, NotOpened> {
    let mut request = Request::get(address);
    for (name, value) in headers {
        request = request.header(name, *value);
    }
    let request = request
        .follow_redirects(RedirectPolicy::NoFollow)
        .timeout(longest)
        .body(AsyncBody::empty())
        .map_err(|_| NotOpened::Broken)?;
    client.send(request).await.map_err(|error| {
        tracing::warn!("a download could not be asked for: {error:#}");
        error
            .downcast_ref::<io::Error>()
            .map_or(NotOpened::Broken, why_it_broke)
    })
}

pub(crate) async fn read_all(
    response: Response<AsyncBody>,
    most_bytes: u64,
    progress: &Sender<Progress>,
) -> Result<Vec<u8>, NotOpened> {
    let announced = response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<u64>().ok());
    if announced.is_some_and(|length| length > most_bytes) {
        return Err(NotOpened::TooLarge);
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
        return Err(NotOpened::TooLarge);
    }
    Ok(bytes)
}

fn why_it_broke(error: &io::Error) -> NotOpened {
    if error.kind() == io::ErrorKind::TimedOut {
        NotOpened::TimedOut
    } else {
        NotOpened::Broken
    }
}
