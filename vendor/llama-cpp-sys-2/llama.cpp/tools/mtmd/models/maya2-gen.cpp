#include "models.h"

#include <cmath>

// the depth decoder predicts level L from the rows [h, code 0 .. code L-1]
// a row is embedded from its slot alone and the attention is causal, so a level is one pass over L + 1 rows
// through the blocks of its weight group

ggml_tensor * mtmd_graph_maya2_gen::depth_trunk(ggml_tensor * x, int group) const {
    const auto &  depth    = model.depth;
    const int     n_blocks = (int) depth.cross_w->ne[1];
    const int64_t dim      = x->ne[0];
    const int64_t n_row    = x->ne[1];
    const int64_t n_h      = dim / d_head;
    const size_t  es       = ggml_element_size(x);

    ggml_tensor * ones    = ggml_fill(ctx0, ggml_new_tensor_2d(ctx0, GGML_TYPE_F32, n_row, n_row), 1.0f);
    ggml_tensor * kq_mask = ggml_log(ctx0, ggml_tri(ctx0, ones, GGML_TRI_TYPE_LOWER_DIAG)); // 0 = keep, -inf = masked
    if (flash_attn_type == MTMD_FLASH_ATTN_TYPE_ENABLED) {
        kq_mask = ggml_cast(ctx0, kq_mask, GGML_TYPE_F16);
    }

    for (int il = 0; il < n_blocks; il++) {
        const auto & layer = depth.blocks[group * n_blocks + il];
        ggml_tensor * inp = x;

        ggml_tensor * cur = build_norm(x, layer.ln_1_w, layer.ln_1_b, NORM_TYPE_NORMAL, 1e-5f, il);
        ggml_tensor * qkv = build_mm(layer.qkv_w, cur); // [3 * dim, n_row]

        // no positional encoding, the slot is part of the row
        ggml_tensor * q = ggml_view_3d(ctx0, qkv, d_head, n_h, n_row, d_head * es, qkv->nb[1], 0);
        ggml_tensor * k = ggml_view_3d(ctx0, qkv, d_head, n_h, n_row, d_head * es, qkv->nb[1], dim * es);
        ggml_tensor * v = ggml_view_3d(ctx0, qkv, d_head, n_h, n_row, d_head * es, qkv->nb[1], 2 * dim * es);

        cur = build_attn(layer.o_w, nullptr, q, k, v, kq_mask, 1.0f / sqrtf((float) d_head), il);
        x   = ggml_add(ctx0, cur, inp);

        inp = x;
        cur = build_norm(x, layer.ln_2_w, layer.ln_2_b, NORM_TYPE_NORMAL, 1e-5f, il);
        cur = build_ffn(cur, layer.ff_up_w, nullptr, nullptr, nullptr, layer.ff_down_w, nullptr, FFN_GELU_ERF, il);
        x   = ggml_add(ctx0, cur, inp);

        x = ggml_add(ctx0, x, ggml_view_1d(ctx0, depth.cross_w, dim, (size_t) il * depth.cross_w->nb[1]));
    }
    return x;
}

