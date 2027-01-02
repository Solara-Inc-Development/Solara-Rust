use crate::PROTOCOL_VERSION;
use crate::buf::{PacketReader, PacketWriter};
use crate::crypto::{MinecraftCipher, SessionKeyPair};
use crate::error::{ProtocolError, ProtocolResult};
use crate::frame::{MAX_WIRE_FRAME_BYTES, decode_frame_body, encode_frame};
use crate::generated_packets;
use crate::packets::{
    CONNECTION_OPT_COMPRESSION, CONNECTION_OPT_ENCRYPTION, ClientIntent, HandshakeC2s,
    LoginApplyOptionsS2c, LoginFinishedS2c, LoginHelloC2s, LoginKeyC2s, LoginKeyS2c,
    LoginOptionsAppliedC2s, LoginSetupCompressionS2c, ServerStatusResponse,
    decode_disconnect_reason,
};
use serde::Serialize;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use uuid::Uuid;

/// Framed client-side Minecraft TCP connection supporting AES-128-CFB8 and zlib compression.
pub struct ClientConnection<S = TcpStream> {
    stream: S,
    cipher: Option<MinecraftCipher>,
    compression_threshold: Option<usize>,
    frame_reader: FrameReader,
}

#[derive(Default)]
struct FrameReader {
    frame_length: u32,
    frame_length_bytes: u32,
    frame_body: Option<Vec<u8>>,
    frame_body_read: usize,
}

impl ClientConnection {
    pub async fn connect(host: &str, port: u16) -> ProtocolResult<Self> {
        let stream = TcpStream::connect((host, port)).await?;
        let _ = stream.set_nodelay(true);
        Ok(Self::from_stream(stream))
    }
}

impl<S: AsyncRead + AsyncWrite + Unpin> ClientConnection<S> {
    pub fn from_stream(stream: S) -> Self {
        Self {
            stream,
            cipher: None,
            compression_threshold: None,
            frame_reader: FrameReader::default(),
        }
    }

    pub fn enable_encryption(&mut self, secret: &[u8; 16]) {
        self.cipher = Some(MinecraftCipher::new(secret));
    }

    pub fn enable_cipher(&mut self, cipher: MinecraftCipher) {
        self.cipher = Some(cipher);
    }

    pub fn set_compression(&mut self, threshold: i32) {
        self.compression_threshold = (threshold >= 0).then_some(threshold as usize);
    }

    pub async fn read_packet(&mut self) -> ProtocolResult<(i32, Vec<u8>)> {
        self.frame_reader
            .read(
                &mut self.stream,
                &mut self.cipher,
                self.compression_threshold.is_some(),
            )
            .await
    }

    pub async fn send_packet(&mut self, packet_id: i32, payload: &[u8]) -> ProtocolResult<()> {
        let mut wire = encode_frame(packet_id, payload, self.compression_threshold)?;
        if let Some(c) = &mut self.cipher {
            c.encrypt_in_place(&mut wire);
        }
        self.stream.write_all(&wire).await?;
        self.stream.flush().await?;
        Ok(())
    }
}

impl FrameReader {
    /// Frame progress survives cancellation when a UI action wins the Play loop's select.
    async fn read(
        &mut self,
        stream: &mut (impl AsyncRead + Unpin),
        cipher: &mut Option<MinecraftCipher>,
        compression_enabled: bool,
    ) -> ProtocolResult<(i32, Vec<u8>)> {
        while self.frame_body.is_none() {
            let mut byte = [0];
            if stream.read(&mut byte).await? == 0 {
                return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into());
            }
            if let Some(cipher) = cipher {
                cipher.decrypt_in_place(&mut byte);
            }
            let [byte] = byte;
            if self.frame_length_bytes >= 5 || (self.frame_length_bytes == 4 && byte > 0x0F) {
                return Err(ProtocolError::VarIntTooLarge);
            }
            self.frame_length |= u32::from(byte & 0x7F) << (7 * self.frame_length_bytes);
            self.frame_length_bytes += 1;
            if byte & 0x80 != 0 {
                continue;
            }
            let length = self.frame_length as i32;
            let length =
                usize::try_from(length).map_err(|_| ProtocolError::NegativeLength(length))?;
            if length > MAX_WIRE_FRAME_BYTES {
                return Err(ProtocolError::PacketTooLarge {
                    len: length,
                    max: MAX_WIRE_FRAME_BYTES,
                });
            }
            self.frame_body = Some(vec![0; length]);
        }

