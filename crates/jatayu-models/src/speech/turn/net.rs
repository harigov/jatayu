//! The network, written out by hand: Smart Turn v3's `SmartTurnV3Model`
//! (`train.py` in pipecat-ai/smart-turn) -- Whisper-Tiny's encoder with 400
//! positions, attention pooling over its output, and a small classifier.
//!
//! - Two convolutions over the 80 x 800 spectrogram (kernel 3, padding 1;
//!   the second with stride 2), each followed by GELU, then learned
//!   positions: 400 x 384.
//! - Four pre-norm transformer layers: six heads of 64, a 1536-wide
//!   feed-forward with GELU, LayerNorm with epsilon 1e-5; then a last
//!   LayerNorm.
//! - Attention pooling: `softmax_t(tanh(h W1 + b1) W2 + b2)` weighs the 400
//!   rows into one.
//! - Classifier: 384 -> 256, LayerNorm, GELU, -> 64, GELU, -> 1, sigmoid.
//!
//! GELU is the exact one, `x/2 (1 + erf(x/sqrt 2))`, as the export has it.

use super::mel::{FRAMES, MELS};
use super::onnx::Tensor;
use crate::error::{CommandError, CommandResult, codes};
use std::collections::HashMap;
use std::ops::Range;
use std::sync::{Mutex, OnceLock};

const WIDTH: usize = 384;
const HEADS: usize = 6;
const HEAD: usize = WIDTH / HEADS;
const FFN: usize = 1536;
const LAYERS: usize = 4;
const POSITIONS: usize = FRAMES / 2;
const KERNEL: usize = 3;
const POOL: usize = 256;
const HIDDEN: usize = 256;
const HIDDEN2: usize = 64;
const EPSILON: f32 = 1e-5;

/// What the export named each layer's six projections, each stored for
/// `x W` (inputs x outputs): query, key, value, output, and the two of the
/// feed-forward. Read from the graph of the pinned file (`local::files`):
/// the export gave the transposed weights names of its own.
const PROJECTIONS: [[&str; 6]; LAYERS] = [
    ["val_17", "val_25", "val_32", "val_75", "val_79", "val_88"],
    ["val_92", "val_100", "val_107", "val_148", "val_152", "val_161"],
    ["val_165", "val_173", "val_180", "val_221", "val_225", "val_234"],
    ["val_238", "val_246", "val_253", "val_294", "val_298", "val_307"],
];
/// The pooling's two weights, likewise.
const POOL_IN: &str = "val_311";
const POOL_OUT: &str = "val_313";

fn bad(why: impl std::fmt::Display) -> CommandError {
    CommandError::new(codes::INVALID, format!("not a turn model: {why}"))
}

/// `x W + b`, `W` stored inputs x outputs.
struct Linear {
    weight: Vec<f32>,
    bias: Vec<f32>,
    inputs: usize,
    outputs: usize,
}

struct Norm {
    weight: Vec<f32>,
    bias: Vec<f32>,
}

/// A 1-D convolution, its weight `outputs x (inputs * KERNEL)`.
struct Conv {
    weight: Vec<f32>,
    bias: Vec<f32>,
    inputs: usize,
    stride: usize,
}

struct Layer {
    attention_norm: Norm,
    query: Linear,
    key: Linear,
    value: Linear,
    output: Linear,
    feed_norm: Norm,
    up: Linear,
    down: Linear,
}

pub(super) struct Net {
    conv1: Conv,
    conv2: Conv,
    positions: Vec<f32>,
    layers: Vec<Layer>,
    norm: Norm,
    pool_in: Linear,
    pool_out: Linear,
    classify: Linear,
    classify_norm: Norm,
    classify2: Linear,
    classify3: Linear,
}

/// The tensors of an export, taken by name as their shapes are checked.
struct Weights(HashMap<String, Tensor>);

impl Weights {
    fn take(&mut self, name: &str, dims: &[usize]) -> CommandResult<Vec<f32>> {
        let tensor = self.0.remove(name).ok_or_else(|| bad(format!("{name} is missing")))?;
        if tensor.dims != dims {
            return Err(bad(format!("{name} is {:?}, not {dims:?}", tensor.dims)));
        }
        Ok(tensor.data)
    }

