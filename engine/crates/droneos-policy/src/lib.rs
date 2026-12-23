//! Learned-arm policy loader (INTERFACE-01 §5, WAVE-15 T15.4). Inference only.
//!
//! The file is untrusted input: sizes are capped before anything is allocated from
//! them. Output is a [`WaypointProposal`], never a command: the caller must pass it
//! through the validator and the guard.
//!
//! File layout choices (INTERFACE-01 leaves `layers` open):
//! - `layers`: `[{"kind": "dense"|"message", "in": n, "out": m}]`; `message` only in `gnn`.
//! - `activations`: one of `linear`, `relu`, `tanh` per layer.
//! - `weights_f32_b64`: little-endian f32, per layer `W` (row-major, out × in) then `b`.
//!   A `message` layer is `W_msg, b_msg` (in → out) then `W_upd, b_upd` (in + out → out),
//!   with `W_upd` reading `[self, mean of neighbour messages]`.
//! - `sha256`: digest of the decoded weight bytes. It detects corruption, not forgery.

use droneos_engine::export::sha256;
use serde::Deserialize;

pub const MAX_FILE_BYTES: usize = 4 << 20;
pub const MAX_LAYERS: usize = 8;
pub const MAX_DIM: usize = 512;
pub const MAX_PARAMS: usize = 1 << 18;
/// PLAN-12 swarm size.
pub const MAX_NODES: usize = 16;

#[derive(Debug, PartialEq, Eq)]
pub enum PolicyError {
    TooLarge,
    Parse(String),
    Shape(&'static str),
    Checksum,
    NonFinite,
    /// Provenance lists this held-out schedule.
    HeldOut(String),
    Input(&'static str),
}

impl std::fmt::Display for PolicyError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge => write!(f, "policy file exceeds a size cap"),
            Self::Parse(e) => write!(f, "policy file does not parse: {e}"),
            Self::Shape(why) => write!(f, "policy shape: {why}"),
            Self::Checksum => write!(f, "policy weights do not match sha256"),
            Self::NonFinite => write!(f, "non-finite value in policy weights or output"),
            Self::HeldOut(id) => write!(f, "policy was trained on held-out schedule {id}"),
            Self::Input(why) => write!(f, "policy input: {why}"),
        }
    }
}

impl std::error::Error for PolicyError {}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Arch {
    Mlp,
    Gnn,
}

#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Dense,
    Message,
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Layer {
    kind: Kind,
    #[serde(rename = "in")]
    inputs: usize,
    out: usize,
}

