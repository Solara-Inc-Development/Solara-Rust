use crate::buf::{PacketReader, PacketWriter};
use crate::error::{ProtocolError, ProtocolResult};
use crate::{MINECRAFT_VERSION, PROTOCOL_VERSION, generated_packets};
use md5::{Digest, Md5};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Official `minecraft:player` protocol ID in `minecraft:entity_type` for MC 26.4.1 (`779`).
pub const ENTITY_TYPE_PLAYER: i32 = 161;

/// Official MC `26.4.1` `Registries.DATA_COMPONENT_TYPE` protocol IDs (`registries.json`).
pub const DATA_COMPONENT_MAX_DAMAGE_ID: i32 = 2;
pub const DATA_COMPONENT_DAMAGE_ID: i32 = 3;
pub const DATA_COMPONENT_CUSTOM_NAME_ID: i32 = 6;
pub const DATA_COMPONENT_ENCHANTMENTS_ID: i32 = 13;
pub const DATA_COMPONENT_REPAIR_COST_ID: i32 = 19;
pub const DATA_COMPONENT_GLINT_OVERRIDE_ID: i32 = 21;
pub const DATA_COMPONENT_STORED_ENCHANTMENTS_ID: i32 = 46;
pub const DATA_COMPONENT_POTION_CONTENTS_ID: i32 = 54;
pub const DATA_COMPONENT_TRIM_ID: i32 = 59;

/// MC `26.4.1` `ConnectionOptionsPacket` bit flags.
pub const CONNECTION_OPT_ENCRYPTION: u8 = 0x01;
pub const CONNECTION_OPT_COMPRESSION: u8 = 0x02;

/// Vanilla `BossEvent.BossBarColor` ordinals in MC `26.4.1` (`779`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum BossBarColor {
    Pink = 0,
    Blue = 1,
    Red = 2,
    Green = 3,
    Yellow = 4,
    #[default]
    Purple = 5,
    White = 6,
}

impl BossBarColor {
    pub const fn from_varint(v: i32) -> Self {
        match v {
            0 => Self::Pink,
            1 => Self::Blue,
            2 => Self::Red,
            3 => Self::Green,
            4 => Self::Yellow,
            5 => Self::Purple,
            6 => Self::White,
            _ => Self::Purple,
        }
    }

    pub const fn rgba(self) -> [u8; 4] {
        match self {
            Self::Pink => [236, 0, 184, 255],
            Self::Blue => [0, 183, 236, 255],
            Self::Red => [236, 53, 0, 255],
            Self::Green => [29, 236, 0, 255],
            Self::Yellow => [233, 236, 0, 255],
            Self::Purple => [190, 0, 236, 255],
            Self::White => [242, 242, 242, 255],
        }
    }
}

/// Vanilla `BossEvent.BossBarOverlay` ordinals in MC `26.4.1` (`779`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(i32)]
pub enum BossBarOverlay {
    #[default]
    Progress = 0,
    Notched6 = 1,
    Notched10 = 2,
    Notched12 = 3,
    Notched20 = 4,
}

impl BossBarOverlay {
    pub const fn from_varint(v: i32) -> Self {
        match v {
            1 => Self::Notched6,
            2 => Self::Notched10,
            3 => Self::Notched12,
            4 => Self::Notched20,
            _ => Self::Progress,
        }
    }

    pub const fn notches(self) -> u8 {
        match self {
            Self::Progress => 0,
            Self::Notched6 => 6,
            Self::Notched10 => 10,
            Self::Notched12 => 12,
            Self::Notched20 => 20,
        }
    }
}

/// Decoded operation for MC `26.4.1` `ClientboundBossEventPacket` (`s2c::BOSS_EVENT = 0x0A`).
#[derive(Debug, Clone, PartialEq)]
pub enum BossEventOp {
    Add {
        name: String,
        progress: f32,
        color: BossBarColor,
        overlay: BossBarOverlay,
        flags: u8,
    },
    Remove,
    UpdateProgress {
        progress: f32,
    },
    UpdateName {
        name: String,
    },
    UpdateStyle {
        color: BossBarColor,
        overlay: BossBarOverlay,
    },
    UpdateProperties {
        flags: u8,
    },
}

