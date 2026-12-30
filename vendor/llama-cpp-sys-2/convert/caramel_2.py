#!/usr/bin/env python3
"""Turn Caramel-2 (https://huggingface.co/naklecha/caramel-2, Apache-2.0) into
the two GGUF files the patched llama.cpp here reads: the language model, and
the rest -- the second language model, the flow, the vocoder and the voices.

    pip install numpy; git clone https://github.com/ggml-org/llama.cpp   # for gguf-py, at ../llama.cpp/COMMIT
    PYTHONPATH=llama.cpp/gguf-py python3 caramel_2.py <caramel-2 folder> <where to write>

Caramel-2 is VoxCPM2 with fourteen layers instead of twenty-eight, so its
tensors take the names `conversion/voxcpm.py` gives VoxCPM2's. What differs is
in `patches/0001-voxcpm2-caramel-2.patch`: a start token, pauses written as
tokens, guidance that rises over the steps, and voices that are not recordings
but what both language models remember after hearing one (`voice.*` below).

Weights are 8-bit (Q8_0); the vocoder, the norms and the biases stay as they
are. A 4-bit version made audible mistakes.
"""

import json
import re
import sys
from pathlib import Path

import gguf
import numpy as np

Q8 = gguf.GGMLQuantizationType.Q8_0
F16 = gguf.GGMLQuantizationType.F16
F32 = gguf.GGMLQuantizationType.F32

AUTHOR = "naklecha"
SOURCE = "https://huggingface.co/naklecha/caramel-2"

# What `caramel.py` writes a pause with, by the ids its tokenizer still calls
# by VoxCPM2's names for them.
PAUSES = {73442: "<p:200>", 73443: "<p:500>", 73444: "<p:900>"}

LM_LAYER = {
    "input_layernorm": "attn_norm",
    "self_attn.q_proj": "attn_q",
    "self_attn.k_proj": "attn_k",
    "self_attn.v_proj": "attn_v",
    "self_attn.o_proj": "attn_output",
    "post_attention_layernorm": "ffn_norm",
    "mlp.gate_proj": "ffn_gate",
    "mlp.up_proj": "ffn_up",
    "mlp.down_proj": "ffn_down",
}
MTMD_LAYER = LM_LAYER | {"input_layernorm": "ln1", "self_attn.o_proj": "attn_out", "post_attention_layernorm": "ln2"}

# Everything outside the four stacks of layers.
PROJECTIONS = {
    "fsq_layer.in_proj": "a.gen.fsq.in",
    "fsq_layer.out_proj": "a.gen.fsq.out",
    "enc_to_lm_proj": "a.gen.enc_to_lm",
    "lm_to_dit_proj": "a.gen.lm_to_dit",
    "res_to_dit_proj": "a.gen.res_to_dit",
    "fusion_concat_proj": "a.gen.fusion",
    "stop_proj": "a.gen.stop_proj",
    "stop_head": "a.gen.stop_head",
    "feat_encoder.in_proj": "a.gen.enc.in_proj",
    "feat_decoder.estimator.in_proj": "a.gen.dit.in_proj",
    "feat_decoder.estimator.cond_proj": "a.gen.dit.cond_proj",
    "feat_decoder.estimator.out_proj": "a.gen.dit.out_proj",
    "feat_decoder.estimator.time_mlp.linear_1": "a.gen.dit.time_mlp.0",
    "feat_decoder.estimator.time_mlp.linear_2": "a.gen.dit.time_mlp.1",
}


def safetensors(path: Path) -> dict[str, np.ndarray]:
    """Every tensor of a safetensors file, as 32-bit floats."""
    data = np.memmap(path, dtype=np.uint8, mode="r")
    size = int(data[:8].view("<u8")[0])
    header = json.loads(bytes(data[8 : 8 + size]))
    out = {}
    for name, info in header.items():
        if name == "__metadata__":
            continue
        begin, end = info["data_offsets"]
        raw = data[8 + size + begin : 8 + size + end]
        if info["dtype"] == "BF16":
            values = (np.frombuffer(raw, "<u2").astype(np.uint32) << 16).view(np.float32)
        else:
            assert info["dtype"] == "F32", (name, info["dtype"])
            values = np.frombuffer(raw, "<f4")
        out[name] = values.reshape(info["shape"])
    return out