    /// A projection the export stored for `x W`.
    fn projection(
        &mut self,
        weight: &str,
        bias: Option<&str>,
        inputs: usize,
        outputs: usize,
    ) -> CommandResult<Linear> {
        let weight = self.take(weight, &[inputs, outputs])?;
        let bias = match bias {
            Some(bias) => self.take(bias, &[outputs])?,
            None => vec![0.0; outputs],
        };
        Ok(Linear { weight, bias, inputs, outputs })
    }

    /// A PyTorch `Linear` the export kept as it was, `outputs x inputs`.
    fn linear(&mut self, name: &str, inputs: usize, outputs: usize) -> CommandResult<Linear> {
        let stored = self.take(&format!("{name}.weight"), &[outputs, inputs])?;
        let mut weight = vec![0.0; inputs * outputs];
        for o in 0..outputs {
            for i in 0..inputs {
                weight[i * outputs + o] = stored[o * inputs + i];
            }
        }
        let bias = self.take(&format!("{name}.bias"), &[outputs])?;
        Ok(Linear { weight, bias, inputs, outputs })
    }

    fn norm(&mut self, name: &str, width: usize) -> CommandResult<Norm> {
        Ok(Norm {
            weight: self.take(&format!("{name}.weight"), &[width])?,
            bias: self.take(&format!("{name}.bias"), &[width])?,
        })
    }

    fn conv(&mut self, name: &str, inputs: usize, stride: usize) -> CommandResult<Conv> {
        Ok(Conv {
            weight: self.take(&format!("{name}.weight"), &[WIDTH, inputs, KERNEL])?,
            bias: self.take(&format!("{name}.bias"), &[WIDTH])?,
            inputs,
            stride,
        })
    }
}

impl Net {
    /// The network from an export's tensors, every one checked for shape.
    pub(super) fn from_tensors(tensors: HashMap<String, Tensor>) -> CommandResult<Net> {
        let mut w = Weights(tensors);
        let e = "inner.encoder";
        let mut layers = Vec::with_capacity(LAYERS);
        for (i, [q, k, v, o, up, down]) in PROJECTIONS.iter().enumerate() {
            let l = format!("{e}.layers.{i}");
            layers.push(Layer {
                attention_norm: w.norm(&format!("{l}.self_attn_layer_norm"), WIDTH)?,
                query: w.projection(
                    q,
                    Some(&format!("{l}.self_attn.q_proj.bias")),
                    WIDTH,
                    WIDTH,
                )?,
                // Whisper's key has no bias.
                key: w.projection(k, None, WIDTH, WIDTH)?,
                value: w.projection(
                    v,
                    Some(&format!("{l}.self_attn.v_proj.bias")),
                    WIDTH,
                    WIDTH,
                )?,
                output: w.projection(
                    o,
                    Some(&format!("{l}.self_attn.out_proj.bias")),
                    WIDTH,
                    WIDTH,
                )?,
                feed_norm: w.norm(&format!("{l}.final_layer_norm"), WIDTH)?,
                up: w.projection(up, Some(&format!("{l}.fc1.bias")), WIDTH, FFN)?,
                down: w.projection(down, Some(&format!("{l}.fc2.bias")), FFN, WIDTH)?,
            });
        }
        Ok(Net {
            conv1: w.conv(&format!("{e}.conv1"), MELS, 1)?,
            conv2: w.conv(&format!("{e}.conv2"), WIDTH, 2)?,
            positions: w.take(&format!("{e}.embed_positions.weight"), &[POSITIONS, WIDTH])?,
            layers,
            norm: w.norm(&format!("{e}.layer_norm"), WIDTH)?,
            pool_in: w.projection(POOL_IN, Some("inner.pool_attention.0.bias"), WIDTH, POOL)?,
            pool_out: w.projection(POOL_OUT, Some("inner.pool_attention.2.bias"), POOL, 1)?,
            classify: w.linear("inner.classifier.0", WIDTH, HIDDEN)?,
            classify_norm: w.norm("inner.classifier.1", HIDDEN)?,
            classify2: w.linear("inner.classifier.4", HIDDEN, HIDDEN2)?,
            classify3: w.linear("inner.classifier.6", HIDDEN2, 1)?,
        })
    }