        let body = self.frame_body.get_or_insert_with(Vec::new);
        while self.frame_body_read < body.len() {
            let count = stream.read(&mut body[self.frame_body_read..]).await?;
            if count == 0 {
                return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof).into());
            }
            self.frame_body_read += count;
        }
        if let Some(cipher) = cipher {
            cipher.decrypt_in_place(body);
        }
        let packet = decode_frame_body(body, compression_enabled);
        self.frame_length = 0;
        self.frame_length_bytes = 0;
        self.frame_body = None;
        self.frame_body_read = 0;
        packet
    }
}

/// Performs a standard Minecraft 26.4.1 Server List Ping against `(host, port)`, returning
/// the parsed server status and measured ping RTT.
pub async fn ping_server(
    host: &str,
    port: u16,
) -> ProtocolResult<(ServerStatusResponse, Duration)> {
    let mut conn = ClientConnection::connect(host, port).await?;

    let hs = HandshakeC2s {
        protocol_version: PROTOCOL_VERSION,
        server_address: host.to_owned(),
        server_port: port,
        intent: ClientIntent::Status,
    };
    conn.send_packet(HandshakeC2s::PACKET_ID, &hs.encode())
        .await?;
    conn.send_packet(generated_packets::status::serverbound::STATUS_REQUEST, &[])
        .await?;

    let (status_id, status_payload) = conn.read_packet().await?;
    if status_id != generated_packets::status::clientbound::STATUS_RESPONSE {
        return Err(ProtocolError::UnexpectedPacketId(status_id));
    }
    let mut r = PacketReader::new(&status_payload);
    let status = ServerStatusResponse::decode(&mut r)?;

    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;
    let mut ping_w = PacketWriter::with_capacity(8);
    ping_w.write_i64(now_ms);
    let start = Instant::now();
    conn.send_packet(
        generated_packets::status::serverbound::PING_REQUEST,
        ping_w.as_slice(),
    )
    .await?;

    let (pong_id, pong_payload) = conn.read_packet().await?;
    let rtt = start.elapsed();
    if pong_id != generated_packets::status::clientbound::PONG_RESPONSE {
        return Err(ProtocolError::UnexpectedPacketId(pong_id));
    }
    let mut pr = PacketReader::new(&pong_payload);
    let echoed = pr.read_i64()?;
    if echoed != now_ms {
        return Err(ProtocolError::Auth("ping pong timestamp mismatch".into()));
    }

    Ok((status, rtt))
}

#[derive(Serialize)]
struct MojangJoinRequest<'a> {
    #[serde(rename = "accessToken")]
    access_token: &'a str,
    #[serde(rename = "selectedProfile")]
    selected_profile: String,
    #[serde(rename = "serverId")]
    server_id: &'a str,
}

/// Calls Mojang's official `session/minecraft/join` endpoint for online-mode authentication.
pub async fn join_mojang_session(
    http: &reqwest::Client,
    access_token: &str,
    profile_uuid: Uuid,
    server_hash: &str,
) -> ProtocolResult<()> {
    let body = MojangJoinRequest {
        access_token,
        selected_profile: profile_uuid.simple().to_string(),
        server_id: server_hash,
    };
    let resp = http
        .post("https://sessionserver.mojang.com/session/minecraft/join")
        .json(&body)
        .send()
        .await
        .map_err(|e| ProtocolError::Auth(format!("Mojang session join request failed: {e}")))?;

    if !resp.status().is_success() {
        return Err(ProtocolError::Auth(format!(
            "Mojang sessionserver rejected login (HTTP {})",
            resp.status()
        )));
    }
    Ok(())
}

/// Performs the online-mode Login handshake up to `ClientboundLoginFinishedPacket` + `LoginAcknowledged`.
pub async fn login_online(
    host: &str,
    port: u16,
    username: &str,
    profile_uuid: Uuid,
    access_token: &str,
) -> ProtocolResult<(ClientConnection, LoginFinishedS2c)> {
    let conn = ClientConnection::connect(host, port).await?;
    login_online_with_stream(conn, host, port, username, profile_uuid, access_token).await
}

