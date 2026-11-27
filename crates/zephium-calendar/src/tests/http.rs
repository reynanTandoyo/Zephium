//! Tests for the calendar's network policy.

use super::{response, Fake};
use crate::error::CalendarError;
use crate::http::{
    is_public_ip, public_addresses, send, HttpClient, HttpRequest, Method, ReqwestClient,
};
use std::net::{IpAddr, SocketAddr};
use url::Url;

#[test]
fn public_addresses_follow_the_mail_image_policy() {
    for raw in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.0.9",
        "169.254.1.1",
        "100.64.0.1",
        "0.1.2.3",
        "224.0.0.1",
        "255.255.255.255",
        "192.0.2.1",
        "198.18.0.1",
        "240.0.0.1",
        "::1",
        "::",
        "fe80::1",
        "fc00::1",
        "fd12::1",
        "fec0::1",
        "2001:db8::1",
        "ff02::1",
        "::ffff:10.0.0.1",
        "64:ff9b::a00:1",
        "2002:a00:1::1",
    ] {
        let ip = raw.parse::<IpAddr>().expect("valid ip");
        assert!(!is_public_ip(ip), "expected non-public: {raw}");
    }
    for raw in [
        "93.184.216.34",
        "8.8.8.8",
        "2606:4700:4700::1111",
        "::ffff:8.8.8.8",
    ] {
        let ip = raw.parse::<IpAddr>().expect("valid ip");
        assert!(is_public_ip(ip), "expected public: {raw}");
    }
}

#[test]
fn the_resolver_filter_drops_every_non_public_address() {
    let input = [
        "127.0.0.1:0",
        "10.1.2.3:0",
        "192.168.0.9:0",
        "169.254.1.1:0",
        "[::1]:0",
        "[fe80::1]:0",
        "93.184.216.34:0",
    ]
    .into_iter()
    .map(|raw| raw.parse::<SocketAddr>().expect("valid socket addr"))
    .collect();
    let kept = public_addresses(input);
    assert_eq!(
        kept,
        vec!["93.184.216.34:0".parse::<SocketAddr>().expect("valid")]
    );

    let private_only = vec!["10.0.0.1:0".parse::<SocketAddr>().expect("valid")];
    assert!(public_addresses(private_only).is_empty());
}

#[tokio::test]
async fn a_cross_site_redirect_from_a_public_host_is_sent_public_only() {
    let fake = Fake::default();
    fake.route(
        Method::Get,
        "/a",
        "",
        response(302, &[("location", "https://files.other.net/b")], ""),
    );
    fake.route(Method::Get, "/b", "", response(200, &[], "ok"));
    let reply = send(
        &fake,
        HttpRequest::new(
            Method::Get,
            Url::parse("https://cal.example.com/a").unwrap(),
        ),
    )
    .await
    .expect("redirects");
    assert_eq!(reply.status, 200);
    let sent = fake.requests();
    assert_eq!(sent.len(), 2);
    assert!(!sent[0].public_only);
    assert!(sent[1].public_only);
}

#[tokio::test]
async fn a_public_only_hop_stays_public_only() {
    let fake = Fake::default();
    fake.route(
        Method::Get,
        "/a",
        "",
        response(302, &[("location", "https://files.other.net/b")], ""),
    );
    fake.route(
        Method::Get,
        "/b",
        "",
        response(302, &[("location", "https://cal.example.com/c")], ""),
    );
    fake.route(Method::Get, "/c", "", response(200, &[], "ok"));
    let reply = send(
        &fake,
        HttpRequest::new(
            Method::Get,
            Url::parse("https://cal.example.com/a").unwrap(),
        ),
    )
    .await
    .expect("redirects");
    assert_eq!(reply.status, 200);
    let sent = fake.requests();
    assert_eq!(sent.len(), 3);
    assert!(!sent[0].public_only);
    assert!(sent[1].public_only);
    assert!(sent[2].public_only);
}

#[tokio::test]
async fn same_site_and_typed_private_redirects_keep_the_normal_connection() {
    let fake = Fake::default();
    fake.route(
        Method::Get,
        "/a",
        "",
        response(302, &[("location", "https://dav.example.com/b")], ""),
    );
    fake.route(Method::Get, "/b", "", response(200, &[], "ok"));
    send(
        &fake,
        HttpRequest::new(
            Method::Get,
            Url::parse("https://cal.example.com/a").unwrap(),
        ),
    )
    .await
    .expect("same-site redirect");
    let sent = fake.requests();
    assert!(!sent[0].public_only);
    assert!(!sent[1].public_only);

    let fake = Fake::default();
    fake.route(
        Method::Get,
        "/a",
        "",
        response(302, &[("location", "https://nas.lan/b")], ""),
    );
    fake.route(Method::Get, "/b", "", response(200, &[], "ok"));
    send(
        &fake,
        HttpRequest::new(Method::Get, Url::parse("https://192.168.1.10/a").unwrap()),
    )
    .await
    .expect("private redirect");
    let sent = fake.requests();
    assert!(!sent[0].public_only);
    assert!(!sent[1].public_only);
}

#[tokio::test]
async fn a_public_only_request_never_connects_to_a_loopback_name() {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local addr").port();
    let client = ReqwestClient::new().expect("client");
    let mut request = HttpRequest::new(
        Method::Get,
        Url::parse(&format!("http://localhost:{port}/x")).expect("url"),
    );
    request.public_only = true;
    let err = client.execute(request).await.expect_err("must refuse");
    assert_eq!(err, CalendarError::Network);
    listener.set_nonblocking(true).expect("nonblocking");
    let accept_err = listener.accept().expect_err("no connection");
    assert_eq!(accept_err.kind(), std::io::ErrorKind::WouldBlock);
}
