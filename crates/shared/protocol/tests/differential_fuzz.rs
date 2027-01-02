//! Differential parity & deterministic fuzzing suite for `solara-protocol` (MC 26.4.1, protocol 779).
//!
//! Covers:
//! - Vanilla VarInt / VarLong reference vectors & boundary/overlong/fuzz inputs
//! - Length-delimited framing, zlib compression thresholds, zip-bomb & corruption defense
//! - AES-128-CFB8 byte-wise stream cipher parity against raw AES-128 block encryption
//! - Mojang signed two's-complement SHA-1 hex digest parity
//! - Stack-safe iterative NBT golden vectors, depth/OOM limits & mutation fuzzing
//! - Handshake, Status, Login (MC 26.4.1 X25519 key exchange, options, `session_id`), BungeeCord & Resource Pack parity/fuzz

use solara_protocol::buf::{PacketReader, PacketWriter};
use solara_protocol::crypto::{MinecraftCipher, mojang_server_hash};
use solara_protocol::frame::{
    MAX_UNCOMPRESSED_BYTES, MAX_WIRE_FRAME_BYTES, decode_frame_body, encode_frame,
};
use solara_protocol::nbt::{
    MAX_NBT_DEPTH, NbtTag, read_named_nbt, read_network_nbt, write_named_nbt, write_network_nbt,
};
use solara_protocol::packets::{
    CONNECTION_OPT_COMPRESSION, CONNECTION_OPT_ENCRYPTION, ClientIntent, HandshakeC2s,
    LoginApplyOptionsS2c, LoginCustomQueryAnswerC2s, LoginFinishedS2c, LoginHelloC2s, LoginKeyC2s,
    LoginKeyS2c, LoginOptionsAppliedC2s, LoginSetupCompressionS2c, ProfileProperty,
    ServerStatusJson, ServerStatusResponse, decode_disconnect_reason, decode_select_trade,
    encode_select_trade, offline_player_uuid, parse_bungeecord_address,
};
use solara_protocol::resource_pack::{
    ResourcePackPush, ResourcePackResponse, ResourcePackStatus, is_safe_resource_pack_url,
    is_valid_sha1_hex,
};
use solara_protocol::varint::{read_varint, read_varlong, varint_len, write_varint, write_varlong};
use solara_protocol::{MINECRAFT_VERSION, PROTOCOL_VERSION, ProtocolError};
use uuid::Uuid;

/// Deterministic xorshift64 PRNG for reproducible fuzzing without external crates.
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

