//! Tests for the calendar's network policy.

use crate::http::{is_public_ip, public_addresses};
use std::net::{IpAddr, SocketAddr};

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
