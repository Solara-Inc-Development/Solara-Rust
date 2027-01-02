//! Velocity/Paper/Vanilla server-side differential parity & fuzzing tests (`server-protocol`).

use hmac::{Hmac, Mac};
use server_protocol::buf::{PacketReader, PacketWriter};
use server_protocol::config_play::{
    KnownPack, decode_select_known_packs, encode_brand_payload, encode_enabled_features,
    encode_registry_data_known, encode_select_known_packs, encode_update_tags,
};
use server_protocol::error::ProtocolError;
use server_protocol::velocity::{
    VELOCITY_MAX_SUPPORTED_VERSION, VELOCITY_PLAYER_INFO_CHANNEL, verify_velocity_player_info,
};
use server_protocol::{MINECRAFT_VERSION, survival};
use sha2::Sha256;
use uuid::Uuid;

type HmacSha256 = Hmac<Sha256>;

struct FuzzRng(u64);

impl FuzzRng {
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    fn next_bytes(&mut self, max_len: usize) -> Vec<u8> {
        let len = (self.next_u64() as usize) % (max_len + 1);
        let mut out = Vec::with_capacity(len);
        for _ in 0..len {
            out.push((self.next_u64() & 0xFF) as u8);
        }
        out
    }
}

fn sign_velocity(secret: &[u8], body: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(secret).expect("hmac key");
    mac.update(body);
    let sig = mac.finalize().into_bytes();
    let mut out = Vec::with_capacity(32 + body.len());
    out.extend_from_slice(&sig);
    out.extend_from_slice(body);
    out
}

#[test]
fn velocity_modern_forwarding_versions_1_to_4_parity_and_fuzz() {
    assert_eq!(VELOCITY_PLAYER_INFO_CHANNEL, "velocity:player_info");
    assert_eq!(VELOCITY_MAX_SUPPORTED_VERSION, 4);

    let secret = b"solara-velocity-forwarding-secret-v4";
    let uid = Uuid::new_v4();

    // All supported Velocity modern versions 1..=4
    for version in 1..=4 {
        let mut body = PacketWriter::new();
        body.write_varint(version);
        body.write_string("203.0.113.99");
        body.write_uuid(uid);
        body.write_string("SolaraUser");
        body.write_varint(2);
        body.write_string("textures");
        body.write_string("base64-skin");
        body.write_bool(true);
        body.write_string("mojang-signature");
        body.write_string("locale");
        body.write_string("en_US");
        body.write_bool(false);

        let wire = sign_velocity(secret, body.as_slice());
        let parsed = verify_velocity_player_info(&wire, secret).expect("valid velocity payload");
        assert_eq!(parsed.version, version);
        assert_eq!(parsed.client_address, "203.0.113.99");
        assert_eq!(parsed.uuid, uid);
        assert_eq!(parsed.username, "SolaraUser");
        assert_eq!(parsed.properties.len(), 2);
        assert_eq!(
            parsed.properties[0].signature.as_deref(),
            Some("mojang-signature")
        );
        assert_eq!(parsed.properties[1].signature, None);

        // Wrong secret must fail HMAC verification
        assert!(matches!(
            verify_velocity_player_info(&wire, b"wrong-secret"),
            Err(ProtocolError::InvalidVelocitySignature)
        ));

        // Flip any byte -> must fail HMAC verification
        let mut tampered = wire.clone();
        tampered[version as usize] ^= 0x01;
        assert!(matches!(
            verify_velocity_player_info(&tampered, secret),
            Err(ProtocolError::InvalidVelocitySignature)
        ));
    }

    // Unsupported Velocity forwarding versions rejected
    for bad_ver in [0, 5, -1, 99] {
        let mut body = PacketWriter::new();
        body.write_varint(bad_ver);
        body.write_string("127.0.0.1");
        body.write_uuid(uid);
        body.write_string("BadVer");
        body.write_varint(0);
        let wire = sign_velocity(secret, body.as_slice());
        assert!(matches!(
            verify_velocity_player_info(&wire, secret),
            Err(ProtocolError::UnsupportedVelocityVersion(v)) if v == bad_ver
        ));
    }

    // Truncated < 32 bytes rejected
    assert!(matches!(
        verify_velocity_player_info(&[0u8; 31], secret),
        Err(ProtocolError::UnexpectedEof { .. })
    ));

    // Fuzz signed AND unsigned payloads: never panic
    let mut rng = FuzzRng(0x00A1_B2C3_D4E5_F607);
    for _ in 0..2_500 {
        let raw = rng.next_bytes(96);
        let _ = verify_velocity_player_info(&raw, secret);
        let signed = sign_velocity(secret, &raw);
        let _ = verify_velocity_player_info(&signed, secret);
    }
}

