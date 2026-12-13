// Wire format reversed from libcocos2djs.so:
//   NetManager::SendPacket 0x9002a4 (10-byte header), ProcessInputStream 0x90092c (XOR key).
// header: u16 id | u32 reserved | u24 body_len | u8 flags, whole packet XORed with KEY.

pub const KEY: &[u8; 13] = b"Pinot20161213";
pub const MAGIC: &[u8; 3] = b"$-$";
pub const HEADER: usize = 10;
pub const MAX_BODY: usize = 0x60000;

pub const CL_ASK_LOGIN: u16 = 450;
pub const LC_RET_CHAR_LOGIN: u16 = 403;
pub const GC_JSON_CMD: u16 = 3;
// Network.init 的 registerScriptHandler 索引：1=onCallback(json)、
// 2=onNetworkState、3=onConnectGameServer、4=onPbCallback(protobuf)。
// 带 pb 的回包（cmd 10/11 战报）走包 id 3 = GCJsonCmd，body 同时带 json 段与
// pb 段：C++ GCJsonCmdHandler 把 json 交 handler 1、pb 交 handler 4，两条回调
// 都清 m_bNeedResendCmd。**json 段必须是合法非空串（服务端用 "{}"）**：真·空串
// （json_len=0）会让 onCallback 报 error+return 且不清重发标志 -> 客户端反复
// 重发、弹「网络不给力」（11-16 实机复现）。实机验证 "{}"+pb 战报卡牌正常显示。
#[allow(dead_code)]
pub const GC_PB_CMD: u16 = 4;
pub const CG_CONNECT: u16 = 501;
pub const CG_JSON_CMD: u16 = 505;

pub fn mask(buf: &mut [u8]) {
    for (i, b) in buf.iter_mut().enumerate() {
        *b ^= KEY[i % KEY.len()];
    }
}

#[derive(Clone, Debug)]
pub struct Packet {
    pub id: u16,
    pub flags: u8,
    pub body: Vec<u8>,
}

impl Packet {
    pub fn new(id: u16, body: Vec<u8>) -> Self {
        Packet { id, flags: 0, body }
    }

    pub fn encode(&self) -> Vec<u8> {
        let len = self.body.len();
        let mut out = Vec::with_capacity(MAGIC.len() + HEADER + len);
        // Client-side SocketInputStream::Find scans each tick for this cleartext
        // marker before it parses a header; without it every reply is discarded.
        out.extend_from_slice(MAGIC);
        let start = out.len();
        out.extend_from_slice(&self.id.to_le_bytes());
        out.extend_from_slice(&[0, 0, 0, 0]);
        out.push((len & 0xff) as u8);
        out.push(((len >> 8) & 0xff) as u8);
        out.push(((len >> 16) & 0xff) as u8);
        out.push(self.flags);
        out.extend_from_slice(&self.body);
        mask(&mut out[start..]);
        out
    }

    pub fn name(&self) -> &'static str {
        match self.id {
            CL_ASK_LOGIN => "CLAskLogin",
            LC_RET_CHAR_LOGIN => "LCRetCharLogin",
            GC_JSON_CMD => "GCJsonCmd",
            GC_PB_CMD => "GCJsonPbCmd",
            CG_CONNECT => "CGConnect",
            CG_JSON_CMD => "CGJsonCmd",
            _ => "Unknown",
        }
    }
}

pub struct Header {
    pub id: u16,
    pub body_len: usize,
    pub flags: u8,
}

pub fn peek_header(buf: &[u8]) -> Option<Header> {
    if buf.len() < HEADER {
        return None;
    }
    let mut h = [0u8; HEADER];
    h.copy_from_slice(&buf[..HEADER]);
    mask(&mut h);
    Some(Header {
        id: u16::from_le_bytes([h[0], h[1]]),
        body_len: h[6] as usize | ((h[7] as usize) << 8) | ((h[8] as usize) << 16),
        flags: h[9],
    })
}

pub fn u32_at(body: &[u8], off: usize) -> Option<u32> {
    let s = body.get(off..off + 4)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub fn put_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

pub fn put_fixed_str(out: &mut Vec<u8>, s: &str, width: usize) {
    let b = s.as_bytes();
    let n = b.len().min(width);
    out.extend_from_slice(&b[..n]);
    out.resize(out.len() + (width - n), 0);
}

// CGJsonCmd / GCJsonCmd share: u32 cmd_id, u32 json_len, json bytes
// GCJsonCmd appends: u32 pb_len, pb bytes
pub struct JsonCmd {
    pub cmd_id: u32,
    pub json: Vec<u8>,
    pub pb: Vec<u8>,
}

pub fn decode_cg_json(body: &[u8]) -> Option<JsonCmd> {
    let cmd_id = u32_at(body, 0)?;
    let len = u32_at(body, 4)? as usize;
    if len > MAX_BODY || 8 + len > body.len() {
        return None;
    }
    Some(JsonCmd {
        cmd_id,
        json: body[8..8 + len].to_vec(),
        pb: Vec::new(),
    })
}

pub fn encode_gc_json(cmd: &JsonCmd) -> Vec<u8> {
    let mut out = Vec::with_capacity(12 + cmd.json.len() + cmd.pb.len());
    put_u32(&mut out, cmd.cmd_id);
    put_u32(&mut out, cmd.json.len() as u32);
    out.extend_from_slice(&cmd.json);
    put_u32(&mut out, cmd.pb.len() as u32);
    out.extend_from_slice(&cmd.pb);
    out
}

// pb-only layout: u32 cmd_id, u32 pb_len, pb bytes (no json segment).
// 仅作通道实验备用；正式回包走 encode_gc_json 且把 json 段留空。
#[allow(dead_code)]
pub fn encode_gc_pb(cmd: &JsonCmd) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + cmd.pb.len());
    put_u32(&mut out, cmd.cmd_id);
    put_u32(&mut out, cmd.pb.len() as u32);
    out.extend_from_slice(&cmd.pb);
    out
}