    /// How sure the network is that the speech in `features` (`MELS x
    /// FRAMES`, from [`super::mel::Mel::features`]) is a finished turn,
    /// 0.0 to 1.0.
    pub(super) fn probability(&self, features: &[f32], w: &mut Work) -> f32 {
        assert_eq!(features.len(), MELS * FRAMES);
        // Channels x time out of the convolutions, then time x channels.
        self.conv1.apply(features, FRAMES, &mut w.cols, &mut w.conv1);
        self.conv2.apply(&w.conv1, FRAMES, &mut w.cols, &mut w.conv2);
        w.hidden.resize(POSITIONS * WIDTH, 0.0);
        for t in 0..POSITIONS {
            for c in 0..WIDTH {
                w.hidden[t * WIDTH + c] =
                    w.conv2[c * POSITIONS + t] + self.positions[t * WIDTH + c];
            }
        }
        for layer in &self.layers {
            layer.apply(w);
        }
        self.norm.apply_rows(&mut w.hidden, WIDTH);

        // Attention pooling: one weight a position, softmax over time.
        self.pool_in.apply_then(&w.hidden, POSITIONS, &mut w.pool, f32::tanh);
        self.pool_out.apply(&w.pool, POSITIONS, &mut w.weights);
        softmax(&mut w.weights);
        let mut pooled = vec![0.0f32; WIDTH];
        for (t, weight) in w.weights.iter().enumerate() {
            for (p, h) in pooled.iter_mut().zip(&w.hidden[t * WIDTH..(t + 1) * WIDTH]) {
                *p += weight * h;
            }
        }

        let mut a = Vec::new();
        self.classify.apply(&pooled, 1, &mut a);
        self.classify_norm.apply_rows(&mut a, HIDDEN);
        a.iter_mut().for_each(|v| *v = gelu(*v));
        let mut b = Vec::new();
        self.classify2.apply(&a, 1, &mut b);
        b.iter_mut().for_each(|v| *v = gelu(*v));
        let mut logit = Vec::new();
        self.classify3.apply(&b, 1, &mut logit);
        1.0 / (1.0 + (-logit[0]).exp())
    }
}

/// Working space for [`Net::probability`], kept from one call to the next.
#[derive(Default)]
pub(super) struct Work {
    cols: Vec<f32>,
    conv1: Vec<f32>,
    conv2: Vec<f32>,
    hidden: Vec<f32>,
    normed: Vec<f32>,
    query: Vec<f32>,
    key: Vec<f32>,
    value: Vec<f32>,
    attended: Vec<f32>,
    projected: Vec<f32>,
    up: Vec<f32>,
    pool: Vec<f32>,
    weights: Vec<f32>,
}

impl Conv {
    /// `input`, `inputs x length`, into `out`, `WIDTH x (length / stride)`,
    /// through GELU.
    fn apply(&self, input: &[f32], length: usize, cols: &mut Vec<f32>, out: &mut Vec<f32>) {
        let outputs = length / self.stride;
        let rows = self.inputs * KERNEL;
        // Each output position's inputs, a column: row `c * 3 + j` is channel
        // `c` at `stride * t + j - 1`, zero past either end.
        cols.clear();
        cols.resize(rows * outputs, 0.0);
        for c in 0..self.inputs {
            let channel = &input[c * length..(c + 1) * length];
            for j in 0..KERNEL {
                let row = &mut cols[(c * KERNEL + j) * outputs..(c * KERNEL + j + 1) * outputs];
                for (t, to) in row.iter_mut().enumerate() {
                    if let Some(at) = (self.stride * t + j).checked_sub(1)
                        && at < length
                    {
                        *to = channel[at];
                    }
                }
            }
        }
        out.resize(WIDTH * outputs, 0.0);
        let cols = &cols[..];
        in_bands(out, outputs, |channels, band| {
            let weight = &self.weight[channels.start * rows..channels.end * rows];
            matmul(weight, cols, band, channels.len(), rows, outputs);
            for (row, bias) in band.chunks_exact_mut(outputs).zip(&self.bias[channels]) {
                row.iter_mut().for_each(|v| *v = gelu(*v + bias));
            }
        });
    }
}

