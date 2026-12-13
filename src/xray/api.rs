//! gRPC client for the xray API. Messages are written by hand from Xray-core's .proto files
//! (no protoc needed). Fields checked against tag v26.11.9.

use crate::util::Result;
use prost::Message;
use std::time::Duration;
use tonic::codegen::http::uri::PathAndQuery;
use tonic::transport::{Channel, Endpoint};

#[derive(Clone, PartialEq, Message)]
pub struct TypedMessage {
    #[prost(string, tag = "1")]
    pub r#type: String,
    #[prost(bytes = "vec", tag = "2")]
    pub value: Vec<u8>,
}

#[derive(Clone, PartialEq, Message)]
pub struct ProtoUser {
    #[prost(uint32, tag = "1")]
    pub level: u32,
    #[prost(string, tag = "2")]
    pub email: String,
    #[prost(message, optional, tag = "3")]
    pub account: Option<TypedMessage>,
}

#[derive(Clone, PartialEq, Message)]
struct AddUserOperation {
    #[prost(message, optional, tag = "1")]
    user: Option<ProtoUser>,
}

#[derive(Clone, PartialEq, Message)]
struct RemoveUserOperation {
    #[prost(string, tag = "1")]
    email: String,
}

#[derive(Clone, PartialEq, Message)]
struct AlterInboundRequest {
    #[prost(string, tag = "1")]
    tag: String,
    #[prost(message, optional, tag = "2")]
    operation: Option<TypedMessage>,
}

#[derive(Clone, PartialEq, Message)]
struct Empty {}

// --- protocol accounts ---
#[derive(Clone, PartialEq, Message)]
struct VlessAccount {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(string, tag = "2")]
    flow: String,
    #[prost(string, tag = "3")]
    encryption: String,
}

#[derive(Clone, PartialEq, Message)]
struct SecurityConfig {
    #[prost(int32, tag = "1")]
    r#type: i32,
}

#[derive(Clone, PartialEq, Message)]
struct VmessAccount {
    #[prost(string, tag = "1")]
    id: String,
    #[prost(message, optional, tag = "3")]
    security_settings: Option<SecurityConfig>,
}

#[derive(Clone, PartialEq, Message)]
struct TrojanAccount {
    #[prost(string, tag = "1")]
    password: String,
}

#[derive(Clone, PartialEq, Message)]
struct SsAccount {
    #[prost(string, tag = "1")]
    password: String,
    #[prost(int32, tag = "2")]
    cipher_type: i32,
    #[prost(bool, tag = "3")]
    iv_check: bool,
}

#[derive(Clone, PartialEq, Message)]
struct Ss2022Account {
    #[prost(string, tag = "1")]
    key: String,
}

