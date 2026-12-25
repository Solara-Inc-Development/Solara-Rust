use super::*;
use generated_packets::play::{clientbound as s2c, serverbound as c2s};

async fn receive_world(
    peer: &mut FramedConnection<impl PacketStream>,
    expected: &str,
) -> Result<()> {
    let mut arrived = false;
    let mut chunks = 0;
    while let Some((id, bytes)) = peer.read_packet().await? {
        let mut r = PacketReader::new(&bytes);
        match id {
            s2c::LOGIN => {
                r.read_i32()?;
                r.read_bool()?;
                assert_eq!(r.read_varint()?, 4);
                assert_eq!(r.read_string(64)?, PRIMARY);
                assert_eq!(r.read_string(64)?, NETHER);
                assert_eq!(r.read_string(64)?, END);
                assert_eq!(r.read_string(64)?, ANNEX);
                assert_eq!(expected, PRIMARY);
                arrived = true;
            }
            s2c::RESPAWN => {
                let dim_type = r.read_varint()?;
                let dim_name = r.read_string(64)?;
                assert_eq!(dim_name, expected);
                if expected == NETHER {
                    assert_eq!(dim_type, 3);
                } else if expected == END {
                    assert_eq!(dim_type, 2);
                } else {
                    assert_eq!(dim_type, 0);
                }
                arrived = true;
            }
            s2c::LEVEL_CHUNK_WITH_LIGHT => chunks += 1,
            s2c::PLAYER_POSITION => {
                assert!(arrived);
                assert!(chunks > 0);
                let mut ack = PacketWriter::new();
                ack.write_varint(r.read_varint()?);
                for _ in 0..3 {
                    ack.write_f64(r.read_f64()?);
                }
                ack.write_f32(0.);
                ack.write_f32(0.);
                peer.send_packet(c2s::ACCEPT_TELEPORTATION, ack.as_slice())
                    .await?;
                return Ok(());
            }
            _ => {}
        }
    }
    bail!("connection closed before arrival")
}