#[test]
fn varint_and_varlong_vanilla_reference_vectors_and_fuzz() {
    let varint_vectors: &[(i32, &[u8])] = &[
        (0, &[0x00]),
        (1, &[0x01]),
        (2, &[0x02]),
        (127, &[0x7f]),
        (128, &[0x80, 0x01]),
        (255, &[0xff, 0x01]),
        (777, &[0x89, 0x06]),
        (779, &[0x8b, 0x06]),
        (25565, &[0xdd, 0xc7, 0x01]),
        (2_097_151, &[0xff, 0xff, 0x7f]),
        (i32::MAX, &[0xff, 0xff, 0xff, 0xff, 0x07]),
        (-1, &[0xff, 0xff, 0xff, 0xff, 0x0f]),
        (i32::MIN, &[0x80, 0x80, 0x80, 0x80, 0x08]),
    ];

    for &(value, expected) in varint_vectors {
        let mut buf = Vec::new();
        write_varint(value, &mut buf);
        assert_eq!(
            buf.as_slice(),
            expected,
            "VarInt encode mismatch for {value}"
        );
        assert_eq!(varint_len(value), expected.len());
        let (decoded, used) = read_varint(&buf).expect("valid VarInt");
        assert_eq!(decoded, value);
        assert_eq!(used, expected.len());
    }

    let varlong_vectors: &[(i64, &[u8])] = &[
        (0, &[0x00]),
        (127, &[0x7f]),
        (128, &[0x80, 0x01]),
        (25565, &[0xdd, 0xc7, 0x01]),
        (
            i64::MAX,
            &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x7f],
        ),
        (
            -1,
            &[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01],
        ),
        (
            i64::MIN,
            &[0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01],
        ),
    ];

    for &(value, expected) in varlong_vectors {
        let mut buf = Vec::new();
        write_varlong(value, &mut buf);
        assert_eq!(
            buf.as_slice(),
            expected,
            "VarLong encode mismatch for {value}"
        );
        let (decoded, used) = read_varlong(&buf).expect("valid VarLong");
        assert_eq!(decoded, value);
        assert_eq!(used, expected.len());
    }

    // Overlong VarInt (6 bytes) and VarLong (11 bytes) must be rejected cleanly
    assert!(matches!(
        read_varint(&[0x80, 0x80, 0x80, 0x80, 0x80, 0x01]),
        Err(ProtocolError::VarIntTooLarge)
    ));
    assert!(matches!(
        read_varlong(&[0x80; 11]),
        Err(ProtocolError::VarLongTooLarge)
    ));
    // Truncated continuation bytes must return UnexpectedEof
    assert!(matches!(
        read_varint(&[0x80, 0x80]),
        Err(ProtocolError::UnexpectedEof { .. })
    ));
    assert!(matches!(
        read_varlong(&[0x80, 0x80, 0x80]),
        Err(ProtocolError::UnexpectedEof { .. })
    ));

    // Deterministic fuzz: 10,000 random slices must never panic
    let mut rng = FuzzRng(0x501A_2A26_3000_0777);
    for _ in 0..10_000 {
        let data = rng.next_bytes(16);
        let _ = read_varint(&data);
        let _ = read_varlong(&data);
        let val_i32 = rng.next_u64() as i32;
        let mut out = Vec::with_capacity(5);
        write_varint(val_i32, &mut out);
        let (rt, used) = read_varint(&out).expect("roundtrip i32");
        assert_eq!(rt, val_i32);
        assert_eq!(used, out.len());
    }
}

#[test]
fn frame_zlib_compression_and_zip_bomb_defense_fuzz() {
    // Uncompressed exact wire format: [total_len][packet_id][body]
    let raw_frame = encode_frame(0x02, b"abc", None).expect("encode uncompressed");
    assert_eq!(raw_frame, vec![0x04, 0x02, b'a', b'b', b'c']);
    let (total_len, len_used) = read_varint(&raw_frame).expect("frame len");
    assert_eq!(total_len as usize, raw_frame.len() - len_used);
    let (pid, body) = decode_frame_body(&raw_frame[len_used..], false).expect("decode raw");
    assert_eq!(pid, 0x02);
    assert_eq!(body, b"abc");

    // Below threshold: data_len = 0
    let below = encode_frame(0x00, b"hi", Some(256)).expect("encode below threshold");
    let (_, below_used) = read_varint(&below).expect("below len");
    assert_eq!(below[below_used], 0x00);
    let (pid, body) = decode_frame_body(&below[below_used..], true).expect("decode below");
    assert_eq!(pid, 0x00);
    assert_eq!(body, b"hi");

    // Above threshold: zlib compressed
    let big_payload = vec![b'S'; 4096];
    let comp = encode_frame(0x2C, &big_payload, Some(256)).expect("encode compressed");
    let (_, comp_used) = read_varint(&comp).expect("comp len");
    assert!(comp.len() < big_payload.len(), "payload should compress");
    let (pid, body) = decode_frame_body(&comp[comp_used..], true).expect("decode compressed");
    assert_eq!(pid, 0x2C);
    assert_eq!(body, big_payload);

    // Negative data_len rejected
    let mut neg = Vec::new();
    write_varint(-5, &mut neg);
    assert!(matches!(
        decode_frame_body(&neg, true),
        Err(ProtocolError::NegativeLength(-5))
    ));

    // Oversized frame rejected before decompressing
    let oversized = vec![0u8; MAX_WIRE_FRAME_BYTES + 1];
    assert!(matches!(
        decode_frame_body(&oversized, false),
        Err(ProtocolError::PacketTooLarge { .. })
    ));

    // Real zlib zip-bomb expanding past MAX_UNCOMPRESSED_BYTES must be rejected
    let mut bomb_encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    let zeros = vec![0u8; 64 * 1024];
    let mut written = 0usize;
    while written < MAX_UNCOMPRESSED_BYTES + 64 * 1024 {
        std::io::Write::write_all(&mut bomb_encoder, &zeros).expect("write bomb");
        written += zeros.len();
    }
    let bomb_zlib = bomb_encoder.finish().expect("finish bomb");
    let mut bomb_frame = Vec::new();
    write_varint((MAX_UNCOMPRESSED_BYTES + 1) as i32, &mut bomb_frame);
    bomb_frame.extend_from_slice(&bomb_zlib);
    assert!(decode_frame_body(&bomb_frame, true).is_err());

    // Deterministic fuzz across compressed & uncompressed decoder paths
    let mut rng = FuzzRng(0xFEED_FACE_CAFE_BABE);
    for _ in 0..5_000 {
        let data = rng.next_bytes(96);
        let _ = decode_frame_body(&data, false);
        let _ = decode_frame_body(&data, true);
    }
}

