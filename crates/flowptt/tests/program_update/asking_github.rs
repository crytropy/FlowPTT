use std::sync::{Arc, Mutex};

use flowptt::github_releases::GitHubReleases;
use flowptt::program_update::{CheckFailed, Release, UpdateSource};
use futures::executor::block_on;
use gpui::http_client::{AsyncBody, FakeHttpClient, HttpClientWithUrl, Response};
use semver::Version;
use serde_json::{Value, json};

pub(crate) const LATEST: &str = "https://api.github.com/repos/crytropy/FlowPTT/releases/latest";
const DIGEST: &str = "sha256:2a91e6d4b446401e330ad3a71d7f0bb5897f75cdf9f1626d31530925d3bd7a76";
const FIRST_AND_LAST_OF_THE_DIGEST: [u8; 2] = [0x2a, 0x76];

#[derive(Clone)]
pub(crate) enum Answer {
    Release(Value),
    Text(String),
    Redirect(&'static str),
    Status(u16, &'static [(&'static str, &'static str)]),
    Unreachable,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Question {
    address: String,
    headers: Vec<(String, String)>,
}

#[derive(Clone, Default)]
pub(crate) struct Asked(Arc<Mutex<Vec<Question>>>);

impl Asked {
    pub(crate) fn addresses(&self) -> Vec<String> {
        let asked = self.0.lock().unwrap();
        asked
            .iter()
            .map(|question| question.address.clone())
            .collect()
    }
}

pub(crate) fn github(answers: &[Answer]) -> (Arc<HttpClientWithUrl>, Asked) {
    let answers = answers.to_vec();
    let asked = Asked::default();
    let seen = asked.clone();
    let client = FakeHttpClient::create(move |request| {
        let headers = request.headers().iter();
        let headers = headers
            .map(|(name, value)| (name.to_string(), value.to_str().unwrap().to_owned()))
            .collect();
        let mut seen = seen.0.lock().unwrap();
        let answer = answers[seen.len().min(answers.len() - 1)].clone();
        seen.push(Question {
            address: request.uri().to_string(),
            headers,
        });
        async move {
            let head = Response::builder();
            Ok(match answer {
                Answer::Release(release) => head.body(AsyncBody::from(release.to_string())),
                Answer::Text(text) => head.body(AsyncBody::from(text)),
                Answer::Redirect(to) => head
                    .status(301)
                    .header("location", to)
                    .body(AsyncBody::empty()),
                Answer::Status(status, headers) => headers
                    .iter()
                    .fold(head.status(status), |head, (name, value)| {
                        head.header(*name, *value)
                    })
                    .body(AsyncBody::empty()),
                Answer::Unreachable => {
                    return Err(std::io::Error::other("dns error").into());
                }
            }?)
        }
    });
    (client, asked)
}

fn ask(answers: &[Answer]) -> (Result<Option<Release>, CheckFailed>, Asked) {
    let (client, asked) = github(answers);
    let current = Version::new(0, 2, 0);
    let found = block_on(GitHubReleases::asked_through(client).newer_than(&current));
    (found, asked)
}

fn zip_of(version: &str) -> Value {
    let name = format!("FlowPTT-v{version}-windows-x64.zip");
    json!({
        "browser_download_url":
            format!("https://github.com/crytropy/FlowPTT/releases/download/v{version}/{name}"),
        "digest": DIGEST,
        "name": name,
        "size": 21_564_982
    })
}

fn release(tag: &str, assets: Value) -> Answer {
    Answer::Release(json!({
        "assets": assets,
        "draft": false,
        "prerelease": false,
        "tag_name": tag
    }))
}

pub(crate) fn release_of(version: &str) -> Answer {
    release(&format!("v{version}"), json!([zip_of(version)]))
}

fn found_version(answer: Answer) -> Result<Option<String>, CheckFailed> {
    let found = ask(&[answer]).0?;
    Ok(found.map(|release| release.version.to_string()))
}

#[test]
fn only_a_newer_version_is_found() {
    for (latest, found) in [
        ("0.2.0", None),
        ("0.1.9", None),
        ("0.2.0-rc.1", None),
        ("0.2.0+rebuilt", None),
        ("0.2.1", Some("0.2.1")),
        ("0.10.0", Some("0.10.0")),
        ("1.0.0", Some("1.0.0")),
    ] {
        let expected = Ok(found.map(str::to_owned));
        assert_eq!(found_version(release_of(latest)), expected, "{latest}");
    }
}

#[test]
fn a_version_that_cannot_be_read_is_a_failed_check() {
    for tag in ["0.3.0", "v0.3", "v0.3.0.1", "vNext", "latest", "v", ""] {
        let answer = release(tag, json!([zip_of("0.3.0")]));
        assert_eq!(found_version(answer), Err(CheckFailed::Unreadable), "{tag}");
    }
}

#[test]
fn a_newer_release_comes_with_its_zip_and_the_digest_of_it() {
    let checksums = json!({"browser_download_url": "https://github.com/a", "digest": null, "name": "checksums.txt"});
    let answer = release("v0.3.0", json!([checksums, zip_of("0.3.0")]));
    let release = ask(&[answer]).0.unwrap().unwrap();
    assert_eq!(
        release.zip.as_str(),
        "https://github.com/crytropy/FlowPTT/releases/download/v0.3.0/FlowPTT-v0.3.0-windows-x64.zip"
    );
    let digest = release.sha256;
    assert_eq!([digest[0], digest[31]], FIRST_AND_LAST_OF_THE_DIGEST);
}

#[test]
fn a_newer_release_without_exactly_that_zip_is_a_failed_check() {
    let mut elsewhere = zip_of("0.3.0");
    elsewhere["browser_download_url"] = "https://example.invalid/FlowPTT.zip".into();
    let mut unencrypted = zip_of("0.3.0");
    unencrypted["browser_download_url"] = "http://github.com/FlowPTT.zip".into();
    let mut capitals = zip_of("0.3.0");
    capitals["name"] = "flowptt-v0.3.0-windows-x64.zip".into();
    for assets in [
        json!([]),
        json!([zip_of("0.2.0")]),
        json!([capitals]),
        json!([elsewhere]),
        json!([unencrypted]),
    ] {
        let answer = release("v0.3.0", assets.clone());
        assert_eq!(found_version(answer), Err(CheckFailed::NoZip), "{assets}");
    }
}

#[test]
fn a_zip_without_a_sha_256_is_a_failed_check() {
    let mut never_given = zip_of("0.3.0");
    never_given.as_object_mut().unwrap().remove("digest");
    let digests = [
        Value::Null,
        "".into(),
        DIGEST.trim_start_matches("sha256:").into(),
        DIGEST.replace("sha256", "sha512").into(),
        DIGEST[..DIGEST.len() - 2].into(),
        format!("{DIGEST}00").into(),
        DIGEST.replace("2a91", "zz91").into(),
        DIGEST.replace("2a91", "+a91").into(),
        DIGEST.replace("2a91", "字1").into(),
    ];
    let with_each = digests.map(|digest| {
        let mut zip = zip_of("0.3.0");
        zip["digest"] = digest;
        zip
    });
    for zip in with_each.into_iter().chain([never_given]) {
        let answer = release("v0.3.0", json!([zip]));
        assert_eq!(found_version(answer), Err(CheckFailed::NoDigest), "{zip}");
    }
}

#[test]
fn a_release_that_is_not_newer_needs_no_zip() {
    assert_eq!(found_version(release("v0.2.0", json!([]))), Ok(None));
}

#[test]
fn one_request_is_sent_and_it_tells_only_the_name_of_the_program() {
    let (_, asked) = ask(&[release_of("0.3.0")]);
    let asked = asked.0.lock().unwrap().clone();
    let headers = vec![("user-agent".to_owned(), "flowptt".to_owned())];
    let address = LATEST.to_owned();
    assert_eq!(asked, [Question { address, headers }]);
}

#[test]
fn a_redirect_is_followed_within_the_listed_hosts() {
    for (to, followed) in [
        (
            "/repositories/1/releases/latest",
            "https://api.github.com/repositories/1/releases/latest",
        ),
        ("https://github.com/latest", "https://github.com/latest"),
        (
            "https://release-assets.githubusercontent.com/latest",
            "https://release-assets.githubusercontent.com/latest",
        ),
    ] {
        let (found, asked) = ask(&[Answer::Redirect(to), release_of("0.3.0")]);
        assert_eq!(found.unwrap().unwrap().version, Version::new(0, 3, 0));
        assert_eq!(asked.addresses(), [LATEST, followed]);
    }
}

#[test]
fn a_redirect_anywhere_else_is_not_followed() {
    for to in [
        "https://example.invalid/latest",
        "https://api.github.com.example.invalid/latest",
        "https://raw.githubusercontent.com/latest",
        "//example.invalid/latest",
        "http://api.github.com/latest",
        "https://api.github.com:8443/latest",
        "https://somebody@api.github.com/latest",
        "https://",
    ] {
        let (found, asked) = ask(&[Answer::Redirect(to), release_of("0.3.0")]);
        assert_eq!(found, Err(CheckFailed::Redirected), "{to}");
        assert_eq!(asked.addresses(), [LATEST], "{to}");
    }
}

#[test]
fn redirects_that_never_end_are_given_up() {
    let (found, asked) = ask(&[Answer::Redirect(LATEST)]);
    assert_eq!(found, Err(CheckFailed::Redirected));
    assert_eq!(asked.addresses().len(), 6);
}

#[test]
fn each_way_github_can_turn_the_question_down_is_told_apart() {
    for (answer, why) in [
        (Answer::Unreachable, CheckFailed::NotReached),
        (Answer::Status(404, &[]), CheckFailed::Refused),
        (Answer::Status(500, &[]), CheckFailed::Refused),
        (Answer::Status(301, &[]), CheckFailed::Refused),
        (Answer::Status(403, &[]), CheckFailed::Refused),
        (
            Answer::Status(403, &[("x-ratelimit-remaining", "59")]),
            CheckFailed::Refused,
        ),
        (
            Answer::Status(403, &[("x-ratelimit-remaining", "0")]),
            CheckFailed::Limited,
        ),
        (
            Answer::Status(403, &[("retry-after", "60")]),
            CheckFailed::Limited,
        ),
        (Answer::Status(429, &[]), CheckFailed::Limited),
        (Answer::Text("<html>".to_owned()), CheckFailed::Unreadable),
        (
            Answer::Text(" ".repeat(2 * 1024 * 1024)),
            CheckFailed::Unreadable,
        ),
    ] {
        assert_eq!(found_version(answer), Err(why), "{why:?}");
    }
}