pub const BOSS_FLAG_DARKEN_SCREEN: u8 = 0x01;
pub const BOSS_FLAG_PLAY_MUSIC: u8 = 0x02;
pub const BOSS_FLAG_CREATE_FOG: u8 = 0x04;

/// Encodes `ServerboundSetBeaconPacket` (`c2s::SET_BEACON = 0x35`).
pub fn encode_set_beacon(primary: Option<u32>, secondary: Option<u32>) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(12);
    match primary {
        Some(id) => {
            w.write_bool(true);
            w.write_varint(id as i32);
        }
        None => w.write_bool(false),
    }
    match secondary {
        Some(id) => {
            w.write_bool(true);
            w.write_varint(id as i32);
        }
        None => w.write_bool(false),
    }
    w.into_inner()
}

/// Decodes `ServerboundSetBeaconPacket` (`c2s::SET_BEACON = 0x35`).
pub fn decode_set_beacon(r: &mut PacketReader<'_>) -> ProtocolResult<(Option<u32>, Option<u32>)> {
    let primary = if r.read_bool()? {
        let v = r.read_varint()?;
        (v >= 0).then_some(v as u32)
    } else {
        None
    };
    let secondary = if r.read_bool()? {
        let v = r.read_varint()?;
        (v >= 0).then_some(v as u32)
    } else {
        None
    };
    Ok((primary, secondary))
}

/// Vanilla `SoundSource` category ordinals in MC `26.4.1` (`779`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum SoundSource {
    Master = 0,
    Music = 1,
    Records = 2,
    Weather = 3,
    Blocks = 4,
    Hostile = 5,
    Neutral = 6,
    Players = 7,
    Ambient = 8,
    Voice = 9,
    Ui = 10,
}

impl SoundSource {
    pub fn from_varint(v: i32) -> Self {
        match v {
            0 => Self::Master,
            1 => Self::Music,
            2 => Self::Records,
            3 => Self::Weather,
            4 => Self::Blocks,
            5 => Self::Hostile,
            6 => Self::Neutral,
            7 => Self::Players,
            8 => Self::Ambient,
            9 => Self::Voice,
            10 => Self::Ui,
            _ => Self::Master,
        }
    }
}

/// Connection state intent sent in the initial Handshake packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientIntent {
    Status = 1,
    Login = 2,
    Transfer = 3,
}

impl ClientIntent {
    pub fn from_id(id: i32) -> ProtocolResult<Self> {
        match id {
            1 => Ok(Self::Status),
            2 => Ok(Self::Login),
            3 => Ok(Self::Transfer),
            other => Err(ProtocolError::InvalidIntent(other)),
        }
    }
}

/// Serverbound Handshake (`minecraft:intention`, state = Handshake, ID = 0x00).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HandshakeC2s {
    pub protocol_version: i32,
    pub server_address: String,
    pub server_port: u16,
    pub intent: ClientIntent,
}

impl HandshakeC2s {
    pub const PACKET_ID: i32 = generated_packets::handshake::serverbound::INTENTION;

    pub fn decode(r: &mut PacketReader<'_>) -> ProtocolResult<Self> {
        // Allow up to 32767 chars when BungeeCord forwarding injects skin properties into hostName
        let protocol_version = r.read_varint()?;
        let server_address = r.read_string(32767)?;
        let server_port = r.read_u16()?;
        let intent = ClientIntent::from_id(r.read_varint()?)?;
        Ok(Self {
            protocol_version,
            server_address,
            server_port,
            intent,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_varint(self.protocol_version);
        w.write_string(&self.server_address);
        w.write_u16(self.server_port);
        w.write_varint(self.intent as i32);
        w.into_inner()
    }
}

/// Game profile property (e.g., `textures` skin/cape data).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileProperty {
    pub name: String,
    pub value: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
}

/// Parsed BungeeCord legacy IP-forwarding data embedded in `HandshakeC2s::server_address`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BungeeForwardedClient {
    pub server_host: String,
    pub client_ip: String,
    pub uuid: Uuid,
    pub properties: Vec<ProfileProperty>,
}

