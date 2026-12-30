use std::{sync::Arc, time::Duration};

use futures::AsyncReadExt;
use gpui::http_client::{
    AsyncBody, HttpClient, HttpRequestExt, RedirectPolicy, Request, Response,
    http::header::{CONTENT_LENGTH, LOCATION},
};

use crate::picture_address::PictureAddress;

const MOST_REDIRECTS: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOpened {
    TooLarge,
    Broken,
}

pub async fn download(
    client: Arc<dyn HttpClient>,
    address: PictureAddress,
    most_bytes: u64,
    longest: Duration,
) -> Result<Vec<u8>, NotOpened> {
    let mut address = address;
    for _ in 0..=MOST_REDIRECTS {
        let response = ask_for(&client, &address, longest).await?;
        let status = response.status();
        if status.is_success() {
            return read_all(response, most_bytes).await;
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

async fn ask_for(
    client: &Arc<dyn HttpClient>,
    address: &PictureAddress,
    longest: Duration,
) -> Result<Response<AsyncBody>, NotOpened> {
    let request = Request::get(address.as_str())
        .follow_redirects(RedirectPolicy::NoFollow)
        .timeout(longest)
        .body(AsyncBody::empty())
        .map_err(|_| NotOpened::Broken)?;
    client.send(request).await.map_err(|error| {
        tracing::warn!("a picture could not be asked for: {error:#}");
        NotOpened::Broken
    })
}

async fn read_all(response: Response<AsyncBody>, most_bytes: u64) -> Result<Vec<u8>, NotOpened> {
    let announced = response
        .headers()
        .get(CONTENT_LENGTH)
        .and_then(|length| length.to_str().ok()?.parse::<u64>().ok());
    if announced.is_some_and(|length| length > most_bytes) {
        return Err(NotOpened::TooLarge);
    }
    let mut bytes = Vec::new();
    let read = response
        .into_body()
        .take(most_bytes + 1)
        .read_to_end(&mut bytes)
        .await;
    if let Err(error) = read {
        tracing::warn!("a picture stopped halfway: {error}");
        return Err(NotOpened::Broken);
    }
    if bytes.len() as u64 > most_bytes {
        return Err(NotOpened::TooLarge);
    }
    Ok(bytes)
}