ggml_cgraph * mtmd_graph_maya2_gen::build() {
    if (gen_process == MTMD_SUBCTX_GEN_PROCESS_GEN_WAV) {
        // codebook-major: row k holds codebook k of every frame
        ggml_tensor * inp_codes = ggml_new_tensor_2d(ctx0, GGML_TYPE_I32, n_frames, n_level + 1);
        ggml_set_name(inp_codes, "inp_codes");
        ggml_set_input(inp_codes);

        mtmd_graph_qwen3tts_gen::code2wav c2w(*this);
        ggml_tensor * cur = c2w.quant_decode(inp_codes);

        mtmd_graph_pockettts_seanet seanet(*this);
        seanet.tfm_rope_type = GGML_ROPE_TYPE_NEOX;
        seanet.tfm_ffn_type  = FFN_GELU_ERF;
        seanet.state_inputs(list_pockettts_state_slots(hparams, model));
        cur = seanet.mimi_decode(cur, n_head, eps);
        seanet.state_outputs(gf);

        cur = ggml_clamp(ctx0, ggml_reshape_1d(ctx0, cur, cur->ne[0]), -1.0f, 1.0f);
        ggml_set_name(cur, "out_audio");
        ggml_set_output(cur);
        ggml_build_forward_expand(gf, cur);
        return gf;
    }

    const auto &  depth  = model.depth;
    const int64_t dim    = model.gen_code_proj_in_w->ne[1];
    const int64_t n_code = model.gen_code_head_w->ne[1];

    // rows [n_code * k, n_code * (k + 1)) of a table with one part per codebook
    auto part = [&](ggml_tensor * table, int64_t k) {
        return ggml_view_2d(ctx0, table, table->ne[0], n_code, table->nb[1], (size_t) (k * n_code) * table->nb[1]);
    };
    auto level_embd = [&](int64_t slot) {
        return ggml_view_1d(ctx0, depth.level_embd_w, dim, (size_t) slot * depth.level_embd_w->nb[1]);
    };

    // the backbone hidden state arrives as the single batch entry
    ggml_tensor * h = ggml_reshape_2d(ctx0, build_inp_raw(1), n_mmproj_embd, 1);

    ggml_tensor * inp_code0 = ggml_new_tensor_1d(ctx0, GGML_TYPE_I32, 1);
    ggml_set_name(inp_code0, "inp_code0");
    ggml_set_input(inp_code0);

    ggml_tensor * inp_rand = ggml_new_tensor_1d(ctx0, GGML_TYPE_F32, n_level);
    ggml_set_name(inp_rand, "inp_rand");
    ggml_set_input(inp_rand);

    mtmd_graph_qwen3tts_gen::code_gen cg(*this, top_k, 1.0f);

    ggml_tensor * code      = inp_code0;
    ggml_tensor * out_codes = inp_code0;
    ggml_tensor * embd = ggml_get_rows(ctx0, part(model.gen_code_out_embd_w, 0), code);
    ggml_tensor * x    = ggml_add(ctx0, build_mm(model.gen_code_proj_in_w, h), level_embd(0));
    for (int level = 1; level <= n_level; level++) {
        ggml_tensor * row = build_mm(depth.code_up_w, ggml_get_rows(ctx0, part(depth.code_lo_w, level - 1), code));
        x = ggml_concat(ctx0, x, ggml_add(ctx0, row, level_embd(level)), 1); // [dim, level + 1]

        ggml_tensor * cur = depth_trunk(x, group_of_level(level));
        cur = ggml_view_2d(ctx0, cur, dim, 1, cur->nb[1], (size_t) level * cur->nb[1]);
        cur = build_norm(cur, depth.norm_w, depth.norm_b, NORM_TYPE_NORMAL, 1e-5f, -1);

        ggml_tensor * head = model.gen_code_head_w;
        head = ggml_view_2d(ctx0, head, dim, n_code, head->nb[1], (size_t) (level - 1) * head->nb[2]);
        ggml_tensor * logits = ggml_scale(ctx0, ggml_mul_mat(ctx0, head, cur), 1.0f / temp);
        cb(logits, "depth_logits", level);

        code      = cg.do_sampling(logits, ggml_view_1d(ctx0, inp_rand, 1, (size_t) (level - 1) * sizeof(float)));
        out_codes = ggml_concat(ctx0, out_codes, ggml_reshape_1d(ctx0, code, 1), 0);
        embd      = ggml_add(ctx0, embd, ggml_get_rows(ctx0, part(model.gen_code_out_embd_w, level), code));
    }

    ggml_set_name(out_codes, "out_codes");
    ggml_set_output(out_codes);
    ggml_build_forward_expand(gf, out_codes);

    // the next backbone input, RMSNorm(sum of the code rows / sqrt(number of codes))
    // eps is the default of nn.RMSNorm, the float32 machine epsilon
    embd = ggml_scale(ctx0, embd, 1.0f / sqrtf((float) (n_level + 1)));
    embd = ggml_mul(ctx0, ggml_rms_norm(ctx0, embd, 1.1920929e-07f), depth.embd_norm_w);
    cb(embd, "gen_audio_out", -1);
    ggml_build_forward_expand(gf, embd);

    return gf;
}