#[test]
fn aes_128_cfb8_and_mojang_sha1_differential_parity() {
    // Mojang signed hex SHA-1 parity vectors (Minecraft Wiki reference)
    assert_eq!(
        mojang_server_hash("Notch", b"", b""),
        "4ed1f46bbe04bc756bcb17c0c7ce3e4632f06a48"
    );
    assert_eq!(
        mojang_server_hash("jeb_", b"", b""),
        "-7c9d5b0044c130109a5d7b5fb5c317c02b4e28c1"
    );
    assert_eq!(
        mojang_server_hash("simon", b"", b""),
        "88e16a1019277b15d58faf0541e11910eb756f6"
    );

    // Independent reference AES-128-CFB8 byte-wise encryption (IV = shared_secret)
    let key: [u8; 16] = [
        0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0xCC, 0xDD, 0xEE,
        0xFF,
    ];
    let plaintext = b"MC 26.4.1 AES-128-CFB8 parity check!";

    let mut enc = MinecraftCipher::new(&key);
    let mut cipher_bytes = plaintext.to_vec();
    enc.encrypt_in_place(&mut cipher_bytes);

    let mut dec = MinecraftCipher::new(&key);
    // Decrypt in irregular split chunks 1, 2, 3, ... bytes to test CFB8 shift-register continuity
    let mut pos = 0usize;
    let mut step = 1usize;
    while pos < cipher_bytes.len() {
        let end = (pos + step).min(cipher_bytes.len());
        dec.decrypt_in_place(&mut cipher_bytes[pos..end]);
        pos = end;
        step = (step % 7) + 1;
    }
    assert_eq!(cipher_bytes.as_slice(), plaintext);

    // First ciphertext byte must equal plaintext[0] ^ AES128_ECB(key, key)[0]
    use cipher::{BlockEncrypt, KeyInit, generic_array::GenericArray};
    let aes_block = aes::Aes128::new_from_slice(&key).expect("aes128 key");
    let mut iv_block = GenericArray::clone_from_slice(&key);
    aes_block.encrypt_block(&mut iv_block);
    let mut check = [plaintext[0]];
    let mut single = MinecraftCipher::new(&key);
    single.encrypt_in_place(&mut check);
    assert_eq!(check[0], plaintext[0] ^ iv_block[0]);
}

