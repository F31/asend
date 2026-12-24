use std::net::IpAddr;
use std::time::{Duration, SystemTime};

use asend_core::mdns::{
    validate_mdns_txt, InstanceLabel, MdnsAdvertisement, MdnsBackend, MdnsCache, MdnsCandidate,
    MdnsError, MdnsRegistrar, MdnsServiceKind, MDNS_CACHE_CEILING, MDNS_Q_SERVICE, MDNS_Q_TXT,
    MDNS_T_SERVICE,
};

#[test]
fn instance_label_is_32_lower_hex_and_validated() {
    let random = InstanceLabel::random().unwrap();
    let text = random.to_hex();
    assert_eq!(text.len(), 32);
    assert!(text
        .chars()
        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    assert!(!random.as_bytes().iter().all(|b| *b == 0));
    assert_eq!(InstanceLabel::parse(&text).unwrap(), random);
    assert_eq!(
        InstanceLabel::parse("ABCDEF0123456789abcdef0123456789"),
        Err(MdnsError::BadLabel)
    );
    assert_eq!(InstanceLabel::parse("00"), Err(MdnsError::BadLabel));
    assert_eq!(
        InstanceLabel::parse("00000000000000000000000000000000"),
        Err(MdnsError::BadLabel)
    );
}

#[test]
fn txt_validation_enforces_kind_rules() {
    assert_eq!(validate_mdns_txt(MdnsServiceKind::Tcp, &[]), Ok(()));
    assert_eq!(
        validate_mdns_txt(MdnsServiceKind::Tcp, &["q=q1"]),
        Err(MdnsError::BadTxt("T service requires empty TXT"))
    );
    assert_eq!(validate_mdns_txt(MdnsServiceKind::Q, &[MDNS_Q_TXT]), Ok(()));
    assert_eq!(
        validate_mdns_txt(MdnsServiceKind::Q, &["ver=1", "q=q1"]),
        Ok(())
    );
    assert_eq!(
        validate_mdns_txt(MdnsServiceKind::Q, &["q=q1", "q=q1"]),
        Err(MdnsError::BadTxt("duplicate q key"))
    );
    assert_eq!(
        validate_mdns_txt(MdnsServiceKind::Q, &["q=q2"]),
        Err(MdnsError::BadTxt("q must be q1"))
    );
    assert_eq!(
        validate_mdns_txt(MdnsServiceKind::Q, &[]),
        Err(MdnsError::BadTxt("missing q key"))
    );
    assert_eq!(MDNS_T_SERVICE, "_asend._tcp.local.");
    assert_eq!(MDNS_Q_SERVICE, "_asend._udp.local.");
}

fn candidate(
    interface: &str,
    address: &str,
    scope: Option<u32>,
    port: u16,
    kind: MdnsServiceKind,
    ttl_s: u64,
) -> MdnsCandidate {
    MdnsCandidate {
        interface: interface.into(),
        address: address.parse::<IpAddr>().unwrap(),
        scope_id: scope,
        port,
        kind,
        instance_label: InstanceLabel::from_bytes([0x12; 16]),
        txt: if kind == MdnsServiceKind::Q {
            vec![MDNS_Q_TXT.to_string()]
        } else {
            Vec::new()
        },
        ttl: Duration::from_secs(ttl_s),
    }
}

#[test]
fn cache_caps_ttl_dedups_by_interface_address_scope_port_and_kind() {
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);
    let mut cache = MdnsCache::default();
    cache
        .add(
            candidate("eth0", "192.168.1.5", None, 7000, MdnsServiceKind::Tcp, 600),
            now,
        )
        .unwrap();
    assert_eq!(MDNS_CACHE_CEILING, Duration::from_secs(90));
    assert_eq!(cache.candidates(now + Duration::from_secs(89)).len(), 1);
    assert!(cache.candidates(now + Duration::from_secs(90)).is_empty());

    cache
        .add(
            candidate("eth0", "fe80::1", Some(2), 7000, MdnsServiceKind::Tcp, 30),
            now,
        )
        .unwrap();
    cache
        .add(
            candidate("eth0", "fe80::1", Some(3), 7000, MdnsServiceKind::Tcp, 30),
            now,
        )
        .unwrap();
    cache
        .add(
            candidate("eth1", "fe80::1", Some(2), 7000, MdnsServiceKind::Tcp, 30),
            now,
        )
        .unwrap();
    cache
        .add(
            candidate("eth0", "192.168.1.5", None, 7000, MdnsServiceKind::Tcp, 30),
            now,
        )
        .unwrap();
    assert_eq!(cache.candidates(now).len(), 4);
    assert_eq!(cache.remove_interface("eth0"), 3);
    let left = cache.candidates(now);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].interface, "eth1");
}

#[test]
fn advertisement_rejects_bad_fields_and_registrar_blocks_duplicate() {
    let label = InstanceLabel::from_bytes([0x34; 16]);
    let mut ad = MdnsAdvertisement {
        interface: "eth0".into(),
        kind: MdnsServiceKind::Q,
        instance_label: label,
        host: "box.local.".into(),
        port: 7000,
        txt: vec![MDNS_Q_TXT.into()],
        ttl: Duration::from_secs(120),
    };
    assert_eq!(ad.validate(), Ok(()));
    ad.kind = MdnsServiceKind::Tcp;
    assert!(matches!(ad.validate(), Err(MdnsError::BadTxt(_))));
    ad.txt.clear();
    ad.port = 0;
    assert_eq!(ad.validate(), Err(MdnsError::BadRecord("port")));
    ad.port = 7000;

    let mut reg = MdnsRegistrar::new(RecordingBackend::default());
    reg.register(&ad).unwrap();
    assert_eq!(reg.register(&ad), Err(MdnsError::DuplicateRegistration));
    assert_eq!(reg.backend().registered.len(), 1);
    reg.unregister("eth0", MdnsServiceKind::Tcp, &label)
        .unwrap();
    assert_eq!(reg.backend().registered.len(), 0);
    reg.register(&ad).unwrap();
    assert_eq!(reg.backend().registered.len(), 1);
}

#[derive(Default)]
struct RecordingBackend {
    registered: Vec<String>,
}

impl MdnsBackend for RecordingBackend {
    fn register(&mut self, ad: &MdnsAdvertisement) -> Result<(), MdnsError> {
        self.registered.push(format!(
            "{}|{}|{}",
            ad.interface,
            ad.kind.service_name(),
            ad.instance_label.to_hex()
        ));
        Ok(())
    }

    fn unregister(
        &mut self,
        _interface: &str,
        _kind: MdnsServiceKind,
        _label: &InstanceLabel,
    ) -> Result<(), MdnsError> {
        self.registered.pop();
        Ok(())
    }

    fn browse(
        &mut self,
        _interface: &str,
        _now: SystemTime,
    ) -> Result<Vec<MdnsCandidate>, MdnsError> {
        Ok(Vec::new())
    }
}