pub fn parse_bungeecord_address(raw_host: &str) -> ProtocolResult<BungeeForwardedClient> {
    let mut parts = raw_host.split('\0');
    let server_host = parts
        .next()
        .ok_or(ProtocolError::InvalidBungeePayload)?
        .to_owned();
    let client_ip = parts
        .next()
        .ok_or(ProtocolError::InvalidBungeePayload)?
        .to_owned();
    let uuid_str = parts.next().ok_or(ProtocolError::InvalidBungeePayload)?;
    let uuid = Uuid::parse_str(uuid_str).map_err(|_| ProtocolError::InvalidBungeePayload)?;
    let properties = match parts.next() {
        Some(json_str) if !json_str.is_empty() => serde_json::from_str(json_str)?,
        _ => Vec::new(),
    };
    Ok(BungeeForwardedClient {
        server_host,
        client_ip,
        uuid,
        properties,
    })
}

/// Computes the standard Minecraft offline-mode UUIDv3 (`OfflinePlayer:<username>`).
pub fn offline_player_uuid(username: &str) -> Uuid {
    let mut md5 = Md5::new();
    md5.update(b"OfflinePlayer:");
    md5.update(username.as_bytes());
    let mut bytes: [u8; 16] = md5.finalize().into();
    bytes[6] = (bytes[6] & 0x0f) | 0x30; // Version 3 (MD5)
    bytes[8] = (bytes[8] & 0x3f) | 0x80; // RFC 4122 variant
    Uuid::from_bytes(bytes)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StatusVersion {
    pub name: String,
    pub protocol: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StatusPlayerSample {
    pub name: String,
    pub id: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StatusPlayers {
    pub max: usize,
    pub online: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sample: Vec<StatusPlayerSample>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(untagged)]
pub enum StatusDescription {
    Plain(String),
    Component {
        #[serde(default)]
        text: String,
    },
    Other(serde_json::Value),
}

impl StatusDescription {
    pub fn as_plain_text(&self) -> String {
        match self {
            Self::Plain(s) => s.clone(),
            Self::Component { text } => text.clone(),
            Self::Other(v) => v.to_string(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StatusTextComponent {
    pub text: String,
}

/// Decoded clientbound Server List Ping payload (`minecraft:status_response`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServerStatusResponse {
    pub version: StatusVersion,
    pub players: StatusPlayers,
    pub description: StatusDescription,
    #[serde(default, rename = "enforcesSecureChat")]
    pub enforces_secure_chat: bool,
    #[serde(default)]
    pub favicon: Option<String>,
}

impl ServerStatusResponse {
    pub fn decode(r: &mut PacketReader<'_>) -> ProtocolResult<Self> {
        let raw_json = r.read_string(32767)?;
        Ok(serde_json::from_str(&raw_json)?)
    }
}

/// JSON payload emitted in `minecraft:status_response` (Server List Ping).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServerStatusJson {
    pub version: StatusVersion,
    pub players: StatusPlayers,
    pub description: StatusTextComponent,
    #[serde(rename = "enforcesSecureChat")]
    pub enforces_secure_chat: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub favicon: Option<String>,
}

impl ServerStatusJson {
    pub fn new(motd: impl Into<String>, online: usize, max: usize) -> Self {
        Self {
            version: StatusVersion {
                name: MINECRAFT_VERSION.to_owned(),
                protocol: PROTOCOL_VERSION,
            },
            players: StatusPlayers {
                max,
                online,
                sample: Vec::new(),
            },
            description: StatusTextComponent { text: motd.into() },
            enforces_secure_chat: false,
            favicon: None,
        }
    }

    pub fn encode_packet(&self) -> ProtocolResult<Vec<u8>> {
        let json = serde_json::to_string(self)?;
        let mut w = PacketWriter::new();
        w.write_string(&json);
        Ok(w.into_inner())
    }
}

/// Serverbound Login Start (`minecraft:hello`, ID = 0x00).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginHelloC2s {
    pub username: String,
    pub profile_id: Uuid,
}

impl LoginHelloC2s {
    pub const PACKET_ID: i32 = generated_packets::login::serverbound::HELLO;

    pub fn decode(r: &mut PacketReader<'_>) -> ProtocolResult<Self> {
        Ok(Self {
            username: r.read_string(16)?,
            profile_id: r.read_uuid()?,
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_string(&self.username);
        w.write_uuid(self.profile_id);
        w.into_inner()
    }
}

/// Clientbound Key Exchange (`minecraft:key`, ID = 0x01 in 26.4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginKeyS2c {
    pub salt: i64,
    pub server_id: String,
    pub server_key_der: Vec<u8>,
    pub should_authenticate: bool,
}

impl LoginKeyS2c {
    pub const PACKET_ID: i32 = generated_packets::login::clientbound::KEY;
    pub const MAX_KEY_BYTES: usize = 384;

    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_i64(self.salt);
        w.write_string(&self.server_id);
        w.write_byte_array(&self.server_key_der);
        w.write_bool(self.should_authenticate);
        w.into_inner()
    }

    pub fn decode(r: &mut PacketReader<'_>) -> ProtocolResult<Self> {
        Ok(Self {
            salt: r.read_i64()?,
            server_id: r.read_string(20)?,
            server_key_der: r.read_byte_array(Self::MAX_KEY_BYTES)?,
            should_authenticate: r.read_bool()?,
        })
    }
}

/// Serverbound Key Exchange Response (`minecraft:key`, ID = 0x01 in 26.4.1).
///
/// `signature` is a fixed 32-byte raw HMAC-SHA256 integrity digest (no VarInt length prefix).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginKeyC2s {
    pub client_key_der: Vec<u8>,
    pub signature: [u8; 32],
}

impl LoginKeyC2s {
    pub const PACKET_ID: i32 = generated_packets::login::serverbound::KEY;
    pub const MAX_KEY_BYTES: usize = 384;

    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_byte_array(&self.client_key_der);
        w.write_slice(&self.signature);
        w.into_inner()
    }

    pub fn decode(r: &mut PacketReader<'_>) -> ProtocolResult<Self> {
        let client_key_der = r.read_byte_array(Self::MAX_KEY_BYTES)?;
        let sig_slice = r.read_exact(32)?;
        let mut signature = [0u8; 32];
        signature.copy_from_slice(sig_slice);
        Ok(Self {
            client_key_der,
            signature,
        })
    }
}

/// Clientbound Setup Compression (`minecraft:setup_compression`, ID = 0x03 in 26.4.1).
///
/// Announces the threshold; compression activates after `login_acknowledged` when
/// `LoginFinishedS2c::options` includes [`CONNECTION_OPT_COMPRESSION`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginSetupCompressionS2c {
    pub threshold: i32,
}

impl LoginSetupCompressionS2c {
    pub const PACKET_ID: i32 = generated_packets::login::clientbound::SETUP_COMPRESSION;

    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_varint(self.threshold);
        w.into_inner()
    }

    pub fn decode(r: &mut PacketReader<'_>) -> ProtocolResult<Self> {
        Ok(Self {
            threshold: r.read_varint()?,
        })
    }
}