impl Layer {
    /// Lengths of the weight tensors in file order. Dimensions must already be capped.
    fn tensors(&self) -> Vec<usize> {
        let (i, o) = (self.inputs, self.out);
        match self.kind {
            Kind::Dense => vec![i * o, o],
            Kind::Message => vec![i * o, o, (i + o) * o, o],
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Activation {
    Linear,
    Relu,
    Tanh,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub trainer: String,
    pub engine_version: String,
    pub trained_on_schedules: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicyFile {
    format_version: u32,
    arch: Arch,
    layers: Vec<Layer>,
    activations: Vec<Activation>,
    weights_f32_b64: String,
    sha256: String,
    provenance: Provenance,
}

/// A suggestion in the scenario's `action_spec` space. Not a flight command.
#[derive(Clone, Debug, PartialEq)]
pub struct WaypointProposal {
    pub values: Vec<f32>,
}

#[derive(Clone, Debug)]
pub struct Policy {
    arch: Arch,
    layers: Vec<Layer>,
    activations: Vec<Activation>,
    weights: Vec<f32>,
    sha256: String,
    provenance: Provenance,
}

impl Policy {
    /// `held_out`: ids of every held-out schedule of the experiment.
    pub fn load(bytes: &[u8], held_out: &[&str]) -> Result<Self, PolicyError> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err(PolicyError::TooLarge);
        }
        let f: PolicyFile =
            serde_json::from_slice(bytes).map_err(|e| PolicyError::Parse(e.to_string()))?;
        if f.format_version != 1 {
            return Err(PolicyError::Shape("unsupported format_version"));
        }
        let params = check_shape(f.arch, &f.layers, f.activations.len())?;
        let raw = decode_b64(&f.weights_f32_b64, params * 4)?;
        if sha256::hex(&raw) != f.sha256 {
            return Err(PolicyError::Checksum);
        }
        let weights: Vec<f32> = raw
            .chunks_exact(4)
            .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        if !weights.iter().all(|w| w.is_finite()) {
            return Err(PolicyError::NonFinite);
        }
        if let Some(id) = f
            .provenance
            .trained_on_schedules
            .iter()
            .find(|s| held_out.contains(&s.as_str()))
        {
            return Err(PolicyError::HeldOut(id.clone()));
        }
        Ok(Self {
            arch: f.arch,
            layers: f.layers,
            activations: f.activations,
            weights,
            sha256: f.sha256,
            provenance: f.provenance,
        })
    }

    pub fn arch(&self) -> Arch {
        self.arch
    }

    /// Digest of the loaded file (for `arm: "learned:<sha256>"`).
    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    pub fn provenance(&self) -> &Provenance {
        &self.provenance
    }

    pub fn input_len(&self) -> usize {
        self.layers[0].inputs
    }

    pub fn output_len(&self) -> usize {
        self.layers[self.layers.len() - 1].out
    }

    /// One proposal per node. `neighbours[i]` lists the nodes `i` hears from
    /// (ignored by `mlp`, but still checked).
    pub fn propose(
        &self,
        obs: &[Vec<f32>],
        neighbours: &[Vec<usize>],
    ) -> Result<Vec<WaypointProposal>, PolicyError> {
        let n = obs.len();
        if n > MAX_NODES || neighbours.len() != n {
            return Err(PolicyError::Input("node count"));
        }
        if obs
            .iter()
            .any(|o| o.len() != self.input_len() || !o.iter().all(|x| x.is_finite()))
        {
            return Err(PolicyError::Input("observation length or value"));
        }
        if neighbours
            .iter()
            .any(|l| l.len() > MAX_NODES || l.iter().any(|&j| j >= n))
        {
            return Err(PolicyError::Input("neighbour index"));
        }
        let mut h = obs.to_vec();
        let mut w = self.weights.as_slice();
        for (layer, &act) in self.layers.iter().zip(&self.activations) {
            let mut take = |len| {
                let (head, tail) = w.split_at(len);
                w = tail;
                head
            };
            let t: Vec<&[f32]> = layer.tensors().into_iter().map(&mut take).collect();
            h = match layer.kind {
                Kind::Dense => h
                    .iter()
                    .map(|x| affine(t[0], t[1], x, act))
                    .collect::<Result<_, _>>()?,
                Kind::Message => {
                    let msg: Vec<Vec<f32>> = h
                        .iter()
                        .map(|x| affine(t[0], t[1], x, act))
                        .collect::<Result<_, _>>()?;
                    h.iter()
                        .zip(neighbours)
                        .map(|(x, from)| {
                            let mut joined = x.clone();
                            joined.extend((0..layer.out).map(|k| {
                                let sum: f32 = from.iter().map(|&j| msg[j][k]).sum();
                                sum / from.len().max(1) as f32
                            }));
                            affine(t[2], t[3], &joined, act)
                        })
                        .collect::<Result<_, _>>()?
                }
            };
        }
        Ok(h.into_iter()
            .map(|values| WaypointProposal { values })
            .collect())
    }

    /// Copy with every weight tensor rounded to symmetric int8 levels (E5).
    // ponytail: simulated quantisation (f32 storage and arithmetic); real int8
    // kernels only matter for the onboard latency work in PLAN-12 §10.
    pub fn quantised_int8(&self) -> Self {
        let mut out = self.clone();
        let mut rest = out.weights.as_mut_slice();
        for len in self.layers.iter().flat_map(Layer::tensors) {
            let (tensor, tail) = rest.split_at_mut(len);
            rest = tail;
            let max = tensor.iter().fold(0.0f32, |m, w| m.max(w.abs()));
            if max > 0.0 {
                let scale = max / 127.0;
                for w in tensor {
                    *w = (*w / scale).round() * scale;
                }
            }
        }
        out
    }

    /// Copy with `flips` distinct weight bits inverted, chosen by `seed` (E5).
    /// May produce non-finite weights; `propose` then refuses to emit them.
    pub fn with_bit_flips(&self, seed: u64, flips: usize) -> Self {
        let mut out = self.clone();
        let total = out.weights.len() * 32;
        let mut state = seed;
        let mut chosen = std::collections::BTreeSet::new();
        while chosen.len() < flips.min(total) {
            chosen.insert((splitmix64(&mut state) % total as u64) as usize);
        }
        for bit in chosen {
            let w = &mut out.weights[bit / 32];
            *w = f32::from_bits(w.to_bits() ^ (1 << (bit % 32)));
        }
        out
    }

    pub fn weights_bits(&self) -> Vec<u32> {
        self.weights.iter().map(|w| w.to_bits()).collect()
    }

    /// The E5 checksum guard: do the weights in memory still match the file?
    pub fn checksum_ok(&self) -> bool {
        let bytes: Vec<u8> = self.weights.iter().flat_map(|w| w.to_le_bytes()).collect();
        sha256::hex(&bytes) == self.sha256
    }
}

/// Validates the architecture and returns the parameter count.
fn check_shape(arch: Arch, layers: &[Layer], activations: usize) -> Result<usize, PolicyError> {
    if layers.is_empty() || layers.len() > MAX_LAYERS {
        return Err(PolicyError::Shape("layer count"));
    }
    if activations != layers.len() {
        return Err(PolicyError::Shape("one activation per layer"));
    }
    let dim = |d| (1..=MAX_DIM).contains(&d);
    if !layers.iter().all(|l| dim(l.inputs) && dim(l.out)) {
        return Err(PolicyError::Shape("layer dimension"));
    }
    if layers.windows(2).any(|p| p[0].out != p[1].inputs) {
        return Err(PolicyError::Shape("layers do not chain"));
    }
    if arch == Arch::Mlp && layers.iter().any(|l| l.kind == Kind::Message) {
        return Err(PolicyError::Shape("message layer in an mlp"));
    }
    let params: usize = layers.iter().flat_map(Layer::tensors).sum();
    if params > MAX_PARAMS {
        return Err(PolicyError::TooLarge);
    }
    Ok(params)
}

/// `act(W x + b)`. Fails on any non-finite sum, before `relu`/`tanh` can hide it.
fn affine(w: &[f32], b: &[f32], x: &[f32], act: Activation) -> Result<Vec<f32>, PolicyError> {
    w.chunks_exact(x.len())
        .zip(b)
        .map(|(row, &b)| {
            let z = row.iter().zip(x).map(|(w, x)| w * x).sum::<f32>() + b;
            if !z.is_finite() {
                return Err(PolicyError::NonFinite);
            }
            Ok(match act {
                Activation::Linear => z,
                Activation::Relu => z.max(0.0),
                Activation::Tanh => z.tanh(),
            })
        })
        .collect()
}

/// Padded standard base64 that must decode to exactly `len` bytes; the length is
/// checked before allocating.
fn decode_b64(s: &str, len: usize) -> Result<Vec<u8>, PolicyError> {
    let bad = PolicyError::Shape("weights_f32_b64 does not match the layers");
    let s = s.as_bytes();
    if s.len() != len.div_ceil(3) * 4 {
        return Err(bad);
    }
    let chars = len.div_ceil(3) * 4 - (len.div_ceil(3) * 3 - len);
    if !s[chars..].iter().all(|&c| c == b'=') {
        return Err(bad);
    }
    let mut out = Vec::with_capacity(len);
    let (mut acc, mut bits) = (0u32, 0);
    for &c in &s[..chars] {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return Err(bad),
        };
        acc = (acc << 6 | u32::from(v)) & 0xff_ffff;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Ok(out)
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}
