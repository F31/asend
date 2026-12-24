use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use crate::mdns::{
    validate_candidate, validate_mdns_txt, InstanceLabel, MdnsAdvertisement, MdnsBackend,
    MdnsCandidate, MdnsError, MdnsServiceKind, MDNS_Q_SERVICE, MDNS_T_SERVICE,
};

const QTYPE_PTR: u16 = 12;
const QTYPE_TXT: u16 = 16;
const QTYPE_A: u16 = 1;
const QTYPE_AAAA: u16 = 28;
const QTYPE_SRV: u16 = 33;
const CLASS_IN: u16 = 1;
const CLASS_IN_FLUSH: u16 = 0x8001;
const DNS_HEADER: usize = 12;
pub const MDNS_PORT: u16 = 5353;
pub const MDNS_MULTICAST_V4: Ipv4Addr = Ipv4Addr::new(224, 0, 0, 251);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InterfacePermission {
    Granted,
    Denied,
}

fn normalize(name: &str) -> String {
    name.trim_end_matches('.').to_ascii_lowercase()
}

fn put_u16(out: &mut Vec<u8>, value: u16) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn put_u32(out: &mut Vec<u8>, value: u32) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn encode_name(name: &str, out: &mut Vec<u8>) -> Result<(), MdnsError> {
    let trimmed = name.trim_end_matches('.');
    if trimmed.is_empty() {
        return Err(MdnsError::BadRecord("name"));
    }
    for label in trimmed.split('.') {
        if label.is_empty() || label.len() > 63 {
            return Err(MdnsError::BadRecord("name label"));
        }
        out.push(label.len() as u8);
        out.extend_from_slice(label.as_bytes());
    }
    out.push(0);
    Ok(())
}

fn start_packet(flags: u16, questions: u16, answers: u16) -> Vec<u8> {
    let mut out = Vec::new();
    put_u16(&mut out, 0);
    put_u16(&mut out, flags);
    put_u16(&mut out, questions);
    put_u16(&mut out, answers);
    put_u16(&mut out, 0);
    put_u16(&mut out, 0);
    out
}

pub fn encode_mdns_query(services: &[&str]) -> Result<Vec<u8>, MdnsError> {
    encode_mdns_query_with_known_answers(services, &[])
}

pub fn encode_mdns_query_with_known_answers(
    services: &[&str],
    known_answers: &[(&str, &str, u32)],
) -> Result<Vec<u8>, MdnsError> {
    let mut out = start_packet(0, services.len() as u16, known_answers.len() as u16);
    for service in services {
        encode_name(service, &mut out)?;
        put_u16(&mut out, QTYPE_PTR);
        put_u16(&mut out, CLASS_IN);
    }
    for (service, instance, ttl) in known_answers {
        encode_name(service, &mut out)?;
        put_u16(&mut out, QTYPE_PTR);
        put_u16(&mut out, CLASS_IN);
        put_u32(&mut out, *ttl);
        let mut body = Vec::new();
        encode_name(instance, &mut body)?;
        put_u16(&mut out, body.len() as u16);
        out.extend_from_slice(&body);
    }
    Ok(out)
}

fn encode_txt(txt: &[String], out: &mut Vec<u8>) {
    if txt.is_empty() {
        out.push(0);
        return;
    }
    for entry in txt {
        out.push(entry.len() as u8);
        out.extend_from_slice(entry.as_bytes());
    }
}

