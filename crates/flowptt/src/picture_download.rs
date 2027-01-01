use std::{sync::Arc, time::Duration};

use async_channel::Sender;
use gpui::http_client::HttpClient;

use crate::{
    download::{NotAnswered, NotDownloaded, Progress, ask_within_the_list, read_all},
    picture_address::PictureAddress,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOpened {
    TooLarge,
    Broken,
}

impl From<NotDownloaded> for NotOpened {
    fn from(why: NotDownloaded) -> Self {
        match why {
            NotDownloaded::TooLarge => Self::TooLarge,
            NotDownloaded::TimedOut | NotDownloaded::Broken => Self::Broken,
        }
    }
}

pub async fn download(
    client: Arc<dyn HttpClient>,
    address: PictureAddress,
    most_bytes: u64,
    longest: Duration,
    progress: Sender<Progress>,
) -> Result<Vec<u8>, NotOpened> {
    let response = ask_within_the_list(&client, address, &[], longest)
        .await
        .map_err(|why| match why {
            NotAnswered::NotReached(why) => why.into(),
            NotAnswered::Refused(response) => {
                tracing::warn!("a picture was refused with {}", response.status());
                NotOpened::Broken
            }
            NotAnswered::Redirected => {
                tracing::warn!("a picture was redirected somewhere it may not come from");
                NotOpened::Broken
            }
        })?;
    Ok(read_all(response, most_bytes, &progress).await?)
}