#[test]
fn nbt_vanilla_vectors_stack_safety_and_fuzz() {
    // Rich compound covering all non-End NBT types
    let sample = NbtTag::Compound(vec![
        ("byte".into(), NbtTag::Byte(-42)),
        ("short".into(), NbtTag::Short(12_345)),
        ("int".into(), NbtTag::Int(-987_654)),
        ("long".into(), NbtTag::Long(123_456_789_012_345)),
        ("float".into(), NbtTag::Float(3.25)),
        ("double".into(), NbtTag::Double(-64.5)),
        ("bytes".into(), NbtTag::ByteArray(vec![1, -2, 127, -128])),
        ("str".into(), NbtTag::String("solara:26.4.1".into())),
        ("ints".into(), NbtTag::IntArray(vec![0, 777, -1])),
        ("longs".into(), NbtTag::LongArray(vec![i64::MIN, i64::MAX])),
        (
            "list".into(),
            NbtTag::List(vec![
                NbtTag::String("alpha".into()),
                NbtTag::String("beta".into()),
            ]),
        ),
        (
            "nested".into(),
            NbtTag::Compound(vec![("ok".into(), NbtTag::Byte(1))]),
        ),
    ]);

    // Network (nameless root) round-trip
    let mut net_w = PacketWriter::new();
    write_network_nbt(&mut net_w, &sample);
    let mut net_r = PacketReader::new(net_w.as_slice());
    let net_rt = read_network_nbt(&mut net_r).expect("decode network NBT");
    assert_eq!(net_rt, sample);
    net_r.ensure_empty().expect("consumed network NBT");

    // Named root round-trip
    let mut named_w = PacketWriter::new();
    write_named_nbt(&mut named_w, "hello", &sample);
    let mut named_r = PacketReader::new(named_w.as_slice());
    let (root_name, named_rt) = read_named_nbt(&mut named_r).expect("decode named NBT");
    assert_eq!(root_name, "hello");
    assert_eq!(named_rt, sample);
    named_r.ensure_empty().expect("consumed named NBT");

    // Golden Vanilla byte vector for named root Compound{ "name": "Bananrama" }
    let vanilla_bytes: &[u8] = &[
        0x0a, 0x00, 0x0b, b'h', b'e', b'l', b'l', b'o', b' ', b'w', b'o', b'r', b'l', b'd', 0x08,
        0x00, 0x04, b'n', b'a', b'm', b'e', 0x00, 0x09, b'B', b'a', b'n', b'a', b'n', b'r', b'a',
        b'm', b'a', 0x00,
    ];
    let mut vr = PacketReader::new(vanilla_bytes);
    let (name, tag) = read_named_nbt(&mut vr).expect("decode vanilla hello world NBT");
    assert_eq!(name, "hello world");
    assert_eq!(tag.get("name"), Some(&NbtTag::String("Bananrama".into())));
    vr.ensure_empty().expect("empty");

    // Stack-safe depth guard: MAX_NBT_DEPTH + 10 nested compounds must cleanly error, never overflow
    let mut deep = vec![0x0a]; // nameless root TAG_Compound
    for _ in 0..(MAX_NBT_DEPTH + 10) {
        deep.push(0x0a); // child TAG_Compound
        deep.push(0x00); // empty key len hi
        deep.push(0x00); // empty key len lo
    }
    deep.resize(deep.len() + MAX_NBT_DEPTH + 11, 0x00); // closing TAG_End bytes
    let mut dr = PacketReader::new(&deep);
    assert!(read_network_nbt(&mut dr).is_err());

    // Huge array length OOM defense
    let mut oom = vec![0x0a, 0x0b, 0x00, 0x01, b'x']; // Compound { IntArray "x": ... }
    oom.extend_from_slice(&i32::MAX.to_be_bytes());
    let mut or = PacketReader::new(&oom);
    assert!(read_network_nbt(&mut or).is_err());

    // Invalid tag IDs 13..=255 rejected cleanly
    for bad_id in 13u8..=255u8 {
        let bad = [bad_id];
        let mut br = PacketReader::new(&bad);
        assert!(read_network_nbt(&mut br).is_err());
    }

    // Deterministic fuzz: 5,000 random byte buffers must never panic
    let mut rng = FuzzRng(0xB16B_00B5_DEAD_BEEF);
    for _ in 0..5_000 {
        let data = rng.next_bytes(128);
        let mut r1 = PacketReader::new(&data);
        let _ = read_network_nbt(&mut r1);
        let mut r2 = PacketReader::new(&data);
        let _ = read_named_nbt(&mut r2);
    }
}