pub fn encode_mdns_advertisement(
    advertisement: &MdnsAdvertisement,
    address: IpAddr,
    ttl: u32,
) -> Result<Vec<u8>, MdnsError> {
    advertisement.validate()?;
    let service = normalize(advertisement.kind.service_name());
    let instance = format!("{}.{}", advertisement.instance_label.to_hex(), service);
    let host = normalize(&advertisement.host);
    let mut out = start_packet(0x8400, 0, 4);
    let mut record = |name: &str, rtype: u16, class: u16, body: Vec<u8>| {
        encode_name(name, &mut out)?;
        put_u16(&mut out, rtype);
        put_u16(&mut out, class);
        put_u32(&mut out, ttl);
        put_u16(&mut out, body.len() as u16);
        out.extend_from_slice(&body);
        Ok::<(), MdnsError>(())
    };
    let mut ptr_body = Vec::new();
    encode_name(&instance, &mut ptr_body)?;
    record(&service, QTYPE_PTR, CLASS_IN, ptr_body)?;
    let mut srv_body = Vec::new();
    put_u16(&mut srv_body, 0);
    put_u16(&mut srv_body, 0);
    put_u16(&mut srv_body, advertisement.port);
    encode_name(&host, &mut srv_body)?;
    record(&instance, QTYPE_SRV, CLASS_IN_FLUSH, srv_body)?;
    let mut txt_body = Vec::new();
    encode_txt(&advertisement.txt, &mut txt_body);
    record(&instance, QTYPE_TXT, CLASS_IN_FLUSH, txt_body)?;
    match address {
        IpAddr::V4(v4) => record(&host, QTYPE_A, CLASS_IN_FLUSH, v4.octets().to_vec())?,
        IpAddr::V6(v6) => record(&host, QTYPE_AAAA, CLASS_IN_FLUSH, v6.octets().to_vec())?,
    }
    Ok(out)
}

fn read_name(buf: &[u8], pos: &mut usize) -> Result<String, MdnsError> {
    let mut labels = Vec::new();
    let mut cur = *pos;
    let mut jumped = false;
    let mut hops = 0;
    loop {
        if cur >= buf.len() {
            return Err(MdnsError::BadRecord("dns name"));
        }
        let len = buf[cur];
        if len == 0 {
            cur += 1;
            if !jumped {
                *pos = cur;
            }
            break;
        }
        if len & 0xC0 == 0xC0 {
            if cur + 1 >= buf.len() {
                return Err(MdnsError::BadRecord("dns pointer"));
            }
            let offset = ((usize::from(len & 0x3f)) << 8) | usize::from(buf[cur + 1]);
            if !jumped {
                *pos = cur + 2;
                jumped = true;
            }
            hops += 1;
            if hops > 32 || offset >= buf.len() {
                return Err(MdnsError::BadRecord("dns pointer"));
            }
            cur = offset;
            continue;
        }
        let len = usize::from(len);
        if len > 63 || cur + 1 + len > buf.len() {
            return Err(MdnsError::BadRecord("dns label"));
        }
        let label = std::str::from_utf8(&buf[cur + 1..cur + 1 + len])
            .map_err(|_| MdnsError::BadRecord("dns label utf8"))?;
        labels.push(label.to_string());
        cur += 1 + len;
        if !jumped {
            *pos = cur;
        }
    }
    if labels.is_empty() {
        return Err(MdnsError::BadRecord("empty dns name"));
    }
    Ok(normalize(&labels.join(".")))
}

pub fn decode_mdns_query_names(packet: &[u8]) -> Result<Vec<String>, MdnsError> {
    if packet.len() < DNS_HEADER {
        return Err(MdnsError::BadRecord("dns header"));
    }
    let qd = u16::from_be_bytes([packet[4], packet[5]]) as usize;
    let mut pos = DNS_HEADER;
    let mut names = Vec::with_capacity(qd);
    for _ in 0..qd {
        let name = read_name(packet, &mut pos)?;
        if pos + 4 > packet.len() {
            return Err(MdnsError::BadRecord("dns question"));
        }
        pos += 4;
        names.push(name);
    }
    Ok(names)
}

struct ParsedRecord {
    name: String,
    rtype: u16,
    ttl: u32,
    body: Vec<u8>,
}