/// Clientbound Apply Options (`minecraft:apply_options`, ID = 0x06 in 26.4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoginApplyOptionsS2c {
    pub options: u8,
}

impl LoginApplyOptionsS2c {
    pub const PACKET_ID: i32 = generated_packets::login::clientbound::APPLY_OPTIONS;

    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::with_capacity(1);
        w.write_u8(self.options);
        w.into_inner()
    }

    pub fn decode(r: &mut PacketReader<'_>) -> ProtocolResult<Self> {
        Ok(Self {
            options: r.read_u8()?,
        })
    }
}

/// Serverbound Options Applied (`minecraft:options_applied`, ID = 0x05 in 26.4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoginOptionsAppliedC2s;

impl LoginOptionsAppliedC2s {
    pub const PACKET_ID: i32 = generated_packets::login::serverbound::OPTIONS_APPLIED;

    pub fn encode(&self) -> Vec<u8> {
        Vec::new()
    }

    pub fn decode(_r: &mut PacketReader<'_>) -> ProtocolResult<Self> {
        Ok(Self)
    }
}

/// Clientbound Login Finished (`minecraft:login_finished`, ID = 0x02 in 26.4.1).
///
/// Verified against `ClientboundLoginFinishedPacket.class` in MC `26.4.1`:
/// `GameProfile(uuid, name, properties)`, `sessionId: UUID`, `options: u8`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginFinishedS2c {
    pub uuid: Uuid,
    pub username: String,
    pub properties: Vec<ProfileProperty>,
    pub session_id: Uuid,
    pub options: u8,
}