/// Runs the MC `26.4.1` online-mode Login state machine over any async stream.
pub async fn login_online_with_stream<S: AsyncRead + AsyncWrite + Unpin>(
    mut conn: ClientConnection<S>,
    host: &str,
    port: u16,
    username: &str,
    profile_uuid: Uuid,
    access_token: &str,
) -> ProtocolResult<(ClientConnection<S>, LoginFinishedS2c)> {
    let hs = HandshakeC2s {
        protocol_version: PROTOCOL_VERSION,
        server_address: host.to_owned(),
        server_port: port,
        intent: ClientIntent::Login,
    };
    conn.send_packet(HandshakeC2s::PACKET_ID, &hs.encode())
        .await?;

    let hello = LoginHelloC2s {
        username: username.to_owned(),
        profile_id: profile_uuid,
    };
    conn.send_packet(LoginHelloC2s::PACKET_ID, &hello.encode())
        .await?;

    let mut key_exchanged = false;
    let mut encryption_applied = false;
    let mut pending_cipher: Option<MinecraftCipher> = None;
    let mut pending_compression: Option<i32> = None;

    loop {
        let (pkt_id, payload) = conn.read_packet().await?;
        match pkt_id {
            generated_packets::login::clientbound::LOGIN_DISCONNECT => {
                let mut r = PacketReader::new(&payload);
                return Err(ProtocolError::ServerDisconnect(decode_disconnect_reason(
                    &mut r,
                )?));
            }
            generated_packets::login::clientbound::KEY => {
                if key_exchanged || encryption_applied {
                    return Err(ProtocolError::Auth(
                        "unexpected or duplicate login key packet".into(),
                    ));
                }
                let mut r = PacketReader::new(&payload);
                let key_req = LoginKeyS2c::decode(&mut r)?;
                r.ensure_empty()?;

                let client_kp = SessionKeyPair::generate();
                let keys = client_kp.derive_client_session_keys(
                    PROTOCOL_VERSION,
                    key_req.salt,
                    &key_req.server_id,
                    &key_req.server_key_der,
                    username,
                )?;
                let integrity_digest = keys.compute_integrity_digest(
                    PROTOCOL_VERSION,
                    key_req.salt,
                    key_req.should_authenticate,
                    &key_req.server_id,
                    &key_req.server_key_der,
                    username,
                    client_kp.public_key_der(),
                );

                if key_req.should_authenticate {
                    let server_hash = keys.compute_auth_digest_base32hex(
                        &key_req.server_key_der,
                        client_kp.public_key_der(),
                    );
                    let http = reqwest::Client::builder()
                        .user_agent("Solara-Client/0.1")
                        .timeout(Duration::from_secs(10))
                        .build()
                        .map_err(|e| ProtocolError::Auth(e.to_string()))?;
                    join_mojang_session(&http, access_token, profile_uuid, &server_hash).await?;
                }

                let key_pkt = LoginKeyC2s {
                    client_key_der: client_kp.public_key_der().to_vec(),
                    signature: integrity_digest,
                };
                // Sent unencrypted; cipher activates only after apply_options -> options_applied.
                conn.send_packet(LoginKeyC2s::PACKET_ID, &key_pkt.encode())
                    .await?;
                pending_cipher = Some(keys.cipher_for_client(&integrity_digest));
                key_exchanged = true;
            }
            generated_packets::login::clientbound::APPLY_OPTIONS => {
                if encryption_applied {
                    return Err(ProtocolError::Auth(
                        "duplicate login apply_options packet".into(),
                    ));
                }
                let mut r = PacketReader::new(&payload);
                let apply_opts = LoginApplyOptionsS2c::decode(&mut r)?;
                r.ensure_empty()?;

                if apply_opts.options & !CONNECTION_OPT_ENCRYPTION != 0 {
                    return Err(ProtocolError::Auth(format!(
                        "unsupported login apply_options flags: {:#x}",
                        apply_opts.options
                    )));
                }
                if apply_opts.options & CONNECTION_OPT_ENCRYPTION == 0 {
                    return Err(ProtocolError::Auth(format!(
                        "unexpected login apply_options flags: {:#x}",
                        apply_opts.options
                    )));
                }
                let cipher = pending_cipher.take().ok_or_else(|| {
                    ProtocolError::Auth(
                        "received login apply_options without prior key exchange".into(),
                    )
                })?;
                // options_applied MUST be sent unencrypted before activating the cipher.
                conn.send_packet(
                    LoginOptionsAppliedC2s::PACKET_ID,
                    &LoginOptionsAppliedC2s.encode(),
                )
                .await?;
                conn.enable_cipher(cipher);
                encryption_applied = true;
            }
            generated_packets::login::clientbound::SETUP_COMPRESSION => {
                if pending_compression.is_some() {
                    return Err(ProtocolError::Auth(
                        "duplicate login setup_compression packet".into(),
                    ));
                }
                let mut r = PacketReader::new(&payload);
                let setup = LoginSetupCompressionS2c::decode(&mut r)?;
                r.ensure_empty()?;
                // Deferred until after login_acknowledged if login_finished enables compression.
                pending_compression = Some(setup.threshold);
            }
            generated_packets::login::clientbound::CUSTOM_QUERY => {
                let mut r = PacketReader::new(&payload);
                let tx_id = r.read_varint()?;
                // Standard vanilla client replies `false` (not understood) to unknown login queries
                let mut w = PacketWriter::new();
                w.write_varint(tx_id);
                w.write_bool(false);
                conn.send_packet(
                    generated_packets::login::serverbound::CUSTOM_QUERY_ANSWER,
                    w.as_slice(),
                )
                .await?;
            }
            generated_packets::login::clientbound::LOGIN_FINISHED => {
                if pending_cipher.is_some() {
                    return Err(ProtocolError::Auth(
                        "received login_finished before pending encryption was applied".into(),
                    ));
                }
                let mut r = PacketReader::new(&payload);
                let finished = LoginFinishedS2c::decode(&mut r)?;
                r.ensure_empty()?;

                let enable_threshold = if finished.options & CONNECTION_OPT_COMPRESSION != 0 {
                    Some(pending_compression.ok_or_else(|| {
                        ProtocolError::Auth(
                            "login_finished enabled compression without prior setup_compression"
                                .into(),
                        )
                    })?)
                } else {
                    None
                };

                // login_acknowledged MUST be sent uncompressed (and encrypted if active).
                conn.send_packet(
                    generated_packets::login::serverbound::LOGIN_ACKNOWLEDGED,
                    &[],
                )
                .await?;
                if let Some(threshold) = enable_threshold {
                    conn.set_compression(threshold);
                }
                return Ok((conn, finished));
            }
            other => return Err(ProtocolError::UnexpectedPacketId(other)),
        }
    }
}

