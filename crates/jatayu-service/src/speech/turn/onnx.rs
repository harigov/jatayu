//! The weights in an ONNX file, and nothing else: enough of the protobuf
//! wire format to find `ModelProto.graph.initializer` and read each float
//! tensor's name, shape and data.
//!
//! The graph itself is not read. [`super::net`] is the graph, written out by
//! hand, and the file it reads is pinned by its SHA-256
//! (`local::files`), so the tensors' names -- some of them the exporter's
//! own, such as `val_17` -- name the same tensors every time.

use crate::error::{CommandError, CommandResult, codes};
use std::collections::HashMap;

/// One float tensor: its shape, and its values in row-major order.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Tensor {
    pub(crate) dims: Vec<usize>,
    pub(crate) data: Vec<f32>,
}

fn bad(why: impl std::fmt::Display) -> CommandError {
    CommandError::new(codes::INVALID, format!("not a turn model: {why}"))
}

/// `ModelProto.graph`, `GraphProto.initializer`, and in `TensorProto` the
/// fields read here.
const MODEL_GRAPH: u64 = 7;
const GRAPH_INITIALIZER: u64 = 5;
const TENSOR_DIMS: u64 = 1;
const TENSOR_DATA_TYPE: u64 = 2;
const TENSOR_FLOAT_DATA: u64 = 4;
const TENSOR_NAME: u64 = 8;
const TENSOR_RAW_DATA: u64 = 9;
const TENSOR_DATA_LOCATION: u64 = 14;

/// `TensorProto.DataType.FLOAT`.
const FLOAT: u64 = 1;
/// `TensorProto.DataLocation.EXTERNAL`: the data is in another file.
const EXTERNAL: u64 = 1;

/// What a field holds, by its wire type.
enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    /// Fixed 32 or 64 bits: read past, never wanted here.
    Fixed,
}

/// Fields of one protobuf message, in order.
struct Fields<'a> {
    rest: &'a [u8],
}

impl<'a> Fields<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    fn varint(&mut self) -> CommandResult<u64> {
        let mut value = 0u64;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) =
                self.rest.split_first().ok_or_else(|| bad("a number is cut short"))?;
            self.rest = rest;
            value |= u64::from(byte & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
        }
        Err(bad("a number runs on too long"))
    }

    fn take(&mut self, n: usize) -> CommandResult<&'a [u8]> {
        if self.rest.len() < n {
            return Err(bad("a field runs past the end"));
        }
        let (taken, rest) = self.rest.split_at(n);
        self.rest = rest;
        Ok(taken)
    }

    /// The next field and its value, or `None` at the end of the message.
    fn next(&mut self) -> CommandResult<Option<(u64, Value<'a>)>> {
        if self.rest.is_empty() {
            return Ok(None);
        }
        let key = self.varint()?;
        let value = match key & 7 {
            0 => Value::Varint(self.varint()?),
            1 => {
                self.take(8)?;
                Value::Fixed
            }
            2 => {
                let n = usize::try_from(self.varint()?).map_err(|_| bad("a field is too long"))?;
                Value::Bytes(self.take(n)?)
            }
            5 => {
                self.take(4)?;
                Value::Fixed
            }
            other => return Err(bad(format!("wire type {other}"))),
        };
        Ok(Some((key >> 3, value)))
    }
}

/// Every float tensor among the graph's initializers, by name. Tensors of
/// any other type (the exporter's integer constants) are left out.
pub(crate) fn initializers(bytes: &[u8]) -> CommandResult<HashMap<String, Tensor>> {
    let mut model = Fields::new(bytes);
    let mut out = HashMap::new();
    let mut found_graph = false;
    while let Some((field, value)) = model.next()? {
        if let (MODEL_GRAPH, Value::Bytes(graph)) = (field, value) {
            found_graph = true;
            let mut graph = Fields::new(graph);
            while let Some((field, value)) = graph.next()? {
                if let (GRAPH_INITIALIZER, Value::Bytes(tensor)) = (field, value)
                    && let Some((name, tensor)) = tensor_of(tensor)?
                {
                    out.insert(name, tensor);
                }
            }
        }
    }
    if !found_graph {
        return Err(bad("there is no graph"));
    }
    Ok(out)
}