impl LoginFinishedS2c {
    pub const PACKET_ID: i32 = generated_packets::login::clientbound::LOGIN_FINISHED;

    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_uuid(self.uuid);
        w.write_string(&self.username);
        w.write_varint(self.properties.len() as i32);
        for prop in &self.properties {
            w.write_string(&prop.name);
            w.write_string(&prop.value);
            match &prop.signature {
                Some(sig) => {
                    w.write_bool(true);
                    w.write_string(sig);
                }
                None => w.write_bool(false),
            }
        }
        w.write_uuid(self.session_id);
        w.write_u8(self.options);
        w.into_inner()
    }

    pub fn decode(r: &mut PacketReader<'_>) -> ProtocolResult<Self> {
        let uuid = r.read_uuid()?;
        let username = r.read_string(16)?;
        let count = r.read_usize_bounded(64)?;
        let mut properties = Vec::with_capacity(count);
        for _ in 0..count {
            let name = r.read_string(32767)?;
            let value = r.read_string(32767)?;
            let signature = if r.read_bool()? {
                Some(r.read_string(32767)?)
            } else {
                None
            };
            properties.push(ProfileProperty {
                name,
                value,
                signature,
            });
        }
        let session_id = r.read_uuid()?;
        let options = r.read_u8()?;
        Ok(Self {
            uuid,
            username,
            properties,
            session_id,
            options,
        })
    }
}

/// Clientbound Login Disconnect (`minecraft:login_disconnect`, ID = 0x00 in 26.4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginDisconnectS2c {
    pub reason_text: String,
}

impl LoginDisconnectS2c {
    pub const PACKET_ID: i32 = generated_packets::login::clientbound::LOGIN_DISCONNECT;

    pub fn encode(&self) -> ProtocolResult<Vec<u8>> {
        let json = serde_json::to_string(&StatusTextComponent {
            text: self.reason_text.clone(),
        })?;
        let mut w = PacketWriter::new();
        w.write_string(&json);
        Ok(w.into_inner())
    }
}

/// Clientbound Login Custom Query (`minecraft:custom_query`, ID = 0x04 in 26.4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginCustomQueryS2c {
    pub transaction_id: i32,
    pub channel: String,
    pub data: Vec<u8>,
}

impl LoginCustomQueryS2c {
    pub const PACKET_ID: i32 = generated_packets::login::clientbound::CUSTOM_QUERY;

    pub fn encode(&self) -> Vec<u8> {
        let mut w = PacketWriter::new();
        w.write_varint(self.transaction_id);
        w.write_string(&self.channel);
        w.write_slice(&self.data);
        w.into_inner()
    }
}

/// Serverbound Login Custom Query Answer (`minecraft:custom_query_answer`, ID = 0x02 in 26.4.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginCustomQueryAnswerC2s {
    pub transaction_id: i32,
    pub data: Option<Vec<u8>>,
}

impl LoginCustomQueryAnswerC2s {
    pub const PACKET_ID: i32 = generated_packets::login::serverbound::CUSTOM_QUERY_ANSWER;

    pub fn decode(r: &mut PacketReader<'_>) -> ProtocolResult<Self> {
        let transaction_id = r.read_varint()?;
        let data = if r.read_bool()? {
            if r.remaining() > 1_048_576 {
                return Err(ProtocolError::LengthTooLarge {
                    len: r.remaining(),
                    max: 1_048_576,
                });
            }
            Some(r.read_remaining().to_vec())
        } else {
            None
        };
        Ok(Self {
            transaction_id,
            data,
        })
    }
}

/// Encodes `ServerboundSelectTradePacket` (`c2s::SELECT_TRADE = 0x34`).
pub fn encode_select_trade(slot_index: i32) -> Vec<u8> {
    let mut w = PacketWriter::with_capacity(5);
    w.write_varint(slot_index.max(0));
    w.into_inner()
}

/// Decodes `ServerboundSelectTradePacket` (`c2s::SELECT_TRADE = 0x34`).
pub fn decode_select_trade(r: &mut PacketReader<'_>) -> ProtocolResult<i32> {
    let idx = r.read_varint()?;
    Ok(idx.max(0))
}

