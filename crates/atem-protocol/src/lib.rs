//! ATEM daemon-protocol client core — port of `sofie-atem-connection`
//! (MIT, Sofie-Automation) per ARCH §10 / Appendix E.3.
//!
//! STATUS (M0): module scaffold only. Wire framing/serialization is frozen
//! from oracle captures against the real ATEM Mini Pro (Phase 0 harness);
//! until then command encoding returns `NotImplemented` rather than
//! guessing bytes. Types below mirror the upstream state model's surface
//! (video mode, inputs, transition, keyers, media pool, streaming).

use protokit::{Error, Result};

/// Default ATEM daemon TCP port (upstream `atem-connection`).
pub const ATEM_PORT: u16 = 9990;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectionParams {
    pub host: String,
    pub port: u16,
}

impl Default for ConnectionParams {
    fn default() -> Self {
        ConnectionParams { host: "192.168.1.37".into(), port: ATEM_PORT }
    }
}

/// Switcher video standard. Names mirror ATEM Software Control values;
/// wire encoding lands with the Phase 0 oracle freeze (not assumed here).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoMode {
    P1080p60,
    P1080p5994,
    P1080p50,
    P1080p30,
    P1080p25,
    Other(u8),
}

impl VideoMode {
    pub fn fps(self) -> Option<f32> {
        Some(match self {
            VideoMode::P1080p60 => 60.0,
            VideoMode::P1080p5994 => 59.94,
            VideoMode::P1080p50 => 50.0,
            VideoMode::P1080p30 => 30.0,
            VideoMode::P1080p25 => 25.0,
            VideoMode::Other(_) => return None,
        })
    }

    /// 60p lock (D14): true only for exact 60.00.
    pub fn is_60p(self) -> bool {
        self.fps() == Some(60.0)
    }
}

/// Streaming encoder state as reported by the switcher (§10.5).
/// Field names mirror upstream `StreamingStatsCommand` surface;
/// wire decoding lands with oracle fixtures.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StreamingStats {
    pub active: bool,
    pub bitrate_kbps: u32,
    /// 0..=100 as reported by the device.
    pub cache_used_percent: u32,
    pub uptime_secs: u64,
}

/// One switcher connection. Wire implementation pending Phase 0 oracle
/// freeze — every operation currently reports `NotImplemented` honestly.
#[derive(Debug)]
pub struct AtemConnection {
    pub params: ConnectionParams,
}

impl AtemConnection {
    pub fn new(params: ConnectionParams) -> Self {
        Self { params }
    }

    fn pending<T>(&self, what: &'static str) -> Result<T> {
        Err(Error::NotImplemented(what))
    }

    pub fn connect(&mut self) -> Result<()> {
        self.pending("atem connect (awaiting Phase 0 oracle freeze)")
    }

    pub fn set_preview(&mut self, _input: u8) -> Result<()> {
        self.pending("atem preview select (awaiting oracle freeze)")
    }

    pub fn set_program(&mut self, _input: u8) -> Result<()> {
        self.pending("atem program select (awaiting oracle freeze)")
    }

    pub fn streaming_stats(&mut self) -> Result<StreamingStats> {
        self.pending("atem streaming stats (awaiting oracle freeze)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sixty_p_lock_is_exact() {
        assert!(VideoMode::P1080p60.is_60p());
        assert!(!VideoMode::P1080p5994.is_60p());
        assert!(!VideoMode::P1080p50.is_60p());
    }

    #[test]
    fn unimplemented_is_honest() {
        let mut c = AtemConnection::new(ConnectionParams::default());
        assert!(matches!(c.connect(), Err(Error::NotImplemented(_))));
        assert_eq!(c.params.port, 9990);
    }
}