/// Development-only offline login helper (compiled strictly when the non-default `dev-offline`
/// feature is explicitly enabled for local integration tests; never included in release builds).
#[cfg(feature = "dev-offline")]
pub async fn login_dev_offline(
    host: &str,
    port: u16,
    username: &str,
) -> ProtocolResult<(ClientConnection, LoginFinishedS2c)> {
    let conn = ClientConnection::connect(host, port).await?;
    login_dev_offline_with_stream(conn, host, port, username).await
}

/// Runs the MC `26.4.1` offline-mode Login state machine over any async stream.
#[cfg(feature = "dev-offline")]
pub async fn login_dev_offline_with_stream<S: AsyncRead + AsyncWrite + Unpin>(
    mut conn: ClientConnection<S>,
    host: &str,
    port: u16,
    username: &str,
) -> ProtocolResult<(ClientConnection<S>, LoginFinishedS2c)> {
    let hs = HandshakeC2s {
        protocol_version: PROTOCOL_VERSION,
        server_address: host.to_owned(),
        server_port: port,
        intent: ClientIntent::Login,
    };
    conn.send_packet(HandshakeC2s::PACKET_ID, &hs.encode())
        .await?;

    let hello = LoginHelloC2s {
        username: username.to_owned(),
        profile_id: Uuid::nil(),
    };
    conn.send_packet(LoginHelloC2s::PACKET_ID, &hello.encode())
        .await?;

    let mut pending_compression: Option<i32> = None;

    loop {
        let (pkt_id, payload) = conn.read_packet().await?;
        match pkt_id {
            generated_packets::login::clientbound::LOGIN_DISCONNECT => {
                let mut r = PacketReader::new(&payload);
                return Err(ProtocolError::ServerDisconnect(decode_disconnect_reason(
                    &mut r,
                )?));
            }
            generated_packets::login::clientbound::SETUP_COMPRESSION => {
                if pending_compression.is_some() {
                    return Err(ProtocolError::Auth(
                        "duplicate login setup_compression packet".into(),
                    ));
                }
                let mut r = PacketReader::new(&payload);
                let setup = LoginSetupCompressionS2c::decode(&mut r)?;
                r.ensure_empty()?;
                pending_compression = Some(setup.threshold);
            }
            generated_packets::login::clientbound::LOGIN_FINISHED => {
                let mut r = PacketReader::new(&payload);
                let finished = LoginFinishedS2c::decode(&mut r)?;
                r.ensure_empty()?;

                let enable_threshold = if finished.options & CONNECTION_OPT_COMPRESSION != 0 {
                    Some(pending_compression.ok_or_else(|| {
                        ProtocolError::Auth(
                            "login_finished enabled compression without prior setup_compression"
                                .into(),
                        )
                    })?)
                } else {
                    None
                };

                conn.send_packet(
                    generated_packets::login::serverbound::LOGIN_ACKNOWLEDGED,
                    &[],
                )
                .await?;
                if let Some(threshold) = enable_threshold {
                    conn.set_compression(threshold);
                }
                return Ok((conn, finished));
            }
            other => return Err(ProtocolError::UnexpectedPacketId(other)),
        }
    }
}

