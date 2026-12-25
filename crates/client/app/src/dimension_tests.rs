use super::*;
use client_protocol::buf::PacketWriter;
use client_protocol::generated_packets::{configuration, play};
use client_protocol::nbt::{NbtTag, write_network_nbt};
use std::time::Duration;

fn registry() -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_string("minecraft:dimension_type");
    w.write_varint(2);
    for (name, min_y, height) in [("solara:base", -64, 384), ("solara:upper", 32, 16)] {
        w.write_string(name);
        w.write_bool(true);
        write_network_nbt(
            &mut w,
            &NbtTag::Compound(vec![
                ("min_y".into(), NbtTag::Int(min_y)),
                ("height".into(), NbtTag::Int(height)),
                ("has_skylight".into(), NbtTag::Byte(1)),
            ]),
        );
    }
    w.into_inner()
}

fn respawn(id: i32, name: &str) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_varint(id);
    w.write_string(name);
    w.write_i64(0);
    w.write_u8(0);
    w.write_i8(-1);
    for _ in 0..3 {
        w.write_bool(false);
    }
    w.write_varint(0);
    w.write_varint(32);
    w.write_u8(3);
    w.into_inner()
}

fn column(x: i32) -> Vec<u8> {
    let mut section = PacketWriter::new();
    section.write_i16(4096);
    section.write_i16(0);
    for value in [
        client_world::generated_blocks::default_state::STONE as i32,
        0,
    ] {
        section.write_u8(0);
        section.write_varint(value);
    }
    let mut w = PacketWriter::new();
    w.write_i32(x);
    w.write_i32(0);
    w.write_varint(0);
    w.write_byte_array(section.as_slice());
    for _ in 0..7 {
        w.write_varint(0);
    }
    w.into_inner()
}

fn position(id: i32) -> Vec<u8> {
    let mut w = PacketWriter::new();
    w.write_varint(id);
    for v in [8., 48., 8., 0., 0., 0.] {
        w.write_f64(v);
    }
    w.write_f32(0.);
    w.write_f32(0.);
    w.write_i32(0);
    w.into_inner()
}

#[tokio::test]
async fn live_bridge_swaps_worlds_and_retains_same_world_chunks() -> Result<()> {
    use play::{clientbound as s2c, serverbound as c2s};
    let (a, b) = tokio::io::duplex(8192);
    let mut client = ClientConnection::from_stream(a);
    let mut peer = ClientConnection::from_stream(b);
    peer.send_packet(configuration::clientbound::REGISTRY_DATA, &registry())
        .await?;
    peer.send_packet(configuration::clientbound::FINISH_CONFIGURATION, &[])
        .await?;
    let configuration = complete_configuration(&mut client, 4).await?;
    for _ in 0..3 {
        peer.read_packet().await?;
    }
    let mut world_map = ClientWorldMap::with_layout(configuration.dimension_layout(0)?);
    world_map.insert_chunk(ChunkPos { x: -1, z: 0 }, vec![]);
    let bridge = spawn_live_network_bridge(
        client,
        LiveBridgeInit {
            configuration,
            dimension_name: "solara:base".into(),
            dimension_type_id: 0,
            world_map,
            chunk_meshes: HashMap::new(),
            model_registry: client_world::block_models::default_block_model_registry().clone(),
            initial_entities: vec![],
            initial_players: vec![],
            initial_inventory: [(0, 0); 40],
            initial_entity_links: vec![],
            initial_passengers: vec![],
            local_entity_id: 1,
            local_uuid: Uuid::nil(),
            spawn_feet: [0.; 3],
            assets_dir: PathBuf::new(),
            game_dir: PathBuf::new(),
            initial_options: ClientOptions::default(),
        },
    );
    for (index, (id, name, changed)) in [
        (1, "solara:upper", true),
        (1, "solara:upper", false),
        (0, "solara:base", true),
    ]
    .into_iter()
    .enumerate()
    {
        peer.send_packet(s2c::RESPAWN, &respawn(id, name)).await?;
        if id == 1 {
            peer.send_packet(s2c::LEVEL_CHUNK_WITH_LIGHT, &column(index as i32))
                .await?;
        }
        peer.send_packet(s2c::PLAYER_POSITION, &position(index as i32))
            .await?;
        for expected in [c2s::ACCEPT_TELEPORTATION, c2s::PLAYER_LOADED] {
            let (packet, _) =
                tokio::time::timeout(Duration::from_secs(5), peer.read_packet()).await??;
            assert_eq!(packet, expected);
        }
        let mut reset = false;
        let mut chunks = None;
        loop {
            match bridge.scene_rx.recv_timeout(Duration::from_secs(3))? {
                RenderSceneUpdate::ResetWorld {
                    world_changed,
                    in_nether,
                    in_end,
                    ..
                } => {
                    assert_eq!(world_changed, changed);
                    assert!(!in_nether);
                    assert!(!in_end);
                    reset = true;
                }
                RenderSceneUpdate::ReplaceSections {
                    sections,
                    chunk_count,
                } => {
                    assert!(reset);
                    assert_eq!(sections.len(), index + 1);
                    assert!(sections.iter().all(|section| section.origin.y == 32.));
                    chunks = Some(chunk_count);
                }
                RenderSceneUpdate::TeleportCamera { .. } => break,
                _ => {}
            }
        }
        assert!(reset);
        assert_eq!(chunks, (id == 1).then_some(index + 1));
    }
    peer.send_packet(s2c::RESPAWN, &respawn(1, "solara:upper"))
        .await?;
    while !matches!(
        bridge.scene_rx.recv_timeout(Duration::from_secs(3))?,
        RenderSceneUpdate::ResetWorld { .. }
    ) {}
    bridge
        .action_tx
        .send(ClientWindowAction::DisconnectToMenu)
        .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_secs(3), peer.read_packet())
            .await?
            .is_err()
    );
    Ok(())
}
