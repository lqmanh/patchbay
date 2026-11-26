use patchbay_core::config::{
    AppConfig, DirectDns, Mode, default_config, parse_port_text, sanitize_config,
};
use patchbay_core::domains::RuleKind;
use serde_json::json;

#[test]
fn sanitize_falls_back_to_defaults() {
    assert_eq!(sanitize_config(&json!(null)), default_config());
    assert_eq!(sanitize_config(&json!("nope")), default_config());
    assert_eq!(
        sanitize_config(&json!({ "socksPort": 80 })),
        default_config()
    );
}

#[test]
fn sanitize_coerces_and_filters() {
    let sanitized = sanitize_config(&json!({
        "socksPort": 70000,
        "mode": "sideways",
        "activeServer": 5,
        "domains": [
            { "id": "a", "value": "reddit.com", "kind": "domain", "enabled": true },
            { "id": "", "value": "", "kind": "regex", "enabled": false }
        ],
        "theme": ""
    }));

    assert_eq!(
        sanitized,
        AppConfig {
            domains: vec![patchbay_core::domains::DomainRule {
                id: "a".into(),
                value: "reddit.com".into(),
                kind: RuleKind::Domain,
                enabled: true,
            }],
            ..default_config()
        }
    );
}

#[test]
fn sanitize_keeps_valid_values() {
    let sanitized = sanitize_config(&json!({
        "socksPort": 1080,
        "mode": "full",
        "activeServer": "b.conf",
        "domains": [],
        "theme": "dark"
    }));

    assert_eq!(
        sanitized,
        AppConfig {
            socks_port: 1080,
            mode: Mode::Full,
            active_server: Some("b.conf".into()),
            theme: "dark".into(),
            ..default_config()
        }
    );
}

#[test]
fn sanitize_parses_direct_dns_and_falls_back_to_system() {
    let sanitized = sanitize_config(&json!({ "directDns": "cloudflare" }));
    assert_eq!(sanitized.direct_dns, DirectDns::Cloudflare);
    assert_eq!(
        sanitize_config(&json!({ "directDns": "nextdns" })).direct_dns,
        DirectDns::System
    );
}

#[test]
fn sanitize_keeps_geosite_rules_and_drops_unsafe_tags() {
    let sanitized = sanitize_config(&json!({
        "domains": [
            { "id": "s", "value": " Reddit ", "kind": "geosite", "enabled": true },
            { "id": "bad", "value": "../x", "kind": "geosite", "enabled": true }
        ]
    }));
    assert_eq!(
        sanitized.domains,
        vec![patchbay_core::domains::DomainRule {
            id: "s".into(),
            value: "reddit".into(),
            kind: RuleKind::Geosite,
            enabled: true,
        }]
    );
}

#[test]
fn parse_port_text_rejects_privileged_and_invalid_ports() {
    for text in ["", "0", "22", "80", "443", "1023", "65536", "nope"] {
        assert_eq!(parse_port_text(text), None, "{text:?}");
    }
}

#[test]
fn parse_port_text_accepts_user_ports() {
    assert_eq!(parse_port_text("1024"), Some(1024));
    assert_eq!(parse_port_text("25344"), Some(25344));
    assert_eq!(parse_port_text("65535"), Some(65535));
    assert_eq!(parse_port_text(" 8080 "), Some(8080));
}
