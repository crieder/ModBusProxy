//! Modbus-TCP framing (MBAP header) and exception PDUs.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt};

pub const EX_ILLEGAL_FUNCTION: u8 = 0x01;
pub const EX_ILLEGAL_ADDRESS: u8 = 0x02;
pub const EX_ILLEGAL_VALUE: u8 = 0x03;
pub const EX_GATEWAY_TARGET: u8 = 0x0B;

pub fn is_read(fc: u8) -> bool {
    (1..=4).contains(&fc)
}

pub fn is_write(fc: u8) -> bool {
    matches!(fc, 5 | 6 | 15 | 16)
}

pub fn exception_pdu(fc: u8, code: u8) -> Vec<u8> {
    vec![fc | 0x80, code]
}

/// Read one Modbus-TCP frame. Returns (tid, unit, pdu). A bad header gives InvalidData.
pub async fn read_frame<R: AsyncRead + Unpin>(r: &mut R) -> io::Result<(u16, u8, Vec<u8>)> {
    let mut head = [0u8; 7];
    r.read_exact(&mut head).await?;
    let tid = u16::from_be_bytes([head[0], head[1]]);
    let proto = u16::from_be_bytes([head[2], head[3]]);
    let length = u16::from_be_bytes([head[4], head[5]]);
    let unit = head[6];
    if proto != 0 || !(2..=254).contains(&length) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("invalid MBAP header proto={proto} len={length}"),
        ));
    }
    let mut pdu = vec![0u8; length as usize - 1];
    r.read_exact(&mut pdu).await?;
    Ok((tid, unit, pdu))
}

pub fn build_frame(tid: u16, unit: u8, pdu: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(7 + pdu.len());
    out.extend_from_slice(&tid.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&((pdu.len() + 1) as u16).to_be_bytes());
    out.push(unit);
    out.extend_from_slice(pdu);
    out
}

/// PDU for a register/coil read.
pub fn read_pdu(fc: u8, addr: u16, qty: u16) -> Vec<u8> {
    let mut p = vec![fc];
    p.extend_from_slice(&addr.to_be_bytes());
    p.extend_from_slice(&qty.to_be_bytes());
    p
}

pub fn u16_at(b: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([b[i], b[i + 1]])
}

/// Text for an I/O error, worded so the failure statistics can classify it
/// (reset, timeout, nicht_verbunden, sonstige) like the earlier version did.
pub fn io_error_text(e: &io::Error) -> String {
    use io::ErrorKind::*;
    match e.kind() {
        UnexpectedEof => "IncompleteReadError: Gerät hat die Verbindung geschlossen".into(),
        ConnectionReset | ConnectionAborted => format!("ConnectionResetError: {e}"),
        BrokenPipe => format!("Broken pipe: {e}"),
        TimedOut => "TimeoutError".into(),
        _ => format!("{:?}: {e}", e.kind()),
    }
}