fn decode_records(packet: &[u8]) -> Result<Vec<ParsedRecord>, MdnsError> {
    if packet.len() < DNS_HEADER {
        return Err(MdnsError::BadRecord("dns header"));
    }
    let qd = u16::from_be_bytes([packet[4], packet[5]]) as usize;
    let an = u16::from_be_bytes([packet[6], packet[7]]) as usize;
    let mut pos = DNS_HEADER;
    for _ in 0..qd {
        read_name(packet, &mut pos)?;
        if pos + 4 > packet.len() {
            return Err(MdnsError::BadRecord("dns question"));
        }
        pos += 4;
    }
    let mut records = Vec::with_capacity(an);
    for _ in 0..an {
        let name = read_name(packet, &mut pos)?;
        if pos + 10 > packet.len() {
            return Err(MdnsError::BadRecord("dns record"));
        }
        let rtype = u16::from_be_bytes([packet[pos], packet[pos + 1]]);
        let ttl = u32::from_be_bytes([
            packet[pos + 4],
            packet[pos + 5],
            packet[pos + 6],
            packet[pos + 7],
        ]);
        let rdlen = u16::from_be_bytes([packet[pos + 8], packet[pos + 9]]) as usize;
        pos += 10;
        if pos + rdlen > packet.len() {
            return Err(MdnsError::BadRecord("dns rdata"));
        }
        let body = packet[pos..pos + rdlen].to_vec();
        pos += rdlen;
        records.push(ParsedRecord {
            name,
            rtype,
            ttl,
            body,
        });
    }
    Ok(records)
}