#[cfg(test)]
mod frame_tests {
    use super::*;

    #[tokio::test]
    async fn encrypted_frame_survives_cancellation_in_prefix_and_payload() {
        let (mut sender, mut receiver) = tokio::io::duplex(1024);
        let key = [9; 16];
        let payload = vec![42; 300];
        let mut encrypted = encode_frame(25, &payload, None).unwrap();
        MinecraftCipher::new(&key).encrypt_in_place(&mut encrypted);

        let mut cipher = Some(MinecraftCipher::new(&key));
        let mut reader = FrameReader::default();
        let mut offset = 0;
        for end in [1, 90] {
            sender.write_all(&encrypted[offset..end]).await.unwrap();
            offset = end;
            tokio::select! {
                biased;
                result = reader.read(&mut receiver, &mut cipher, false) =>
                    panic!("partial frame completed early: {result:?}"),
                _ = std::future::ready(()) => {}
            }
        }
        assert_eq!(reader.frame_length_bytes, 2);
        assert_eq!(reader.frame_body_read, 88);
        sender.write_all(&encrypted[offset..]).await.unwrap();
        assert_eq!(
            reader
                .read(&mut receiver, &mut cipher, false)
                .await
                .unwrap(),
            (25, payload)
        );
    }
}

#[cfg(test)]
mod login_state_machine_tests {
    use super::*;
    use crate::crypto::ct_eq_32;