#[test]
fn handshake_status_login_bungee_resource_pack_parity_and_fuzz() {
    assert_eq!(MINECRAFT_VERSION, "26.4.1");
    assert_eq!(PROTOCOL_VERSION, 779);

    // Offline UUID parity with Vanilla Java UUID.nameUUIDFromBytes("OfflinePlayer:" + name)
    assert_eq!(
        offline_player_uuid("Notch").to_string(),
        "b50ad385-829d-3141-a216-7e7d7539ba7f"
    );

    // Handshake roundtrip for Status, Login, Transfer
    for intent in [
        ClientIntent::Status,
        ClientIntent::Login,
        ClientIntent::Transfer,
    ] {
        let hs = HandshakeC2s {
            protocol_version: PROTOCOL_VERSION,
            server_address: "play.solara-inc.in".into(),
            server_port: 25565,
            intent,
        };
        let encoded = hs.encode();
        let mut r = PacketReader::new(&encoded);
        let decoded = HandshakeC2s::decode(&mut r).expect("decode handshake");
        assert_eq!(decoded, hs);
        r.ensure_empty().expect("empty");
    }

    // Status JSON Vanilla format compatibility
    let status = ServerStatusJson::new("Solara-Rust 26.4.1", 12, 100);
    let pkt = status.encode_packet().expect("encode status");
    let mut sr = PacketReader::new(&pkt);
    let parsed = ServerStatusResponse::decode(&mut sr).expect("decode status");
    assert_eq!(parsed.version.name, "26.4.1");
    assert_eq!(parsed.version.protocol, 779);
    assert_eq!(parsed.players.online, 12);
    assert_eq!(parsed.players.max, 100);
    assert_eq!(parsed.description.as_plain_text(), "Solara-Rust 26.4.1");

    // LoginHello, LoginKey (X25519 + 32B sig), SetupCompression, ApplyOptions, OptionsApplied, LoginFinished (26.4.1)
    let hello_c2s = LoginHelloC2s {
        username: "SolaraPlayer".into(),
        profile_id: Uuid::new_v4(),
    };
    let hello_c2s_bytes = hello_c2s.encode();
    let mut r = PacketReader::new(&hello_c2s_bytes);
    assert_eq!(LoginHelloC2s::decode(&mut r).expect("hello c2s"), hello_c2s);

    let key_s2c = LoginKeyS2c {
        salt: 0x1122_3344_5566_7788,
        server_id: "server".into(),
        server_key_der: vec![0x30; 44],
        should_authenticate: true,
    };
    let key_s2c_bytes = key_s2c.encode();
    let mut r = PacketReader::new(&key_s2c_bytes);
    assert_eq!(LoginKeyS2c::decode(&mut r).expect("key s2c"), key_s2c);

    let key_c2s = LoginKeyC2s {
        client_key_der: vec![0x30; 44],
        signature: [0x55; 32],
    };
    let key_c2s_bytes = key_c2s.encode();
    assert_eq!(key_c2s_bytes.len(), 1 + 44 + 32);
    let mut r = PacketReader::new(&key_c2s_bytes);
    assert_eq!(LoginKeyC2s::decode(&mut r).expect("key c2s"), key_c2s);

    let comp = LoginSetupCompressionS2c { threshold: 256 };
    let comp_bytes = comp.encode();
    let mut r = PacketReader::new(&comp_bytes);
    assert_eq!(
        LoginSetupCompressionS2c::decode(&mut r).expect("setup compression"),
        comp
    );

    let apply = LoginApplyOptionsS2c {
        options: CONNECTION_OPT_ENCRYPTION,
    };
    let apply_bytes = apply.encode();
    let mut r = PacketReader::new(&apply_bytes);
    assert_eq!(
        LoginApplyOptionsS2c::decode(&mut r).expect("apply options"),
        apply
    );

    let applied = LoginOptionsAppliedC2s;
    let applied_bytes = applied.encode();
    let mut r = PacketReader::new(&applied_bytes);
    assert_eq!(
        LoginOptionsAppliedC2s::decode(&mut r).expect("options applied"),
        applied
    );

    let finished = LoginFinishedS2c {
        uuid: Uuid::new_v4(),
        username: "SolaraPlayer".into(),
        properties: vec![ProfileProperty {
            name: "textures".into(),
            value: "eyJ0ZXh0dXJlcyI6e319".into(),
            signature: Some("sig".into()),
        }],
        session_id: Uuid::new_v4(),
        options: CONNECTION_OPT_COMPRESSION,
    };
    let finished_bytes = finished.encode();
    let mut r = PacketReader::new(&finished_bytes);
    assert_eq!(
        LoginFinishedS2c::decode(&mut r).expect("finished"),
        finished
    );

    // BungeeCord legacy forwarding parity & malformed rejections
    let uid = Uuid::new_v4();
    let bungee_ok = format!(
        "mc.solara-inc.in\x00198.51.100.12\x00{}\x00[{{\"name\":\"textures\",\"value\":\"abc\"}}]",
        uid.simple()
    );
    let parsed_b = parse_bungeecord_address(&bungee_ok).expect("valid bungee");
    assert_eq!(parsed_b.server_host, "mc.solara-inc.in");
    assert_eq!(parsed_b.client_ip, "198.51.100.12");
    assert_eq!(parsed_b.uuid, uid);
    assert_eq!(parsed_b.properties.len(), 1);
    assert!(parse_bungeecord_address("plain.host.only").is_err());
    assert!(parse_bungeecord_address("host\x001.2.3.4\x00not-a-uuid").is_err());
    assert!(parse_bungeecord_address(&format!("host\x001.2.3.4\x00{uid}\x00{{bad json")).is_err());

    // Resource Pack URL/SHA-1 safety & wire roundtrip
    assert!(is_safe_resource_pack_url(
        "https://cdn.solara-inc.in/pack.zip"
    ));
    assert!(is_safe_resource_pack_url("http://127.0.0.1:8080/pack.zip"));
    assert!(!is_safe_resource_pack_url("javascript:alert(1)"));
    assert!(!is_safe_resource_pack_url("file:///etc/passwd"));
    assert!(!is_safe_resource_pack_url("ftp://example.com/pack.zip"));
    assert!(!is_safe_resource_pack_url("https://evil.test/a b"));
    assert!(!is_safe_resource_pack_url("https://evil.test/a\r\nHost:x"));
    assert!(is_valid_sha1_hex(""));
    assert!(is_valid_sha1_hex(
        "0123456789abcdef0123456789ABCDEF01234567"
    ));
    assert!(!is_valid_sha1_hex("012345"));
    assert!(!is_valid_sha1_hex(
        "zzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzzz"
    ));

    let rp_push = ResourcePackPush {
        uuid: Uuid::new_v4(),
        url: "https://cdn.solara-inc.in/solara-pack.zip".into(),
        sha1_hex: "0123456789abcdef0123456789abcdef01234567".into(),
        required: true,
        prompt: Some("Solara optional pack".into()),
    };
    assert_eq!(
        ResourcePackPush::decode(&rp_push.encode()).expect("decode rp push"),
        rp_push
    );
    let rp_resp = ResourcePackResponse {
        uuid: rp_push.uuid,
        status: ResourcePackStatus::SuccessfullyLoaded,
    };
    assert_eq!(
        ResourcePackResponse::decode(&rp_resp.encode()).expect("decode rp resp"),
        rp_resp
    );

    // Select trade parity
    let trade_bytes = encode_select_trade(7);
    let mut tr = PacketReader::new(&trade_bytes);
    assert_eq!(decode_select_trade(&mut tr).expect("trade"), 7);

    // Deterministic fuzz across every login/handshake/status/rp decoder
    let mut rng = FuzzRng(0x1234_5678_9ABC_DEF0);
    for _ in 0..5_000 {
        let data = rng.next_bytes(96);
        let _ = HandshakeC2s::decode(&mut PacketReader::new(&data));
        let _ = ServerStatusResponse::decode(&mut PacketReader::new(&data));
        let _ = LoginHelloC2s::decode(&mut PacketReader::new(&data));
        let _ = LoginKeyS2c::decode(&mut PacketReader::new(&data));
        let _ = LoginKeyC2s::decode(&mut PacketReader::new(&data));
        let _ = LoginSetupCompressionS2c::decode(&mut PacketReader::new(&data));
        let _ = LoginApplyOptionsS2c::decode(&mut PacketReader::new(&data));
        let _ = LoginOptionsAppliedC2s::decode(&mut PacketReader::new(&data));
        let _ = LoginFinishedS2c::decode(&mut PacketReader::new(&data));
        let _ = LoginCustomQueryAnswerC2s::decode(&mut PacketReader::new(&data));
        let _ = decode_disconnect_reason(&mut PacketReader::new(&data));
        let _ = decode_select_trade(&mut PacketReader::new(&data));
        let _ = ResourcePackPush::decode(&data);
        let _ = ResourcePackResponse::decode(&data);
    }
}