// --- stats ---
#[derive(Clone, PartialEq, Message)]
struct QueryStatsRequest {
    #[prost(string, tag = "1")]
    pattern: String,
    #[prost(bool, tag = "2")]
    reset: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct Stat {
    #[prost(string, tag = "1")]
    pub name: String,
    #[prost(int64, tag = "2")]
    pub value: i64,
}

#[derive(Clone, PartialEq, Message)]
struct QueryStatsResponse {
    #[prost(message, repeated, tag = "1")]
    stat: Vec<Stat>,
}

#[derive(Clone, PartialEq, Message)]
pub struct SysStats {
    #[prost(uint32, tag = "1")]
    pub num_goroutine: u32,
    #[prost(uint32, tag = "2")]
    pub num_gc: u32,
    #[prost(uint64, tag = "3")]
    pub alloc: u64,
    #[prost(uint64, tag = "4")]
    pub total_alloc: u64,
    #[prost(uint64, tag = "5")]
    pub sys: u64,
    #[prost(uint64, tag = "6")]
    pub mallocs: u64,
    #[prost(uint64, tag = "7")]
    pub frees: u64,
    #[prost(uint64, tag = "8")]
    pub live_objects: u64,
    #[prost(uint64, tag = "9")]
    pub pause_total_ns: u64,
    #[prost(uint32, tag = "10")]
    pub uptime: u32,
}

#[derive(Clone, PartialEq, Message)]
struct GetUsersStatsRequest {
    #[prost(bool, tag = "1")]
    include_traffic: bool,
    #[prost(bool, tag = "2")]
    reset: bool,
}

#[derive(Clone, PartialEq, Message)]
pub struct OnlineIpEntry {
    #[prost(string, tag = "1")]
    pub ip: String,
    #[prost(int64, tag = "2")]
    pub last_seen: i64,
}

#[derive(Clone, PartialEq, Message)]
pub struct UserStat {
    #[prost(string, tag = "1")]
    pub email: String,
    #[prost(message, repeated, tag = "2")]
    pub ips: Vec<OnlineIpEntry>,
}

#[derive(Clone, PartialEq, Message)]
struct GetUsersStatsResponse {
    #[prost(message, repeated, tag = "1")]
    users: Vec<UserStat>,
}

/// User credentials for a specific inbound protocol.
pub enum Account<'a> {
    Vless { id: &'a str, flow: &'a str },
    Vmess { id: &'a str },
    Trojan { password: &'a str },
    Shadowsocks { password: &'a str, method: &'a str },
    Shadowsocks2022 { key: &'a str },
}

impl Account<'_> {
    fn typed(&self) -> TypedMessage {
        let (t, v) = match self {
            Account::Vless { id, flow } => (
                "xray.proxy.vless.Account",
                VlessAccount { id: id.to_string(), flow: flow.to_string(), encryption: "none".into() }
                    .encode_to_vec(),
            ),
            Account::Vmess { id } => (
                "xray.proxy.vmess.Account",
                // SecurityType AUTO = 2
                VmessAccount { id: id.to_string(), security_settings: Some(SecurityConfig { r#type: 2 }) }
                    .encode_to_vec(),
            ),
            Account::Trojan { password } => (
                "xray.proxy.trojan.Account",
                TrojanAccount { password: password.to_string() }.encode_to_vec(),
            ),
            Account::Shadowsocks { password, method } => {
                let cipher = match *method {
                    "aes-128-gcm" => 5,
                    "aes-256-gcm" => 6,
                    "chacha20-poly1305" | "chacha20-ietf-poly1305" => 7,
                    "xchacha20-poly1305" | "xchacha20-ietf-poly1305" => 8,
                    _ => 0,
                };
                (
                    "xray.proxy.shadowsocks.Account",
                    SsAccount { password: password.to_string(), cipher_type: cipher, iv_check: false }
                        .encode_to_vec(),
                )
            }
            Account::Shadowsocks2022 { key } => (
                "xray.proxy.shadowsocks_2022.Account",
                Ss2022Account { key: key.to_string() }.encode_to_vec(),
            ),
        };
        TypedMessage { r#type: t.into(), value: v }
    }
}

#[derive(Clone)]
pub struct XrayApi {
    ch: Channel,
}

impl XrayApi {
    /// Lazy connection: the channel reconnects by itself after an xray restart.
    pub fn new(port: u16) -> Result<Self> {
        let ch = Endpoint::from_shared(format!("http://127.0.0.1:{port}"))
            .map_err(|e| e.to_string())?
            .connect_timeout(Duration::from_secs(2))
            .timeout(Duration::from_secs(10))
            .connect_lazy();
        Ok(XrayApi { ch })
    }

    async fn call<Req, Resp>(&self, path: &'static str, req: Req) -> Result<Resp>
    where
        Req: Message + Send + Sync + 'static,
        Resp: Message + Default + Send + Sync + 'static,
    {
        let mut g = tonic::client::Grpc::new(self.ch.clone());
        g.ready().await.map_err(|e| format!("xray api: {e}"))?;
        let codec = tonic::codec::ProstCodec::<Req, Resp>::default();
        let r = g
            .unary(tonic::Request::new(req), PathAndQuery::from_static(path), codec)
            .await?;
        Ok(r.into_inner())
    }

    pub async fn add_user(&self, tag: &str, email: &str, acc: &Account<'_>) -> Result<()> {
        let op = AddUserOperation {
            user: Some(ProtoUser { level: 0, email: email.into(), account: Some(acc.typed()) }),
        };
        let req = AlterInboundRequest {
            tag: tag.into(),
            operation: Some(TypedMessage {
                r#type: "xray.app.proxyman.command.AddUserOperation".into(),
                value: op.encode_to_vec(),
            }),
        };
        match self
            .call::<_, Empty>("/xray.app.proxyman.command.HandlerService/AlterInbound", req)
            .await
        {
            Ok(_) => Ok(()),
            Err(e) if e.0.contains("already exists") => Ok(()),
            Err(e) => Err(e),
        }
    }

    pub async fn remove_user(&self, tag: &str, email: &str) -> Result<()> {
        let op = RemoveUserOperation { email: email.into() };
        let req = AlterInboundRequest {
            tag: tag.into(),
            operation: Some(TypedMessage {
                r#type: "xray.app.proxyman.command.RemoveUserOperation".into(),
                value: op.encode_to_vec(),
            }),
        };
        match self
            .call::<_, Empty>("/xray.app.proxyman.command.HandlerService/AlterInbound", req)
            .await
        {
            Ok(_) => Ok(()),
            Err(e) if e.0.contains("not found") => Ok(()),
            Err(e) => Err(e),
        }
    }

    /// All counters, with reset (so we get deltas).
    pub async fn query_stats(&self, reset: bool) -> Result<Vec<Stat>> {
        let r: QueryStatsResponse = self
            .call(
                "/xray.app.stats.command.StatsService/QueryStats",
                QueryStatsRequest { pattern: String::new(), reset },
            )
            .await?;
        Ok(r.stat)
    }

    pub async fn sys_stats(&self) -> Result<SysStats> {
        self.call("/xray.app.stats.command.StatsService/GetSysStats", Empty {}).await
    }

    /// Online users with IP addresses (needs statsUserOnline in policy).
    pub async fn online_users(&self) -> Result<Vec<UserStat>> {
        let r: GetUsersStatsResponse = self
            .call(
                "/xray.app.stats.command.StatsService/GetUsersStats",
                GetUsersStatsRequest { include_traffic: false, reset: false },
            )
            .await?;
        Ok(r.users)
    }
}