impl Linear {
    /// `input`, `rows x inputs`, into `out`, `rows x outputs`.
    fn apply(&self, input: &[f32], rows: usize, out: &mut Vec<f32>) {
        self.apply_then(input, rows, out, |v| v);
    }

    /// The same, each output then put through `then`.
    fn apply_then(
        &self,
        input: &[f32],
        rows: usize,
        out: &mut Vec<f32>,
        then: impl Fn(f32) -> f32 + Sync,
    ) {
        out.resize(rows * self.outputs, 0.0);
        in_bands(out, self.outputs, |band_rows, band| {
            let input = &input[band_rows.start * self.inputs..band_rows.end * self.inputs];
            matmul(input, &self.weight, band, band_rows.len(), self.inputs, self.outputs);
            for row in band.chunks_exact_mut(self.outputs) {
                for (v, b) in row.iter_mut().zip(&self.bias) {
                    *v = then(*v + b);
                }
            }
        });
    }
}

impl Norm {
    /// Each `width`-long row of `x` to zero mean and unit variance, then
    /// scaled and shifted.
    fn apply_rows(&self, x: &mut [f32], width: usize) {
        for row in x.chunks_exact_mut(width) {
            let mean = row.iter().sum::<f32>() / width as f32;
            let var = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / width as f32;
            let scale = 1.0 / (var + EPSILON).sqrt();
            for ((v, w), b) in row.iter_mut().zip(&self.weight).zip(&self.bias) {
                *v = (*v - mean) * scale * w + b;
            }
        }
    }

    fn apply_into(&self, x: &[f32], out: &mut Vec<f32>, width: usize) {
        out.clear();
        out.extend_from_slice(x);
        self.apply_rows(out, width);
    }
}

impl Layer {
    fn apply(&self, w: &mut Work) {
        let t = POSITIONS;
        self.attention_norm.apply_into(&w.hidden, &mut w.normed, WIDTH);
        self.query.apply(&w.normed, t, &mut w.query);
        self.key.apply(&w.normed, t, &mut w.key);
        self.value.apply(&w.normed, t, &mut w.value);
        w.attended.resize(t * WIDTH, 0.0);
        let scale = 1.0 / (HEAD as f32).sqrt();
        let (query, key, value) = (&w.query[..], &w.key[..], &w.value[..]);
        // A band of queries a thread, every head of each: rows of the
        // output are the band's own.
        in_bands(&mut w.attended, WIDTH, |queries, band| {
            let rows = queries.len();
            let mut scores = vec![0.0; rows * t];
            for h in 0..HEADS {
                let at = h * HEAD;
                // Q_h K_h^T: each a 64-wide slice of a 384-wide matrix.
                strided(
                    (rows, HEAD, t),
                    (&query[queries.start * WIDTH + at..], WIDTH, 1),
                    (&key[at..], 1, WIDTH),
                    (&mut scores, t, 1),
                );
                for row in scores.chunks_exact_mut(t) {
                    row.iter_mut().for_each(|v| *v *= scale);
                    softmax(row);
                }
                strided(
                    (rows, t, HEAD),
                    (&scores, t, 1),
                    (&value[at..], WIDTH, 1),
                    (&mut band[at..], WIDTH, 1),
                );
            }
        });
        self.output.apply(&w.attended, t, &mut w.projected);
        for (h, p) in w.hidden.iter_mut().zip(&w.projected) {
            *h += p;
        }

        self.feed_norm.apply_into(&w.hidden, &mut w.normed, WIDTH);
        self.up.apply_then(&w.normed, t, &mut w.up, gelu);
        self.down.apply(&w.up, t, &mut w.projected);
        for (h, p) in w.hidden.iter_mut().zip(&w.projected) {
            *h += p;
        }
    }
}