    #[tokio::test]
    async fn online_login_26_4_1_defers_encryption_and_compression_correctly() {
        let (client_io, server_io) = tokio::io::duplex(8192);
        let client_conn = ClientConnection::from_stream(client_io);
        let username = "SolaraTester";
        let uuid = Uuid::from_u128(0x0102_0304_0506_0708_090a_0b0c_0d0e_0f10);
        let session_id = Uuid::from_u128(0x1112_1314_1516_1718_191a_1b1c_1d1e_1f20);
        let salt = -1_234_567_890_123_456_789_i64;

        let server_task = tokio::spawn(async move {
            let mut srv = ClientConnection::from_stream(server_io);

            // 1. Handshake (unencrypted, uncompressed)
            let (pkt_id, payload) = srv.read_packet().await.unwrap();
            assert_eq!(pkt_id, HandshakeC2s::PACKET_ID);
            let mut r = PacketReader::new(&payload);
            let hs = HandshakeC2s::decode(&mut r).unwrap();
            assert_eq!(hs.protocol_version, PROTOCOL_VERSION);
            assert_eq!(hs.intent, ClientIntent::Login);

            // 2. Hello (unencrypted, uncompressed)
            let (pkt_id, payload) = srv.read_packet().await.unwrap();
            assert_eq!(pkt_id, LoginHelloC2s::PACKET_ID);
            let mut r = PacketReader::new(&payload);
            let hello = LoginHelloC2s::decode(&mut r).unwrap();
            assert_eq!(hello.username, username);
            assert_eq!(hello.profile_id, uuid);

            // 3. Server sends KEY (unencrypted, uncompressed)
            let server_kp = SessionKeyPair::generate();
            let key_req = LoginKeyS2c {
                salt,
                server_id: "server".into(),
                server_key_der: server_kp.public_key_der().to_vec(),
                should_authenticate: false,
            };
            srv.send_packet(LoginKeyS2c::PACKET_ID, &key_req.encode())
                .await
                .unwrap();

            // 4. Client responds with KEY (MUST be unencrypted, uncompressed)
            let (pkt_id, payload) = srv.read_packet().await.unwrap();
            assert_eq!(pkt_id, LoginKeyC2s::PACKET_ID);
            let mut r = PacketReader::new(&payload);
            let key_resp = LoginKeyC2s::decode(&mut r).unwrap();
            r.ensure_empty().unwrap();

            let s_keys = server_kp
                .derive_server_session_keys(
                    PROTOCOL_VERSION,
                    salt,
                    "server",
                    username,
                    &key_resp.client_key_der,
                )
                .unwrap();
            let expected_digest = s_keys.compute_integrity_digest(
                PROTOCOL_VERSION,
                salt,
                false,
                "server",
                server_kp.public_key_der(),
                username,
                &key_resp.client_key_der,
            );
            assert!(ct_eq_32(&key_resp.signature, &expected_digest));

            // 5. Server sends APPLY_OPTIONS(ENCRYPTION) (unencrypted, uncompressed)
            let apply = LoginApplyOptionsS2c {
                options: CONNECTION_OPT_ENCRYPTION,
            };
            srv.send_packet(LoginApplyOptionsS2c::PACKET_ID, &apply.encode())
                .await
                .unwrap();

            // 6. Client sends OPTIONS_APPLIED (MUST be unencrypted, uncompressed)
            let (pkt_id, payload) = srv.read_packet().await.unwrap();
            assert_eq!(pkt_id, LoginOptionsAppliedC2s::PACKET_ID);
            assert!(payload.is_empty());

            // 7. Encryption activates NOW on both sides (still uncompressed!)
            srv.enable_cipher(s_keys.cipher_for_server(&expected_digest));

            let setup = LoginSetupCompressionS2c { threshold: 16 };
            srv.send_packet(LoginSetupCompressionS2c::PACKET_ID, &setup.encode())
                .await
                .unwrap();

            let finished = LoginFinishedS2c {
                uuid,
                username: username.into(),
                properties: Vec::new(),
                session_id,
                options: CONNECTION_OPT_COMPRESSION,
            };
            srv.send_packet(LoginFinishedS2c::PACKET_ID, &finished.encode())
                .await
                .unwrap();

            // 8. Client sends LOGIN_ACKNOWLEDGED (encrypted, MUST STILL be uncompressed!)
            let (pkt_id, payload) = srv.read_packet().await.unwrap();
            assert_eq!(
                pkt_id,
                generated_packets::login::serverbound::LOGIN_ACKNOWLEDGED
            );
            assert!(payload.is_empty());

            // 9. Compression activates NOW on both sides (threshold = 16).
            srv.set_compression(16);
            let large_payload = vec![0xABu8; 64];
            srv.send_packet(0x42, &large_payload).await.unwrap();
            let (cfg_id, cfg_payload) = srv.read_packet().await.unwrap();
            assert_eq!(cfg_id, 0x43);
            assert_eq!(cfg_payload, vec![0xCDu8; 64]);
        });

        let (mut client_conn, finished) =
            login_online_with_stream(client_conn, "localhost", 25565, username, uuid, "")
                .await
                .unwrap();
        assert_eq!(finished.uuid, uuid);
        assert_eq!(finished.username, username);
        assert_eq!(finished.session_id, session_id);
        assert_eq!(finished.options, CONNECTION_OPT_COMPRESSION);

        // Verify post-login encrypted + compressed roundtrip
        let (pkt_id, payload) = client_conn.read_packet().await.unwrap();
        assert_eq!(pkt_id, 0x42);
        assert_eq!(payload, vec![0xABu8; 64]);
        client_conn.send_packet(0x43, &[0xCDu8; 64]).await.unwrap();

        server_task.await.unwrap();
    }