/// One `TensorProto`, if it holds floats.
fn tensor_of(bytes: &[u8]) -> CommandResult<Option<(String, Tensor)>> {
    let mut fields = Fields::new(bytes);
    let (mut dims, mut kind, mut name) = (Vec::new(), 0, String::new());
    let (mut raw, mut floats): (Option<&[u8]>, Vec<f32>) = (None, Vec::new());
    while let Some((field, value)) = fields.next()? {
        match (field, value) {
            (TENSOR_DIMS, Value::Varint(d)) => dims.push(d),
            (TENSOR_DIMS, Value::Bytes(packed)) => {
                let mut packed = Fields::new(packed);
                while !packed.rest.is_empty() {
                    dims.push(packed.varint()?);
                }
            }
            (TENSOR_DATA_TYPE, Value::Varint(t)) => kind = t,
            (TENSOR_NAME, Value::Bytes(n)) => {
                name = String::from_utf8(n.to_vec()).map_err(|_| bad("a name is not text"))?;
            }
            (TENSOR_RAW_DATA, Value::Bytes(r)) => raw = Some(r),
            (TENSOR_FLOAT_DATA, Value::Bytes(packed)) => floats.extend(little_endian(packed)?),
            (TENSOR_DATA_LOCATION, Value::Varint(EXTERNAL)) => {
                return Err(bad("its weights are in another file"));
            }
            _ => {}
        }
    }
    if kind != FLOAT {
        return Ok(None);
    }
    let dims: Vec<usize> = dims
        .into_iter()
        .map(|d| usize::try_from(d).map_err(|_| bad("a dimension is too large")))
        .collect::<CommandResult<_>>()?;
    let data = match raw {
        Some(raw) => little_endian(raw)?,
        None => floats,
    };
    if data.len() != dims.iter().product::<usize>() {
        return Err(bad(format!("{name} holds {} values for its shape {dims:?}", data.len())));
    }
    Ok(Some((name, Tensor { dims, data })))
}

fn little_endian(bytes: &[u8]) -> CommandResult<Vec<f32>> {
    let (whole, rest) = bytes.as_chunks::<4>();
    if !rest.is_empty() {
        return Err(bad("a tensor is not whole floats"));
    }
    Ok(whole.iter().map(|b| f32::from_le_bytes(*b)).collect())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Protobuf for tests: just what [`initializers`] reads.
    fn varint(mut v: u64, out: &mut Vec<u8>) {
        loop {
            let byte = (v & 0x7f) as u8;
            v >>= 7;
            if v == 0 {
                out.push(byte);
                return;
            }
            out.push(byte | 0x80);
        }
    }

    fn field(number: u64, bytes: &[u8], out: &mut Vec<u8>) {
        varint(number << 3 | 2, out);
        varint(bytes.len() as u64, out);
        out.extend_from_slice(bytes);
    }

    fn number(number: u64, value: u64, out: &mut Vec<u8>) {
        varint(number << 3, out);
        varint(value, out);
    }

    /// A `TensorProto` of floats with `raw_data`, dims unpacked.
    pub(crate) fn tensor(name: &str, dims: &[usize], data: &[f32]) -> Vec<u8> {
        let mut t = Vec::new();
        for &d in dims {
            number(TENSOR_DIMS, d as u64, &mut t);
        }
        number(TENSOR_DATA_TYPE, FLOAT, &mut t);
        field(TENSOR_NAME, name.as_bytes(), &mut t);
        let raw: Vec<u8> = data.iter().flat_map(|v| v.to_le_bytes()).collect();
        field(TENSOR_RAW_DATA, &raw, &mut t);
        t
    }

    /// A `ModelProto` whose graph has `tensors` as its initializers.
    pub(crate) fn model(tensors: &[Vec<u8>]) -> Vec<u8> {
        let mut graph = Vec::new();
        field(2, b"main_graph", &mut graph);
        for t in tensors {
            field(GRAPH_INITIALIZER, t, &mut graph);
        }
        let mut m = Vec::new();
        number(1, 10, &mut m);
        field(MODEL_GRAPH, &graph, &mut m);
        m
    }

    #[test]
    fn float_tensors_are_read_by_name_and_others_left_out() {
        let mut ints = Vec::new();
        number(TENSOR_DIMS, 1, &mut ints);
        number(TENSOR_DATA_TYPE, 7, &mut ints);
        field(TENSOR_NAME, b"val_0", &mut ints);
        // Packed dims, and floats as float_data rather than raw_data.
        let mut packed_dims = Vec::new();
        varint(2, &mut packed_dims);
        varint(1, &mut packed_dims);
        let mut floats = Vec::new();
        field(TENSOR_DIMS, &packed_dims, &mut floats);
        number(TENSOR_DATA_TYPE, FLOAT, &mut floats);
        field(TENSOR_NAME, b"b", &mut floats);
        let data: Vec<u8> = [0.5f32, -1.0].iter().flat_map(|v| v.to_le_bytes()).collect();
        field(TENSOR_FLOAT_DATA, &data, &mut floats);

        let bytes = model(&[tensor("a", &[2, 3], &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]), ints, floats]);
        let read = initializers(&bytes).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(read["a"].dims, [2, 3]);
        assert_eq!(read["a"].data, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(read["b"], Tensor { dims: vec![2, 1], data: vec![0.5, -1.0] });
    }

    #[test]
    fn a_file_that_is_not_a_model_is_refused() {
        assert!(initializers(b"").is_err());
        assert!(initializers(&[0x3a, 0x10, 0x01]).is_err(), "a field running past the end");
        let wrong = tensor("a", &[3], &[1.0, 2.0]);
        assert!(initializers(&model(&[wrong])).is_err(), "two values for three");
    }
}