fn softmax(x: &mut [f32]) {
    let top = x.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut sum = 0.0;
    for v in x.iter_mut() {
        *v = (*v - top).exp();
        sum += *v;
    }
    x.iter_mut().for_each(|v| *v /= sum);
}

/// The exact GELU: `x/2 (1 + erf(x / sqrt 2))`.
fn gelu(x: f32) -> f32 {
    0.5 * x * (1.0 + erf(x * std::f32::consts::FRAC_1_SQRT_2))
}

/// `erf`, from Abramowitz and Stegun 7.1.28: within 3e-7 everywhere, and
/// only products and one division, so it is quick. In `f64`, as `1 - 1/p^16`
/// would lose the small values in `f32`.
fn erf(x: f32) -> f32 {
    const A: [f64; 6] = [
        0.070_523_078_4,
        0.042_282_012_3,
        0.009_270_527_2,
        0.000_152_014_3,
        0.000_276_567_2,
        0.000_043_063_8,
    ];
    let z = f64::from(x.abs());
    let p = 1.0 + z * (A[0] + z * (A[1] + z * (A[2] + z * (A[3] + z * (A[4] + z * A[5])))));
    let p2 = p * p;
    let p4 = p2 * p2;
    let p8 = p4 * p4;
    let y = 1.0 - 1.0 / (p8 * p8);
    (y as f32).copysign(x)
}

/// `c = a * b`, all row-major and contiguous: `a` is m x k, `b` k x n, `c`
/// m x n.
fn matmul(a: &[f32], b: &[f32], c: &mut [f32], m: usize, k: usize, n: usize) {
    strided((m, k, n), (a, k, 1), (b, n, 1), (c, n, 1));
}

/// [`matmul`], its rows shared out among threads ([`in_bands`]).
pub(super) fn product(a: &[f32], b: &[f32], c: &mut [f32], m: usize, k: usize, n: usize) {
    assert_eq!(c.len(), m * n);
    in_bands(c, n, |rows, band| {
        matmul(&a[rows.start * k..rows.end * k], b, band, rows.len(), k, n)
    });
}

/// The fewest rows worth a thread of their own.
const BAND_ROWS: usize = 32;

/// The most threads one judgement takes: it is in a hurry -- somebody is
/// waiting for an answer -- and short, and past eight the bands grow too thin
/// to be worth it.
const MOST_THREADS: usize = 8;

/// `out`, rows `width` long, cut into bands of whole rows, one a thread, and
/// `f` run on each with the rows it holds. One band on this thread when there
/// are too few rows to share.
fn in_bands(out: &mut [f32], width: usize, f: impl Fn(Range<usize>, &mut [f32]) + Sync) {
    static THREADS: OnceLock<usize> = OnceLock::new();
    let threads = *THREADS.get_or_init(|| {
        std::thread::available_parallelism().map_or(1, |n| n.get()).min(MOST_THREADS)
    });
    let rows = out.len() / width;
    let bands = threads.min(rows / BAND_ROWS).max(1);
    if bands == 1 {
        return f(0..rows, out);
    }
    let per = rows.div_ceil(bands);
    // Each band waits in a slot for whichever thread takes it first.
    type Slot<'a> = Mutex<Option<(Range<usize>, &'a mut [f32])>>;
    let slots: Vec<Slot> = out
        .chunks_mut(per * width)
        .enumerate()
        .map(|(i, band)| Mutex::new(Some((i * per..i * per + band.len() / width, band))))
        .collect();
    let take = |slot: &Slot| {
        let band = slot.lock().unwrap_or_else(|e| e.into_inner()).take();
        if let Some((rows, band)) = band {
            f(rows, band);
        }
    };
    std::thread::scope(|scope| {
        for slot in &slots[1..] {
            // A thread the system will not give leaves its band to this
            // one, rather than panicking, which would take the whole
            // application with it.
            let _ = std::thread::Builder::new().spawn_scoped(scope, move || take(slot));
        }
        // The first band, and any no thread has taken yet.
        slots.iter().for_each(take);
    });
}

