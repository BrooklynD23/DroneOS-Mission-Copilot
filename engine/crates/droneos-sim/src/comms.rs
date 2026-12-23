//! Lossy link: Gilbert-Elliott loss, latency queue, bit corruption, CRC-32.
//! Parameter names follow INTERFACE-01 §5; default values are assumptions.

use crate::rng::Rng;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkParams {
    /// Good -> bad and bad -> good transition probability per packet.
    pub p_gb: f64,
    pub p_bg: f64,
    pub loss_good: f64,
    pub loss_bad: f64,
    pub latency_ms: f64,
    pub jitter_ms: f64,
    /// Bit error rate.
    pub ber: f64,
    pub range_m: f64,
}

impl LinkParams {
    /// No loss unless the link is forced into the bad state.
    pub const PERFECT: Self = Self {
        p_gb: 0.0,
        p_bg: 1.0,
        loss_good: 0.0,
        loss_bad: 1.0,
        latency_ms: 0.0,
        jitter_ms: 0.0,
        ber: 0.0,
        range_m: 2_000.0,
    };
    /// Assumption (not measured): a mildly bursty radio link.
    pub const NOMINAL: Self = Self {
        p_gb: 0.02,
        p_bg: 0.3,
        loss_good: 0.01,
        loss_bad: 0.9,
        latency_ms: 80.0,
        jitter_ms: 20.0,
        ber: 1e-6,
        range_m: 2_000.0,
    };

    /// One Gilbert-Elliott step; returns whether the packet is lost and updates
    /// `bad`. `forced_bad` (terrain shadow, out of range) pins the bad state.
    pub(crate) fn lose(&self, bad: &mut bool, forced_bad: bool, rng: &mut Rng) -> bool {
        let flip = rng.chance(if *bad { self.p_bg } else { self.p_gb });
        *bad = forced_bad || (*bad != flip);
        rng.chance(if *bad { self.loss_bad } else { self.loss_good })
    }
}

/// CRC-32 (IEEE 802.3, reflected).
pub fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |mut c, b| {
        c ^= u32::from(*b);
        for _ in 0..8 {
            c = (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg());
        }
        c
    })
}

/// One direction of a link carrying framed payloads.
#[derive(Clone, Debug)]
pub struct Channel {
    pub params: LinkParams,
    bad: bool,
    queue: Vec<(f64, Vec<u8>)>,
    crc_failures: u64,
}

impl Channel {
    pub fn new(params: LinkParams) -> Self {
        Self {
            params,
            bad: false,
            queue: Vec::new(),
            crc_failures: 0,
        }
    }

    pub fn send(&mut self, t_s: f64, payload: &[u8], forced_bad: bool, rng: &mut Rng) {
        let p = self.params;
        if p.lose(&mut self.bad, forced_bad, rng) {
            return;
        }
        let mut frame = payload.to_vec();
        frame.extend(crc32(payload).to_le_bytes());
        if p.ber > 0.0 {
            for byte in &mut frame {
                for bit in 0..8 {
                    if rng.chance(p.ber) {
                        *byte ^= 1 << bit;
                    }
                }
            }
        }
        let delay_ms = p.latency_ms + p.jitter_ms * rng.uniform();
        self.queue.push((t_s + delay_ms / 1000.0, frame));
    }

    /// Payloads that have arrived by `t_s` with a good CRC, in arrival order.
    pub fn receive(&mut self, t_s: f64) -> Vec<Vec<u8>> {
        self.queue.sort_by(|a, b| a.0.total_cmp(&b.0));
        let n = self.queue.partition_point(|(at, _)| *at <= t_s);
        let mut out = Vec::new();
        for (_, mut frame) in self.queue.drain(..n) {
            let crc = frame.split_off(frame.len() - 4);
            if crc == crc32(&frame).to_le_bytes() {
                out.push(frame);
            } else {
                self.crc_failures += 1;
            }
        }
        out
    }

    pub fn crc_failures(&self) -> u64 {
        self.crc_failures
    }
}