fn parse_candidates(
    packet: &[u8],
    interface: &str,
    observed_at: SystemTime,
) -> Result<Vec<MdnsCandidate>, MdnsError> {
    let records = decode_records(packet)?;
    let mut ptrs = Vec::new();
    let mut srvs: HashMap<String, (u16, String, u32)> = HashMap::new();
    let mut txts: HashMap<String, (Vec<String>, u32)> = HashMap::new();
    let mut addrs: HashMap<String, (IpAddr, u32)> = HashMap::new();
    for record in records {
        match record.rtype {
            QTYPE_PTR => {
                let mut pos = 0;
                if let Ok(target) = read_name(&record.body, &mut pos) {
                    ptrs.push((record.name.clone(), target, record.ttl));
                }
            }
            QTYPE_SRV => {
                let mut target = String::new();
                if record.body.len() >= 6 {
                    let port = u16::from_be_bytes([record.body[4], record.body[5]]);
                    let mut pos = 6;
                    if let Ok(name) = read_name(&record.body, &mut pos) {
                        target = name;
                    }
                    if !target.is_empty() {
                        srvs.insert(record.name.clone(), (port, target, record.ttl));
                    }
                }
            }
            QTYPE_TXT => {
                let mut entries = Vec::new();
                if record.body != [0] {
                    let mut pos = 0;
                    while pos < record.body.len() {
                        let len = usize::from(record.body[pos]);
                        pos += 1;
                        if pos + len > record.body.len() {
                            break;
                        }
                        if let Ok(text) = std::str::from_utf8(&record.body[pos..pos + len]) {
                            entries.push(text.to_string());
                        }
                        pos += len;
                    }
                }
                txts.insert(record.name.clone(), (entries, record.ttl));
            }
            QTYPE_A if record.body.len() == 4 => {
                let addr = IpAddr::V4(Ipv4Addr::new(
                    record.body[0],
                    record.body[1],
                    record.body[2],
                    record.body[3],
                ));
                addrs.insert(record.name.clone(), (addr, record.ttl));
            }
            QTYPE_AAAA if record.body.len() == 16 => {
                let mut octets = [0u8; 16];
                octets.copy_from_slice(&record.body);
                addrs.insert(
                    record.name.clone(),
                    (IpAddr::V6(Ipv6Addr::from(octets)), record.ttl),
                );
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    for (service, instance, ptr_ttl) in ptrs {
        let kind = if service == normalize(MDNS_Q_SERVICE) {
            MdnsServiceKind::Q
        } else if service == normalize(MDNS_T_SERVICE) {
            MdnsServiceKind::Tcp
        } else {
            continue;
        };
        let Some((port, host, srv_ttl)) = srvs.get(&instance) else {
            continue;
        };
        let Some((addr, addr_ttl)) = addrs.get(host) else {
            continue;
        };
        let (txt, txt_ttl) = txts
            .get(&instance)
            .cloned()
            .unwrap_or_else(|| (Vec::new(), ptr_ttl));
        let txt_refs: Vec<&str> = txt.iter().map(String::as_str).collect();
        if validate_mdns_txt(kind, &txt_refs).is_err() {
            continue;
        }
        let label_text = instance.split('.').next().unwrap_or_default();
        let Ok(label) = InstanceLabel::parse(label_text) else {
            continue;
        };
        let ttl = Duration::from_secs(u64::from(ptr_ttl.min(*srv_ttl).min(txt_ttl).min(*addr_ttl)));
        let candidate = MdnsCandidate {
            interface: interface.to_string(),
            address: *addr,
            scope_id: None,
            port: *port,
            kind,
            instance_label: label,
            txt,
            ttl,
        };
        if validate_candidate(&candidate).is_ok() {
            out.push(candidate);
        }
    }
    let _ = observed_at;
    Ok(out)
}

pub fn decode_mdns_candidates(
    packet: &[u8],
    interface: &str,
    observed_at: SystemTime,
) -> Result<Vec<MdnsCandidate>, MdnsError> {
    parse_candidates(packet, interface, observed_at)
}

pub fn decode_mdns_known_answers(packet: &[u8]) -> Result<Vec<(String, String, u32)>, MdnsError> {
    let records = decode_records(packet)?;
    let mut out = Vec::new();
    for record in records {
        if record.rtype == QTYPE_PTR {
            let mut pos = 0;
            if let Ok(target) = read_name(&record.body, &mut pos) {
                out.push((record.name, target, record.ttl));
            }
        }
    }
    Ok(out)
}

pub struct UdpMdnsBackend {
    socket: UdpSocket,
    interface: String,
    peer: SocketAddr,
    local_address: IpAddr,
    host: String,
    timeout: Duration,
    registered: HashMap<(MdnsServiceKind, InstanceLabel), MdnsAdvertisement>,
}

impl UdpMdnsBackend {
    pub fn new(
        socket: UdpSocket,
        interface: &str,
        peer: SocketAddr,
        local_address: IpAddr,
        host: &str,
    ) -> Result<Self, MdnsError> {
        Self::new_authorized(
            socket,
            interface,
            peer,
            local_address,
            host,
            InterfacePermission::Granted,
        )
    }

    pub fn new_authorized(
        socket: UdpSocket,
        interface: &str,
        peer: SocketAddr,
        local_address: IpAddr,
        host: &str,
        permission: InterfacePermission,
    ) -> Result<Self, MdnsError> {
        if permission != InterfacePermission::Granted {
            return Err(MdnsError::UnauthorizedInterface);
        }
        if interface.is_empty() {
            return Err(MdnsError::BadRecord("interface"));
        }
        if normalize(host).is_empty() {
            return Err(MdnsError::BadRecord("host"));
        }
        Ok(Self {
            socket,
            interface: interface.to_string(),
            peer,
            local_address,
            host: host.to_string(),
            timeout: Duration::from_millis(250),
            registered: HashMap::new(),
        })
    }

    pub fn bind_multicast_v4(
        interface_addr: Ipv4Addr,
        interface: &str,
        host: &str,
        permission: InterfacePermission,
    ) -> Result<Self, MdnsError> {
        Self::bind_multicast_v4_on(
            SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), MDNS_PORT),
            MDNS_MULTICAST_V4,
            interface_addr,
            interface,
            host,
            permission,
        )
    }

    pub fn bind_multicast_v4_on(
        bind_addr: SocketAddr,
        group: Ipv4Addr,
        interface_addr: Ipv4Addr,
        interface: &str,
        host: &str,
        permission: InterfacePermission,
    ) -> Result<Self, MdnsError> {
        if permission != InterfacePermission::Granted {
            return Err(MdnsError::UnauthorizedInterface);
        }
        let socket = UdpSocket::bind(bind_addr).map_err(|e| MdnsError::Backend(e.to_string()))?;
        let local = socket
            .local_addr()
            .map_err(|e| MdnsError::Backend(e.to_string()))?;
        let local_ip = match local.ip() {
            IpAddr::V4(v4) if !v4.is_unspecified() => IpAddr::V4(v4),
            _ => IpAddr::V4(interface_addr),
        };
        let backend = Self::new_authorized(
            socket,
            interface,
            SocketAddr::new(IpAddr::V4(group), MDNS_PORT),
            local_ip,
            host,
            permission,
        )?;
        backend.join_multicast_v4(group, interface_addr)?;
        Ok(backend)
    }

    pub fn local_addr(&self) -> Result<SocketAddr, MdnsError> {
        self.socket
            .local_addr()
            .map_err(|e| MdnsError::Backend(e.to_string()))
    }

    pub fn join_multicast_v4(&self, group: Ipv4Addr, interface: Ipv4Addr) -> Result<(), MdnsError> {
        self.socket
            .join_multicast_v4(&group, &interface)
            .map_err(|e| MdnsError::Backend(e.to_string()))
    }

    pub fn join_multicast_v6(&self, group: Ipv6Addr, interface: u32) -> Result<(), MdnsError> {
        self.socket
            .join_multicast_v6(&group, interface)
            .map_err(|e| MdnsError::Backend(e.to_string()))
    }

    pub fn set_timeout(&mut self, timeout: Duration) {
        self.timeout = timeout;
    }

    pub fn conflict_check(
        &self,
        advertisement: &MdnsAdvertisement,
        timeout: Duration,
    ) -> Result<bool, MdnsError> {
        advertisement.validate()?;
        if advertisement.interface != self.interface {
            return Err(MdnsError::BadRecord("interface"));
        }
        let packet = encode_mdns_query(&[advertisement.kind.service_name()])?;
        self.socket
            .send_to(&packet, self.peer)
            .map_err(|e| MdnsError::Backend(e.to_string()))?;
        self.socket
            .set_read_timeout(Some(timeout))
            .map_err(|e| MdnsError::Backend(e.to_string()))?;
        let mut buf = [0u8; 1500];
        loop {
            match self.socket.recv_from(&mut buf) {
                Ok((n, _)) => {
                    if let Ok(candidates) =
                        parse_candidates(&buf[..n], &self.interface, SystemTime::now())
                    {
                        for candidate in candidates {
                            if candidate.instance_label == advertisement.instance_label
                                && (candidate.port != advertisement.port
                                    || candidate.address != self.local_address)
                            {
                                return Ok(true);
                            }
                        }
                    }
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return Ok(false);
                }
                Err(error) => return Err(MdnsError::Backend(error.to_string())),
            }
        }
    }

    pub fn register_with_conflict_check(
        &mut self,
        advertisement: &MdnsAdvertisement,
        timeout: Duration,
    ) -> Result<(), MdnsError> {
        advertisement.validate()?;
        if advertisement.interface != self.interface {
            return Err(MdnsError::BadRecord("interface"));
        }
        let key = (advertisement.kind, advertisement.instance_label);
        if self.registered.contains_key(&key) {
            return Err(MdnsError::DuplicateRegistration);
        }
        if self.conflict_check(advertisement, timeout)? {
            return Err(MdnsError::Conflict);
        }
        self.register(advertisement)
    }

    pub fn respond_query(
        &self,
        packet: &[u8],
        src: SocketAddr,
        interface: &str,
    ) -> Result<usize, MdnsError> {
        if interface != self.interface {
            return Err(MdnsError::BadRecord("interface"));
        }
        if packet.len() < DNS_HEADER || packet[2] & 0x80 != 0 {
            return Ok(0);
        }
        let services = decode_mdns_query_names(packet)?;
        let known = decode_mdns_known_answers(packet)?;
        let mut sent = 0;
        for ad in self.registered.values() {
            let service = normalize(ad.kind.service_name());
            if !services.iter().any(|name| name == &service) {
                continue;
            }
            let instance = format!("{}.{}", ad.instance_label.to_hex(), service);
            let ad_ttl = ad.ttl.as_secs();
            let suppressed = known.iter().any(|(service, known_instance, ttl)| {
                service == &normalize(ad.kind.service_name())
                    && known_instance == &instance
                    && u128::from(*ttl) * 2 > u128::from(ad_ttl)
            });
            if suppressed {
                continue;
            }
            let ttl = ad_ttl.min(u64::from(u32::MAX)) as u32;
            let response = encode_mdns_advertisement(ad, self.local_address, ttl)?;
            self.socket
                .send_to(&response, src)
                .map_err(|e| MdnsError::Backend(e.to_string()))?;
            sent += 1;
        }
        Ok(sent)
    }

    pub fn serve_loop(
        &self,
        stop: Arc<AtomicBool>,
        poll_timeout: Duration,
    ) -> Result<usize, MdnsError> {
        self.socket
            .set_read_timeout(Some(poll_timeout))
            .map_err(|e| MdnsError::Backend(e.to_string()))?;
        let mut buf = [0u8; 1500];
        let mut answered = 0usize;
        loop {
            if stop.load(Ordering::Relaxed) {
                break;
            }
            match self.socket.recv_from(&mut buf) {
                Ok((n, src)) => {
                    answered += self.respond_query(&buf[..n], src, &self.interface)?;
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(error) => return Err(MdnsError::Backend(error.to_string())),
            }
        }
        Ok(answered)
    }

    pub fn respond_once(&self, timeout: Duration) -> Result<bool, MdnsError> {
        self.socket
            .set_read_timeout(Some(timeout))
            .map_err(|e| MdnsError::Backend(e.to_string()))?;
        let mut buf = [0u8; 1500];
        match self.socket.recv_from(&mut buf) {
            Ok((n, src)) => Ok(self.respond_query(&buf[..n], src, &self.interface)? > 0),
            Err(error)
                if matches!(
                    error.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) =>
            {
                Ok(false)
            }
            Err(error) => Err(MdnsError::Backend(error.to_string())),
        }
    }
}

impl MdnsBackend for UdpMdnsBackend {
    fn register(&mut self, advertisement: &MdnsAdvertisement) -> Result<(), MdnsError> {
        advertisement.validate()?;
        if advertisement.interface != self.interface {
            return Err(MdnsError::BadRecord("interface"));
        }
        let mut ad = advertisement.clone();
        ad.host = self.host.clone();
        let key = (ad.kind, ad.instance_label);
        if self.registered.contains_key(&key) {
            return Err(MdnsError::DuplicateRegistration);
        }
        let packet = encode_mdns_advertisement(
            &ad,
            self.local_address,
            ad.ttl.as_secs().min(u64::from(u32::MAX)) as u32,
        )?;
        self.socket
            .send_to(&packet, self.peer)
            .map_err(|e| MdnsError::Backend(e.to_string()))?;
        self.registered.insert(key, ad);
        Ok(())
    }

    fn unregister(
        &mut self,
        interface: &str,
        kind: MdnsServiceKind,
        label: &InstanceLabel,
    ) -> Result<(), MdnsError> {
        if interface != self.interface {
            return Err(MdnsError::BadRecord("interface"));
        }
        let key = (kind, *label);
        let Some(ad) = self.registered.remove(&key) else {
            return Err(MdnsError::BadRecord("unregistered"));
        };
        let packet = encode_mdns_advertisement(&ad, self.local_address, 0)?;
        self.socket
            .send_to(&packet, self.peer)
            .map_err(|e| MdnsError::Backend(e.to_string()))?;
        Ok(())
    }

    fn browse(
        &mut self,
        interface: &str,
        now: SystemTime,
    ) -> Result<Vec<MdnsCandidate>, MdnsError> {
        if interface != self.interface {
            return Err(MdnsError::BadRecord("interface"));
        }
        let packet = encode_mdns_query(&[MDNS_T_SERVICE, MDNS_Q_SERVICE])?;
        self.socket
            .send_to(&packet, self.peer)
            .map_err(|e| MdnsError::Backend(e.to_string()))?;
        self.socket
            .set_read_timeout(Some(self.timeout))
            .map_err(|e| MdnsError::Backend(e.to_string()))?;
        let mut buf = [0u8; 1500];
        let mut out = Vec::new();
        loop {
            match self.socket.recv_from(&mut buf) {
                Ok((n, _)) => {
                    if let Ok(mut candidates) = parse_candidates(&buf[..n], &self.interface, now) {
                        out.append(&mut candidates);
                    }
                }
                Err(error)
                    if matches!(
                        error.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    break;
                }
                Err(error) => return Err(MdnsError::Backend(error.to_string())),
            }
        }
        Ok(out)
    }
}