#[test]
fn configuration_brand_known_packs_and_tags_parity() {
    let core = KnownPack::vanilla_core();
    assert_eq!(core.namespace, "minecraft");
    assert_eq!(core.id, "core");
    assert_eq!(core.version, MINECRAFT_VERSION);

    let brand = encode_brand_payload("Solara-Server");
    let mut br = PacketReader::new(&brand);
    assert_eq!(br.read_string(64).expect("channel"), "minecraft:brand");
    assert_eq!(br.read_string(64).expect("brand"), "Solara-Server");
    br.ensure_empty().expect("empty");

    let features = encode_enabled_features(&["minecraft:vanilla"]);
    let mut fr = PacketReader::new(&features);
    assert_eq!(fr.read_varint().expect("count"), 1);
    assert_eq!(fr.read_string(64).expect("feature"), "minecraft:vanilla");
    fr.ensure_empty().expect("empty");

    let packs = vec![
        core.clone(),
        KnownPack {
            namespace: "solara".into(),
            id: "ext".into(),
            version: "0.1.0".into(),
        },
    ];
    let encoded_packs = encode_select_known_packs(&packs);
    let mut pr = PacketReader::new(&encoded_packs);
    assert_eq!(decode_select_known_packs(&mut pr).expect("packs"), packs);
    pr.ensure_empty().expect("empty");

    // Registry data known-pack encoding check
    let reg = encode_registry_data_known("minecraft:worldgen/biome", &["minecraft:plains"]);
    let mut rr = PacketReader::new(&reg);
    assert_eq!(rr.read_string(64).expect("reg"), "minecraft:worldgen/biome");
    assert_eq!(rr.read_varint().expect("count"), 1);
    assert_eq!(rr.read_string(64).expect("entry"), "minecraft:plains");
    assert!(!rr.read_bool().expect("opt nbt false"));
    rr.ensure_empty().expect("empty");

    // Generated update tags sanity check
    let tags = encode_update_tags(server_protocol::generated_registries::VANILLA_NETWORK_TAGS);
    assert!(!tags.is_empty());
    let mut tr = PacketReader::new(&tags);
    assert!(tr.read_varint().expect("registry count") > 0);

    // MC 26.4.1 survival wire sanity (SET_TIME WorldClock, SET_EXPERIENCE, BOSS_EVENT)
    let time_pkt = survival::encode_set_time_26_3(1200, 6000, 1.0);
    assert!(time_pkt.len() >= 16);
    let xp_pkt = survival::encode_set_experience(0.5, 10, 160);
    let mut xr = PacketReader::new(&xp_pkt);
    assert!((xr.read_f32().expect("prog") - 0.5).abs() < 1e-6);
    assert_eq!(xr.read_varint().expect("lvl"), 10);
    assert_eq!(xr.read_varint().expect("tot"), 160);
    xr.ensure_empty().expect("empty");

    // Fuzz known packs decoder
    let mut rng = FuzzRng(0xCAFE_0102_0304_0506);
    for _ in 0..2_000 {
        let raw = rng.next_bytes(64);
        let _ = decode_select_known_packs(&mut PacketReader::new(&raw));
    }
}
