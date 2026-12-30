use super::*;

fn ip(text: &str) -> IpAddr {
    text.parse().unwrap_or_else(|_| panic!("{text}"))
}

fn outside(text: &str) -> bool {
    is_outside(ip(text), &[])
}

#[test]
fn what_iana_calls_special_is_not_outside() {
    // The first and the last address of every block, and what is beside it.
    for (first, last, before, behind) in [
        ("0.0.0.0", "0.255.255.255", None, Some("1.0.0.0")),
        (
            "10.0.0.0",
            "10.255.255.255",
            Some("9.255.255.255"),
            Some("11.0.0.0"),
        ),
        (
            "100.64.0.0",
            "100.127.255.255",
            Some("100.63.255.255"),
            Some("100.128.0.0"),
        ),
        (
            "127.0.0.0",
            "127.255.255.255",
            Some("126.255.255.255"),
            Some("128.0.0.0"),
        ),
        (
            "169.254.0.0",
            "169.254.255.255",
            Some("169.253.255.255"),
            Some("169.255.0.0"),
        ),
        (
            "172.16.0.0",
            "172.31.255.255",
            Some("172.15.255.255"),
            Some("172.32.0.0"),
        ),
        (
            "192.0.0.0",
            "192.0.0.8",
            Some("191.255.255.255"),
            Some("192.0.0.9"),
        ),
        (
            "192.0.0.11",
            "192.0.0.255",
            Some("192.0.0.10"),
            Some("192.0.1.0"),
        ),
        (
            "192.0.2.0",
            "192.0.2.255",
            Some("192.0.1.255"),
            Some("192.0.3.0"),
        ),
        (
            "192.88.99.0",
            "192.88.99.255",
            Some("192.88.98.255"),
            Some("192.88.100.0"),
        ),
        (
            "192.168.0.0",
            "192.168.255.255",
            Some("192.167.255.255"),
            Some("192.169.0.0"),
        ),
        (
            "198.18.0.0",
            "198.19.255.255",
            Some("198.17.255.255"),
            Some("198.20.0.0"),
        ),
        (
            "198.51.100.0",
            "198.51.100.255",
            Some("198.51.99.255"),
            Some("198.51.101.0"),
        ),
        (
            "203.0.113.0",
            "203.0.113.255",
            Some("203.0.112.255"),
            Some("203.0.114.0"),
        ),
        (
            "224.0.0.0",
            "255.255.255.255",
            Some("223.255.255.255"),
            None,
        ),
        ("::", "1fff:ffff::", None, Some("2000::")),
        (
            "2001:1::",
            "2001:1::",
            Some("2001:0:808:808::f7f7:f7f7"),
            Some("2001:1::1"),
        ),
        ("2001:1::4", "2001:2:0:ffff::", Some("2001:1::3"), None),
        ("2001:10::", "2001:1f:ffff::", None, Some("2001:20::")),
        (
            "2001:40::",
            "2001:1ff:ffff::",
            Some("2001:3f:ffff::"),
            Some("2001:200::"),
        ),
        (
            "2001:db8::",
            "2001:db8:ffff::",
            Some("2001:db7:ffff::"),
            Some("2001:db9::"),
        ),
        (
            "3fff::",
            "3fff:fff:ffff::",
            Some("3ffe:ffff::"),
            Some("3fff:1000::"),
        ),
        ("4000::", "ffff:ffff::", None, None),
    ] {
        assert!(!outside(first), "{first}");
        assert!(!outside(last), "{last}");
        for beside in [before, behind].into_iter().flatten() {
            assert!(outside(beside), "{beside}");
        }
    }
}

#[test]
fn the_names_everybody_knows_are_among_them() {
    for inside in [
        "::1",
        "::",
        "fe80::1",
        "fc00::1",
        "fd12:3456::1",
        "ff02::1",
        "fec0::1",
        "5f00::1",
        "100::1",
        "64:ff9b:1::a00:1",
        "255.255.255.255",
    ] {
        assert!(!outside(inside), "{inside}");
    }
    for reachable in ["1.1.1.1", "8.8.8.8", "2606:4700:4700::1111", "2a00:1450::1"] {
        assert!(outside(reachable), "{reachable}");
    }
}

#[test]
fn an_ipv4_address_inside_an_ipv6_one_is_looked_at() {
    for (private, public) in [
        // Mapped. The public one is the address itself.
        ("::ffff:10.0.0.1", Some("::ffff:8.8.8.8")),
        // Compatible, and the form SIIT translates: nothing of it is given
        // out, whatever is inside.
        ("::10.0.0.1", None),
        ("::8.8.8.8", None),
        ("::ffff:0:8.8.8.8", None),
        // NAT64.
        ("64:ff9b::10.0.0.1", Some("64:ff9b::8.8.8.8")),
        ("64:ff9b::127.0.0.1", None),
        // 6to4.
        ("2002:a00:1::", Some("2002:808:808::")),
        ("2002:7f00:1::1", None),
        // Teredo: the server 8.8.8.8 with the client 10.0.0.1, and turned
        // around.
        (
            "2001:0:808:808::f5ff:fffe",
            Some("2001:0:808:808::f7f7:f7f7"),
        ),
        ("2001:0:a00:1::f7f7:f7f7", None),
    ] {
        assert!(!outside(private), "{private}");
        if let Some(public) = public {
            assert!(outside(public), "{public}");
        }
    }
}

#[test]
fn the_networks_of_the_machine_are_not_outside() {
    let own = [
        Block::around(ip("84.10.20.30"), 24).expect("a network"),
        Block::around(ip("2a00:1450:0:7::5"), 64).expect("a network"),
    ];
    for (address, expected) in [
        ("84.10.20.30", false),
        ("84.10.20.1", false),
        ("84.10.21.1", true),
        ("2a00:1450:0:7::5", false),
        ("2a00:1450:0:7:ffff::1", false),
        ("2a00:1450:0:8::1", true),
        // The same ones inside of others.
        ("::ffff:84.10.20.30", false),
        ("64:ff9b::84.10.20.30", false),
        ("2002:540a:141e::1", false),
    ] {
        assert_eq!(is_outside(ip(address), &own), expected, "{address}");
        assert!(expected || outside(address), "{address} is refused anyway");
    }
}

#[test]
fn a_block_has_a_length_that_fits() {
    assert_eq!(Block::around(ip("1.2.3.4"), 0), None);
    assert_eq!(Block::around(ip("1.2.3.4"), 33), None);
    assert_eq!(Block::around(ip("::1"), 129), None);
    let one = Block::around(ip("1.2.3.4"), 32).expect("one address");
    assert!(one.has(ip("1.2.3.4")) && !one.has(ip("1.2.3.5")));
}

#[test]
fn what_is_allowed_is_one_port_of_one_address() {
    let allowed = ["10.0.0.5:5432", "[::ffff:10.0.0.6]:80"];
    let allowed = allowed.map(|text| text.parse().expect(text));
    for (address, expected) in [
        ("10.0.0.5:5432", true),
        ("10.0.0.5:5433", false),
        ("10.0.0.4:5432", false),
        ("10.0.0.6:80", true),
        ("[64:ff9b::a00:5]:5432", false),
    ] {
        let address = address.parse().expect(address);
        assert_eq!(is_allowed(address, &allowed), expected, "{address}");
    }
}