    #[tokio::test]
    async fn online_login_rejects_invalid_state_transitions() {
        let uuid = Uuid::nil();

        // APPLY_OPTIONS before KEY
        let (client_io, server_io) = tokio::io::duplex(4096);
        let srv_task = tokio::spawn(async move {
            let mut srv = ClientConnection::from_stream(server_io);
            let _ = srv.read_packet().await.unwrap();
            let _ = srv.read_packet().await.unwrap();
            let apply = LoginApplyOptionsS2c {
                options: CONNECTION_OPT_ENCRYPTION,
            };
            srv.send_packet(LoginApplyOptionsS2c::PACKET_ID, &apply.encode())
                .await
                .unwrap();
        });
        let err = login_online_with_stream(
            ClientConnection::from_stream(client_io),
            "localhost",
            25565,
            "Player",
            uuid,
            "",
        )
        .await
        .err()
        .expect("should reject apply_options before key");
        assert!(matches!(err, ProtocolError::Auth(_)));
        srv_task.await.unwrap();

        // Duplicate KEY
        let (client_io, server_io) = tokio::io::duplex(4096);
        let srv_task = tokio::spawn(async move {
            let mut srv = ClientConnection::from_stream(server_io);
            let _ = srv.read_packet().await.unwrap();
            let _ = srv.read_packet().await.unwrap();
            let server_kp = SessionKeyPair::generate();
            let key_req = LoginKeyS2c {
                salt: 42,
                server_id: "server".into(),
                server_key_der: server_kp.public_key_der().to_vec(),
                should_authenticate: false,
            };
            srv.send_packet(LoginKeyS2c::PACKET_ID, &key_req.encode())
                .await
                .unwrap();
            let _ = srv.read_packet().await.unwrap();
            srv.send_packet(LoginKeyS2c::PACKET_ID, &key_req.encode())
                .await
                .unwrap();
        });
        let err = login_online_with_stream(
            ClientConnection::from_stream(client_io),
            "localhost",
            25565,
            "Player",
            uuid,
            "",
        )
        .await
        .err()
        .expect("should reject duplicate key");
        assert!(matches!(err, ProtocolError::Auth(_)));
        srv_task.await.unwrap();

        // LOGIN_FINISHED enabling compression without SETUP_COMPRESSION
        let (client_io, server_io) = tokio::io::duplex(4096);
        let srv_task = tokio::spawn(async move {
            let mut srv = ClientConnection::from_stream(server_io);
            let _ = srv.read_packet().await.unwrap();
            let _ = srv.read_packet().await.unwrap();
            let finished = LoginFinishedS2c {
                uuid: Uuid::nil(),
                username: "Player".into(),
                properties: Vec::new(),
                session_id: Uuid::nil(),
                options: CONNECTION_OPT_COMPRESSION,
            };
            srv.send_packet(LoginFinishedS2c::PACKET_ID, &finished.encode())
                .await
                .unwrap();
        });
        let err = login_online_with_stream(
            ClientConnection::from_stream(client_io),
            "localhost",
            25565,
            "Player",
            uuid,
            "",
        )
        .await
        .err()
        .expect("should reject missing setup_compression");
        assert!(matches!(err, ProtocolError::Auth(_)));
        srv_task.await.unwrap();
    }

    #[cfg(feature = "dev-offline")]
    #[tokio::test]
    async fn offline_login_26_4_1_defers_compression_until_acknowledged() {
        let (client_io, server_io) = tokio::io::duplex(4096);
        let srv_task = tokio::spawn(async move {
            let mut srv = ClientConnection::from_stream(server_io);
            let _ = srv.read_packet().await.unwrap();
            let _ = srv.read_packet().await.unwrap();
            srv.send_packet(
                LoginSetupCompressionS2c::PACKET_ID,
                &(LoginSetupCompressionS2c { threshold: 16 }).encode(),
            )
            .await
            .unwrap();
            srv.send_packet(
                LoginFinishedS2c::PACKET_ID,
                &(LoginFinishedS2c {
                    uuid: Uuid::nil(),
                    username: "DevPlayer".into(),
                    properties: Vec::new(),
                    session_id: Uuid::from_u128(1),
                    options: CONNECTION_OPT_COMPRESSION,
                })
                .encode(),
            )
            .await
            .unwrap();
            // Must arrive uncompressed!
            let (pkt_id, payload) = srv.read_packet().await.unwrap();
            assert_eq!(
                pkt_id,
                generated_packets::login::serverbound::LOGIN_ACKNOWLEDGED
            );
            assert!(payload.is_empty());

            // Now compression is active!
            srv.set_compression(16);
            srv.send_packet(0x55, &[0x77u8; 64]).await.unwrap();
        });

        let (mut client_conn, finished) = login_dev_offline_with_stream(
            ClientConnection::from_stream(client_io),
            "localhost",
            25565,
            "DevPlayer",
        )
        .await
        .unwrap();
        assert_eq!(finished.username, "DevPlayer");
        let (pkt_id, payload) = client_conn.read_packet().await.unwrap();
        assert_eq!(pkt_id, 0x55);
        assert_eq!(payload, vec![0x77u8; 64]);
        srv_task.await.unwrap();
    }
}
