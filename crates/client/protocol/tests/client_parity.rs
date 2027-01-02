//! Differential parity & fuzzing tests for `client-protocol` (MC 26.4.1 Play packet decoder).
//!
//! Feeds deterministic pseudo-random payloads across all S2C Play packet IDs `0..=160`
//! into the live `handle_play_packet` dispatcher over an in-memory duplex stream and verifies
//! zero panics and exact Vanilla/MC 26.4.1 wire parity on key packets.

use client_protocol::client::ClientConnection;
use client_protocol::config_play::{PlayServerEvent, handle_play_packet};
use client_protocol::generated_packets::play::clientbound as s2c;
use client_protocol::packets::BossBarColor;
use solara_protocol::buf::PacketWriter;
use uuid::Uuid;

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

#[tokio::test]
async fn client_play_decoder_parity_known_packets() {
    let (client_io, _server_io) = tokio::io::duplex(64 * 1024);
    let mut conn = ClientConnection::from_stream(client_io);

    // MC 26.4.1 constants sanity check
    assert_eq!(client_protocol::MINECRAFT_VERSION, "26.4.1");
    assert_eq!(client_protocol::PROTOCOL_VERSION, 779);
    assert_eq!(
        client_protocol::generated_packets::configuration::clientbound::COMMANDS,
        0x15
    );
    assert_eq!(s2c::ADD_ENTITY_MOTION, 0x02);
    assert_eq!(client_protocol::config_play::ENTITY_TYPE_PLAYER, 161);

    // MC 26.4.1 SET_EXPERIENCE (f32 progress, VarInt level, VarInt total_xp)
    let mut xp_w = PacketWriter::new();
    xp_w.write_f32(0.75);
    xp_w.write_varint(12);
    xp_w.write_varint(240);
    let ev = handle_play_packet(&mut conn, s2c::SET_EXPERIENCE, xp_w.into_inner())
        .await
        .expect("decode set_experience");
    match ev {
        PlayServerEvent::SetExperience {
            progress,
            level,
            total_xp,
        } => {
            assert!((progress - 0.75).abs() < 1e-6);
            assert_eq!(level, 12);
            assert_eq!(total_xp, 240);
        }
        other => panic!("unexpected event: {other:?}"),
    }

    // MC 26.4.1 BOSS_EVENT (Add op)
    let boss_id = Uuid::new_v4();
    let mut boss_w = PacketWriter::new();
    boss_w.write_uuid(boss_id);
    boss_w.write_varint(0); // Add
    let mut nbt_w = PacketWriter::new();
    solara_protocol::nbt::write_network_nbt(
        &mut nbt_w,
        &solara_protocol::nbt::NbtTag::String("Wither".into()),
    );
    boss_w.write_slice(nbt_w.as_slice());
    boss_w.write_f32(0.5);
    boss_w.write_varint(BossBarColor::Purple as i32);
    boss_w.write_varint(0); // Progress overlay
    boss_w.write_u8(0); // flags
    let ev = handle_play_packet(&mut conn, s2c::BOSS_EVENT, boss_w.into_inner())
        .await
        .expect("decode boss_event");
    match ev {
        PlayServerEvent::BossEvent { uuid, .. } => assert_eq!(uuid, boss_id),
        other => panic!("unexpected event: {other:?}"),
    }

    // MC 26.4.1 SET_HEALTH
    let mut hp_w = PacketWriter::new();
    hp_w.write_f32(18.5);
    hp_w.write_varint(19);
    hp_w.write_f32(4.5);
    let ev = handle_play_packet(&mut conn, s2c::SET_HEALTH, hp_w.into_inner())
        .await
        .expect("decode set_health");
    match ev {
        PlayServerEvent::SetHealth {
            health,
            food,
            saturation,
        } => {
            assert!((health - 18.5).abs() < 1e-6);
            assert_eq!(food, 19);
            assert!((saturation - 4.5).abs() < 1e-6);
        }
        other => panic!("unexpected event: {other:?}"),
    }
}

#[tokio::test]
async fn client_play_dispatcher_fuzz_never_panics() {
    let (client_io, server_io) = tokio::io::duplex(256 * 1024);
    let mut conn = ClientConnection::from_stream(client_io);

    // Drain any keep-alive / pong / chunk-batch acks emitted during fuzzing so the duplex never blocks.
    let drain = tokio::spawn(async move {
        let mut srv = server_io;
        let mut buf = [0u8; 4096];
        loop {
            match tokio::io::AsyncReadExt::read(&mut srv, &mut buf).await {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
        }
    });

    let mut rng = FuzzRng(0x501A_C11E_4000_0777);
    for pkt_id in 0..=160 {
        for _ in 0..25 {
            let payload = rng.next_bytes(96);
            let _ = handle_play_packet(&mut conn, pkt_id, payload).await;
        }
    }

    drop(conn);
    let _ = drain.await;
}