/// Decodes a JSON text-component disconnect reason into plain text.
pub fn decode_disconnect_reason(r: &mut PacketReader<'_>) -> ProtocolResult<String> {
    let raw = r.read_string(262144)?;
    if let Ok(desc) = serde_json::from_str::<StatusDescription>(&raw) {
        let plain = desc.as_plain_text();
        if !plain.trim().is_empty() {
            return Ok(plain);
        }
    }
    if let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw)
        && let Some(tr) = val.get("translate").and_then(|v| v.as_str())
    {
        return Ok(tr.to_owned());
    }
    Ok(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn offline_uuid_matches_vanilla_java_algorithm() {
        assert_eq!(
            offline_player_uuid("Notch").to_string(),
            "b50ad385-829d-3141-a216-7e7d7539ba7f"
        );
    }

    #[test]
    fn login_26_4_1_packets_roundtrip() {
        let key_s2c = LoginKeyS2c {
            salt: -987_654_321_012_345,
            server_id: "server".into(),
            server_key_der: vec![0x30; 44],
            should_authenticate: true,
        };
        let key_s2c_bytes = key_s2c.encode();
        let mut r = PacketReader::new(&key_s2c_bytes);
        assert_eq!(
            LoginKeyS2c::decode(&mut r).expect("decode LoginKeyS2c"),
            key_s2c
        );
        r.ensure_empty().expect("empty");

        let key_c2s = LoginKeyC2s {
            client_key_der: vec![0x30; 44],
            signature: [0x5Au8; 32],
        };
        let key_c2s_bytes = key_c2s.encode();
        // 1 byte VarInt len + 44 bytes key + fixed 32 bytes signature (no VarInt prefix)
        assert_eq!(key_c2s_bytes.len(), 1 + 44 + 32);
        let mut r = PacketReader::new(&key_c2s_bytes);
        assert_eq!(
            LoginKeyC2s::decode(&mut r).expect("decode LoginKeyC2s"),
            key_c2s
        );
        r.ensure_empty().expect("empty");

        let comp = LoginSetupCompressionS2c { threshold: 256 };
        let comp_bytes = comp.encode();
        let mut r = PacketReader::new(&comp_bytes);
        assert_eq!(
            LoginSetupCompressionS2c::decode(&mut r).expect("decode LoginSetupCompressionS2c"),
            comp
        );
        r.ensure_empty().expect("empty");

        let apply = LoginApplyOptionsS2c {
            options: CONNECTION_OPT_ENCRYPTION,
        };
        let apply_bytes = apply.encode();
        assert_eq!(apply_bytes, vec![CONNECTION_OPT_ENCRYPTION]);
        let mut r = PacketReader::new(&apply_bytes);
        assert_eq!(
            LoginApplyOptionsS2c::decode(&mut r).expect("decode LoginApplyOptionsS2c"),
            apply
        );
        r.ensure_empty().expect("empty");

        let applied = LoginOptionsAppliedC2s;
        let applied_bytes = applied.encode();
        assert!(applied_bytes.is_empty());
        let mut r = PacketReader::new(&applied_bytes);
        assert_eq!(
            LoginOptionsAppliedC2s::decode(&mut r).expect("decode LoginOptionsAppliedC2s"),
            applied
        );
        r.ensure_empty().expect("empty");

        let pkt = LoginFinishedS2c {
            uuid: Uuid::new_v4(),
            username: "SolaraDev".into(),
            properties: vec![ProfileProperty {
                name: "textures".into(),
                value: "abc".into(),
                signature: Some("sig".into()),
            }],
            session_id: Uuid::new_v4(),
            options: CONNECTION_OPT_COMPRESSION,
        };
        let bytes = pkt.encode();
        let mut r = PacketReader::new(&bytes);
        let decoded = LoginFinishedS2c::decode(&mut r).expect("decode LoginFinishedS2c");
        assert_eq!(decoded, pkt);
        r.ensure_empty().expect("empty");
    }

    #[test]
    fn parses_bungeecord_handshake_address() {
        let uid = Uuid::new_v4();
        let addr = format!(
            "play.solara.gg\0198.51.100.7\0{}\0[{{\"name\":\"textures\",\"value\":\"xyz\"}}]",
            uid.simple()
        );
        let parsed = parse_bungeecord_address(&addr).expect("parse bungee");
        assert_eq!(parsed.server_host, "play.solara.gg");
        assert_eq!(parsed.client_ip, "198.51.100.7");
        assert_eq!(parsed.uuid, uid);
        assert_eq!(parsed.properties.len(), 1);
    }
}