/// `c = a * b` for matrices laid out by their strides, `(slice, row stride,
/// column stride)`, with `(m, k, n)` their sizes: `a` m x k, `b` k x n, `c`
/// m x n.
fn strided(
    (m, k, n): (usize, usize, usize),
    (a, rsa, csa): (&[f32], usize, usize),
    (b, rsb, csb): (&[f32], usize, usize),
    (c, rsc, csc): (&mut [f32], usize, usize),
) {
    if m == 0 || k == 0 || n == 0 {
        c.iter_mut().for_each(|v| *v = 0.0);
        return;
    }
    let last = |rows: usize, cols: usize, rs: usize, cs: usize| (rows - 1) * rs + (cols - 1) * cs;
    assert!(last(m, k, rsa, csa) < a.len());
    assert!(last(k, n, rsb, csb) < b.len());
    assert!(last(m, n, rsc, csc) < c.len());
    let s = |v: usize| isize::try_from(v).expect("a stride that fits");
    // SAFETY: the asserts above bound every index sgemm reads or writes for
    // these sizes and strides.
    unsafe {
        matrixmultiply::sgemm(
            m,
            k,
            n,
            1.0,
            a.as_ptr(),
            s(rsa),
            s(csa),
            b.as_ptr(),
            s(rsb),
            s(csb),
            0.0,
            c.as_mut_ptr(),
            s(rsc),
            s(csc),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn erf_is_close_everywhere() {
        // Values of erf to eight places.
        for (x, want) in [
            (0.0f32, 0.0f32),
            (0.1, 0.112_462_92),
            (0.5, 0.520_499_9),
            (1.0, 0.842_700_8),
            (2.0, 0.995_322_3),
            (-1.5, -0.966_105_15),
            (4.0, 0.999_999_98),
            (30.0, 1.0),
        ] {
            assert!((erf(x) - want).abs() < 4e-7, "erf({x}) = {}", erf(x));
        }
    }

    #[test]
    fn a_strided_product_is_a_product() {
        // 2x3 times the transpose of a 2x3 laid out row-major.
        let a = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let mut c = [0.0; 4];
        strided((2, 3, 2), (&a, 3, 1), (&a, 1, 3), (&mut c, 2, 1));
        assert_eq!(c, [14.0, 32.0, 32.0, 77.0]);
        let mut d = [0.0; 4];
        matmul(&[1.0, 2.0, 3.0, 4.0], &[5.0, 6.0, 7.0, 8.0], &mut d, 2, 2, 2);
        assert_eq!(d, [19.0, 22.0, 43.0, 50.0]);
    }

    #[test]
    fn a_product_shared_among_threads_is_the_same_product() {
        let (m, k, n) = (300, 7, 5);
        let a: Vec<f32> = (0..m * k).map(|i| (i % 13) as f32 - 6.0).collect();
        let b: Vec<f32> = (0..k * n).map(|i| (i % 7) as f32 * 0.5).collect();
        let (mut one, mut shared) = (vec![0.0; m * n], vec![0.0; m * n]);
        matmul(&a, &b, &mut one, m, k, n);
        product(&a, &b, &mut shared, m, k, n);
        assert_eq!(one, shared);
    }

    #[test]
    fn a_convolution_pads_and_strides() {
        // One input channel, every output channel the same [1, 2, 3] kernel.
        let conv = Conv {
            weight: (0..WIDTH).flat_map(|_| [1.0, 2.0, 3.0]).collect(),
            bias: vec![0.0; WIDTH],
            inputs: 1,
            stride: 2,
        };
        let (mut cols, mut out) = (Vec::new(), Vec::new());
        conv.apply(&[1.0, 1.0, 1.0, 1.0], 4, &mut cols, &mut out);
        // Positions 0 and 2: [0,1,1] -> 5, [1,1,1] -> 6, through GELU.
        assert_eq!(out.len(), WIDTH * 2);
        assert!((out[0] - gelu(5.0)).abs() < 1e-6 && (out[1] - gelu(6.0)).abs() < 1e-6);
    }
}