#[tokio::test]
async fn operator_round_trip_preserves_player_and_isolates_world_saves() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("server-travel-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir)?;
    let props = ServerProperties {
        online_mode: false,
        view_distance: 2,
        ..Default::default()
    };
    let state = SharedServerState::new(
        &dir,
        &dir,
        props,
        ServerConfig::default(),
        PluginManager::new(),
        true,
        true,
    )?;
    let annex = state.annex.as_ref().context("missing annex")?;
    let (a, b) = tokio::io::duplex(64 * 1024);
    let mut server = FramedConnection::new(a, MAX_WIRE_FRAME_BYTES, 0);
    let mut peer = FramedConnection::new(b, MAX_WIRE_FRAME_BYTES, 0);
    let uuid = Uuid::new_v4();
    let session = handle_play(&mut server, "Traveler", uuid, vec![], &state);
    let client = async {
        receive_world(&mut peer, PRIMARY).await?;
        let traveler = state
            .world
            .find_online_player("Traveler")
            .context("missing player")?;
        state.world.mutate_player(traveler.entity_id, |p| {
            p.vitals.add_experience(32);
            p.bed_spawn = Some([3., -58., 5.]);
        });
        let stone = generated_blocks::default_state::STONE;
        let glass = generated_blocks::default_state::GLASS;
        assert!(state.world.set_block(1, 60, 1, stone));
        assert!(annex.set_block(1, 60, 1, glass));
        for (command, world, other, key) in [
            ("world nether", &state.nether, &state.world, NETHER),
            ("world annex", annex, &state.nether, ANNEX),
            ("world base", &state.world, annex, PRIMARY),
        ] {
            let mut w = PacketWriter::new();
            w.write_string(command);
            peer.send_packet(c2s::CHAT_COMMAND, w.as_slice()).await?;
            receive_world(&mut peer, key).await?;
            assert!(other.snapshot_players().is_empty());
            let p = world
                .find_online_player("Traveler")
                .context("lost player")?;
            assert_eq!(p.uuid, uuid);
            assert_eq!(p.vitals.total_xp, 32);
            assert_eq!(p.bed_spawn, (key == PRIMARY).then_some([3., -58., 5.]));
            assert_eq!(state.online_players.load(Ordering::Relaxed), 1);
        }
        assert!(state.nether.set_block(1, 50, 1, glass));
        assert!(state.save_worlds().await? >= 3);
        for (world, path, expected, dim_kind) in [
            (
                &state.world,
                "region",
                stone,
                server_world::DimensionKind::Overworld,
            ),
            (
                annex,
                "dimensions/solara/annex/region",
                glass,
                server_world::DimensionKind::Overworld,
            ),
            (
                &state.nether,
                "DIM-1/region",
                glass,
                server_world::DimensionKind::Nether,
            ),
        ] {
            let reopened = LiveWorld::load_or_generate_dimension(
                dir.join(path),
                0,
                world.seed(),
                world.difficulty(),
                dim_kind,
            )?;
            let check_y = if dim_kind == server_world::DimensionKind::Nether {
                50
            } else {
                60
            };
            assert_eq!(reopened.get_block(1, check_y, 1), expected);
        }
        drop(peer);
        Ok::<_, anyhow::Error>(())
    };
    tokio::time::timeout(Duration::from_secs(30), async {
        tokio::try_join!(session, client)
    })
    .await??;
    assert_eq!(state.online_players.load(Ordering::Relaxed), 0);
    assert!(state.world.snapshot_players().is_empty());
    assert!(state.nether.snapshot_players().is_empty());
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[tokio::test]
async fn tcp_two_clients_travel_independently_between_overworld_and_nether() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("server-tcp-nether-{}", Uuid::new_v4()));
    std::fs::create_dir_all(&dir)?;
    let props = ServerProperties {
        online_mode: false,
        view_distance: 2,
        ..Default::default()
    };
    let state = Arc::new(SharedServerState::new(
        &dir,
        &dir,
        props,
        ServerConfig::default(),
        PluginManager::new(),
        true,
        false,
    )?);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;

    let accept_state = Arc::clone(&state);
    let server_task = tokio::spawn(async move {
        let mut handles = Vec::new();
        for (name, uuid) in [("Alice", Uuid::new_v4()), ("Bob", Uuid::new_v4())] {
            let (stream, _) = listener.accept().await?;
            let st = Arc::clone(&accept_state);
            handles.push(tokio::spawn(async move {
                let mut conn = FramedConnection::new(stream, MAX_WIRE_FRAME_BYTES, 0);
                let _ = accept_state_op(&st, name, uuid);
                handle_play(&mut conn, name, uuid, vec![], &st).await
            }));
        }
        for h in handles {
            let _ = h.await?;
        }
        Ok::<_, anyhow::Error>(())
    });

    fn accept_state_op(st: &SharedServerState, name: &str, uuid: Uuid) -> Result<()> {
        let _ = st.acl.grant_op(name, uuid);
        Ok(())
    }

    let c1 = tokio::net::TcpStream::connect(addr).await?;
    let c2 = tokio::net::TcpStream::connect(addr).await?;
    let mut p1 = FramedConnection::new(c1, MAX_WIRE_FRAME_BYTES, 0);
    let mut p2 = FramedConnection::new(c2, MAX_WIRE_FRAME_BYTES, 0);

    // Custom receive helper allowing 3 dimensions (overworld + the_nether + the_end)
    async fn await_dim(
        peer: &mut FramedConnection<impl PacketStream>,
        expected: &str,
        expected_dim_type: Option<i32>,
    ) -> Result<()> {
        let mut arrived = false;
        while let Some((id, bytes)) = peer.read_packet().await? {
            let mut r = PacketReader::new(&bytes);
            match id {
                s2c::LOGIN => {
                    r.read_i32()?;
                    r.read_bool()?;
                    assert_eq!(r.read_varint()?, 3);
                    assert_eq!(r.read_string(64)?, PRIMARY);
                    assert_eq!(r.read_string(64)?, NETHER);
                    assert_eq!(r.read_string(64)?, END);
                    arrived = true;
                }
                s2c::RESPAWN => {
                    let dt = r.read_varint()?;
                    assert_eq!(r.read_string(64)?, expected);
                    if let Some(want) = expected_dim_type {
                        assert_eq!(dt, want);
                    }
                    arrived = true;
                }
                s2c::PLAYER_POSITION => {
                    assert!(arrived);
                    let mut ack = PacketWriter::new();
                    ack.write_varint(r.read_varint()?);
                    for _ in 0..3 {
                        ack.write_f64(r.read_f64()?);
                    }
                    ack.write_f32(0.);
                    ack.write_f32(0.);
                    peer.send_packet(c2s::ACCEPT_TELEPORTATION, ack.as_slice())
                        .await?;
                    return Ok(());
                }
                _ => {}
            }
        }
        bail!("connection closed before arriving in {expected}")
    }

    tokio::time::timeout(Duration::from_secs(30), async {
        await_dim(&mut p1, PRIMARY, None).await?;
        await_dim(&mut p2, PRIMARY, None).await?;
        assert_eq!(state.world.snapshot_players().len(), 2);

        // Move Alice to the Nether while Bob stays in Overworld.
        let mut w = PacketWriter::new();
        w.write_string("world nether");
        p1.send_packet(c2s::CHAT_COMMAND, w.as_slice()).await?;
        await_dim(&mut p1, NETHER, Some(3)).await?;

        assert_eq!(state.nether.snapshot_players().len(), 1);
        assert_eq!(state.world.snapshot_players().len(), 1);

        // Return Alice to Overworld.
        let mut w = PacketWriter::new();
        w.write_string("world base");
        p1.send_packet(c2s::CHAT_COMMAND, w.as_slice()).await?;
        await_dim(&mut p1, PRIMARY, Some(0)).await?;
        assert_eq!(state.world.snapshot_players().len(), 2);
        assert!(state.nether.snapshot_players().is_empty());

        drop(p1);
        drop(p2);
        Ok::<_, anyhow::Error>(())
    })
    .await??;

    let _ = tokio::time::timeout(Duration::from_secs(5), server_task).await;
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