def add(writer: gguf.GGUFWriter, name: str, data: np.ndarray, kind: gguf.GGMLQuantizationType) -> None:
    data = np.ascontiguousarray(data, dtype=np.float32)
    writer.add_tensor(name, gguf.quants.quantize(data, kind), raw_dtype=kind)


def weight(data: np.ndarray) -> gguf.GGMLQuantizationType:
    """8-bit for a matrix, except the few that reach the 64 audio features."""
    if data.ndim < 2:
        return F32
    return F16 if 64 in data.shape or 2 in data.shape else Q8


def rotated(w: np.ndarray, heads: int) -> np.ndarray:
    """The rows of each head, from halves to pairs: how llama.cpp's MiniCPM turns them."""
    return w.reshape(heads, 2, w.shape[0] // heads // 2, *w.shape[1:]).swapaxes(1, 2).reshape(w.shape)


def describe(writer: gguf.GGUFWriter, name: str) -> None:
    writer.add_name(name)
    writer.add_author(AUTHOR)
    writer.add_license("apache-2.0")
    writer.add_source_url(SOURCE)
    writer.add_quantization_version(gguf.GGML_QUANT_VERSION)
    writer.add_file_type(gguf.LlamaFileType.MOSTLY_Q8_0)


def finish(writer: gguf.GGUFWriter) -> None:
    writer.write_header_to_file()
    writer.write_kv_data_to_file()
    writer.write_tensors_to_file(progress=False)
    writer.close()


def language_model(folder: Path, model: dict[str, np.ndarray], config: dict, out: Path) -> None:
    lm = config["backbone"]
    writer = gguf.GGUFWriter(out, "minicpm")
    describe(writer, "Caramel-2")
    writer.add_context_length(config["max_length"])
    writer.add_embedding_length(lm["hidden_size"])
    writer.add_block_count(lm["num_layers"])
    writer.add_feed_forward_length(lm["intermediate_size"])
    writer.add_head_count(lm["num_heads"])
    writer.add_head_count_kv(lm["num_kv_heads"])
    writer.add_layer_norm_rms_eps(lm["rms_eps"])
    writer.add_vocab_size(lm["vocab_size"])
    writer.add_rope_dimension_count(lm["head_dim"])
    writer.add_rope_freq_base(lm["rope_theta"])
    writer.add_rope_scaling_type(gguf.RopeScalingType.LONGROPE)
    writer.add_rope_scaling_orig_ctx_len(lm["rope_orig_max_pos"])
    writer.add_embedding_scale(1.0)
    writer.add_residual_scale(1.0)
    writer.add_logit_scale(1.0)

    # SPM-style BPE: a merged token scores minus the rank of its merge.
    tokenizer = json.loads((folder / "tokenizer.json").read_text(encoding="utf-8"))
    vocab = tokenizer["model"]["vocab"]
    tokens = [f"[PAD{i}]" for i in range(lm["vocab_size"])]
    scores = [-1e9] * len(tokens)
    kinds = [gguf.TokenType.UNUSED] * len(tokens)
    for text, i in vocab.items():
        tokens[i] = text
        kinds[i] = gguf.TokenType.BYTE if re.fullmatch(r"<0x[0-9A-F]{2}>", text) else gguf.TokenType.NORMAL
    for rank, merge in enumerate(tokenizer["model"]["merges"]):
        a, b = merge.split(" ") if isinstance(merge, str) else merge
        i = vocab[a + b]
        scores[i] = max(scores[i], -float(rank))
    special = {t["id"]: t["content"] for t in tokenizer["added_tokens"]} | PAUSES | {vocab["<|audio_start|>"]: "<|audio_start|>"}
    for i, text in special.items():
        tokens[i] = text
        kinds[i] = gguf.TokenType.CONTROL
    writer.add_tokenizer_model("llama")
    writer.add_tokenizer_pre("default")
    writer.add_token_list(tokens)
    writer.add_token_scores(scores)
    writer.add_token_types(kinds)
    writer.add_bos_token_id(vocab["<s>"])
    writer.add_eos_token_id(vocab["</s>"])
    writer.add_unk_token_id(vocab["<unk>"])

    add(writer, "rope_factors_long.weight", np.array(lm["rope_long_factor"]), F32)
    add(writer, "rope_factors_short.weight", np.array(lm["rope_short_factor"]), F32)
    add(writer, "token_embd.weight", model["base_lm.embed_tokens.weight"], Q8)
    add(writer, "output_norm.weight", model["base_lm.norm.weight"], F32)
    for name, data in model.items():
        if found := re.fullmatch(r"base_lm\.layers\.(\d+)\.(.+)\.weight", name):
            layer, part = found.groups()
            if part == "self_attn.q_proj":
                data = rotated(data, lm["num_heads"])
            elif part == "self_attn.k_proj":
                data = rotated(data, lm["num_kv_heads"])
            add(writer, f"blk.{layer}.{LM_LAYER[part]}.weight", data, weight(data))
    finish(writer)


def the_rest(folder: Path, model: dict[str, np.ndarray], config: dict, out: Path) -> None:
    lm, flow = config["backbone"], config["flow"]
    assert lm["residual_no_rope"] and lm["max_pos"] == lm["rope_orig_max_pos"]
    assert {k: flow[k] for k in config["encoder"]} == config["encoder"]
    writer = gguf.GGUFWriter(out, "clip")
    describe(writer, "Caramel-2")
    writer.add_type(gguf.GGUFType.MMPROJ)
    writer.add_clip_has_gen_audio_encoder(True)
    writer.add_clip_gen_audio_projector_type(gguf.VisionProjectorType.VOXCPM2_GEN)
    writer.add_gen_audio_model_variant("caramel-2")
    writer.add_gen_audio_default_voice("caramel-2-female")
    writer.add_gen_audio_projection_dim(lm["hidden_size"])
    writer.add_gen_audio_embedding_length(flow["hidden_size"])
    writer.add_gen_audio_feed_forward_length(flow["intermediate_size"])
    writer.add_gen_audio_block_count(flow["num_layers"])
    writer.add_gen_audio_head_count(flow["num_heads"])
    writer.add_gen_audio_head_count_kv(lm["num_kv_heads"])
    writer.add_gen_audio_attention_layernorm_eps(lm["rms_eps"])
    add(writer, "a.gen.rope_factors", np.array(lm["rope_short_factor"]), F32)

    # The step size is always 0, so what its small network answers is a
    # constant, folded into the bias it is added to.
    delta = {k: model[f"feat_decoder.estimator.delta_time_mlp.{k}"] for k in
             ("linear_1.weight", "linear_1.bias", "linear_2.weight", "linear_2.bias")}
    half = delta["linear_1.weight"].shape[1] // 2
    h = delta["linear_1.weight"] @ np.concatenate([np.zeros(half, np.float32), np.ones(half, np.float32)]) + delta["linear_1.bias"]
    h = h / (1.0 + np.exp(-h))
    no_step = delta["linear_2.weight"] @ h + delta["linear_2.bias"]

    stacks = {
        "residual_lm": ("a.gen.res", LM_LAYER, "output_norm"),
        "feat_encoder.encoder": ("a.gen.enc", MTMD_LAYER, "post_ln"),
        "feat_decoder.estimator.decoder": ("a.gen.code", MTMD_LAYER, "post_ln"),
    }
    for name, data in model.items():
        if name.startswith(("base_lm.", "feat_decoder.estimator.delta_time_mlp.")):
            continue
        if name == "feat_encoder.special_token":
            add(writer, "a.gen.enc.special_token", data.reshape(-1), F32)
            continue
        stack = next((s for s in stacks if name.startswith(s + ".")), None)
        if stack is not None:
            to, layers, norm = stacks[stack]
            part = name[len(stack) + 1 :].removesuffix(".weight")
            if part == "norm":
                add(writer, f"{to}.{norm}.weight", data, F32)
            else:
                _, layer, part = part.split(".", 2)
                add(writer, f"{to}.blk.{layer}.{layers[part]}.weight", data, weight(data))
            continue
        base, _, suffix = name.rpartition(".")
        if name == "feat_decoder.estimator.time_mlp.linear_2.bias":
            data = data + no_step
        add(writer, f"{PROJECTIONS[base]}.{suffix}", data, weight(data))

    # MLX keeps a convolution as [out, width, in], and so its transpose.
    vocoder = safetensors(folder / "vocoder.safetensors")
    at = "a.gen.vae"

    def conv(to: str, w: str, b: str) -> None:
        add(writer, f"{to}.weight", vocoder[w].transpose(0, 2, 1), F32)
        add(writer, f"{to}.bias", vocoder[b], F32)

    def snake(to: str, a: str) -> None:
        alpha = vocoder[a].reshape(-1)
        add(writer, f"{to}.alpha", alpha, F32)
        add(writer, f"{to}.beta", 1.0 / (alpha + 1e-9), F32)

    conv(f"{at}.conv_in_dw", "in0.w", "in0.b")
    conv(f"{at}.conv_in", "in1.w", "in1.b")
    for i in range(len(config["vocoder_rates"])):
        block = f"{at}.blk.{i}"
        add(writer, f"{block}.sr_scale", vocoder[f"b{i}.sr_scale"].reshape(-1), F32)
        add(writer, f"{block}.sr_bias", vocoder[f"b{i}.sr_bias"].reshape(-1), F32)
        snake(f"{block}.snake", f"b{i}.up_a")
        add(writer, f"{block}.up.weight", vocoder[f"b{i}.up_w"].transpose(2, 0, 1), F32)
        add(writer, f"{block}.up.bias", vocoder[f"b{i}.up_b"], F32)
        for r in range(3):
            unit, of = f"{block}.res.{r}", f"b{i}.r{r}"
            snake(f"{unit}.snake1", f"{of}.a0")
            conv(f"{unit}.conv1", f"{of}.w1", f"{of}.b1")
            snake(f"{unit}.snake2", f"{of}.a2")
            conv(f"{unit}.conv2", f"{of}.w3", f"{of}.b3")
    snake(f"{at}.post_snake", "out.a")
    conv(f"{at}.conv_out", "out.w", "out.b")

    # A voice: the keys and values of both language models, one row a position,
    # the backbone's keys turned like its weights. [layer, position, heads * dim]
    voices = safetensors(folder / "voices.safetensors")
    for name in sorted(n.removesuffix(".bk") for n in voices if n.endswith(".bk")):
        for part, to in {"bk": "k", "bv": "v", "rk": "res_k", "rv": "res_v"}.items():
            cells = voices[f"{name}.{part}"][:, 0]  # [layer, head, position, dim]
            if part == "bk":
                n_layer, n_head, n_pos, dim = cells.shape
                cells = cells.reshape(n_layer, n_head, n_pos, 2, dim // 2).swapaxes(3, 4)
            cells = cells.reshape(*cells.shape[:3], -1).swapaxes(1, 2)
            add(writer, f"voice.{name}.{to}", cells.reshape(*cells.shape[:2], -1), F32)
    finish(writer)


def main() -> None:
    if len(sys.argv) != 3:
        sys.exit(__doc__)
    folder, out = Path(sys.argv[1]), Path(sys.argv[2])
    config = json.loads((folder / "config.json").read_text())
    model = safetensors(folder / "model.safetensors")
    out.mkdir(parents=True, exist_ok=True)
    language_model(folder, model, config, out / "caramel-2-Q8_0.gguf")
    the_rest(folder, model, config, out / "mmproj-caramel-2-Q8_0.gguf")


if __name__ == "__main__":
    main()
