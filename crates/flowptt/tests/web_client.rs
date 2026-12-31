use std::io::{self, ErrorKind};
use std::net::TcpListener;
use std::time::Duration;

use flowptt::web_client::WebClient;
use futures::executor::block_on;
use gpui::http_client::{AsyncBody, HttpClient, HttpRequestExt, Request};

#[test]
fn a_host_that_never_answers_is_told_apart_as_a_timeout_without_its_address() {
    let never_answers = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = never_answers.local_addr().unwrap().port();
    let request = Request::get(format!("https://127.0.0.1:{port}/secret"))
        .timeout(Duration::from_millis(200))
        .body(AsyncBody::empty())
        .unwrap();

    let error = block_on(WebClient::start().unwrap().send(request))
        .err()
        .unwrap();

    let kind = error.downcast_ref::<io::Error>().unwrap().kind();
    assert_eq!(kind, ErrorKind::TimedOut);
    let told = format!("{error:#}");
    assert!(!told.contains("secret"), "{told}");
}
