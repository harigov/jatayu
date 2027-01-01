// The calls into llama.cpp that can throw a C++ exception, each caught here
// before it reaches Rust. Built by this crate's `build.rs` with `decisions`;
// called through `local::llama`.
//
// ggml's Vulkan backend allocates some of its working memory on the card in
// the middle of a computation, and when the card has no room left it throws
// (`vk::OutOfDeviceMemoryError`). llama.cpp catches that while it loads a
// model or makes a context, but not in `llama_process` -- nor in
// `mtmd_helper_eval_chunks` or a voice's `mtmd_helper_gen_audio_*`, which
// decode, in `llama_memory_clear`, which writes to the card, or in `llama_synchronize`, which submits what a decode
// left queued and waits for the card to finish it (and which reading the
// logits and freeing a context both do first). Rust cannot catch a C++
// exception: one that reaches it ends the whole app ("Rust cannot catch
// foreign exceptions, aborting") -- on a card the desktop and other programs
// fill, sooner or later. Here it becomes `JATAYU_THREW`, with what it said,
// which the Rust side answers as an error, and the prompt or clip is then
// read on the processor instead.

#include <climits>
#include <cstddef>
#include <cstdint>
#include <cstring>
#include <exception>
#include <memory>
#include <system_error>

#include "llama.h"
#include "mtmd-helper.h"
#include "mtmd.h"

namespace {

// Answered in place of a call's own result when it threw. None of the calls
// here answers it for itself.
constexpr int32_t JATAYU_THREW = INT32_MIN;

// Answered for tokens llama.cpp would not take into a batch: more of them than
// one holds, or a sequence the context was not made with.
constexpr int32_t JATAYU_NOT_A_BATCH = INT32_MIN + 1;

// Copy what the exception said into `why`, `len` bytes, cut short if need be
// and always ended with a NUL.
void tell(char * why, size_t len, const char * said) noexcept {
    if (why == nullptr || len == 0) {
        return;
    }
    std::strncpy(why, said != nullptr ? said : "", len - 1);
    why[len - 1] = '\0';
}

template <typename Call>
int32_t guarded(char * why, size_t len, Call call) noexcept {
    try {
        return call();
    } catch (const std::exception & e) {
        tell(why, len, e.what());
    } catch (...) {
        tell(why, len, "an exception llama.cpp did not describe");
    }
    return JATAYU_THREW;
}

}  // namespace

extern "C" {

// One token of a batch: whose sequence it goes on with, where in it, and
// whether what comes after it is asked for. `local::llama`'s `Entry`.
struct jatayu_entry {
    llama_token token;
    llama_pos pos;
    llama_seq_id lane;
    bool asked;
};

// `n` tokens through the model in one batch.
int32_t jatayu_llama_decode(llama_context * ctx, const jatayu_entry * entries, size_t n, char * why, size_t len) noexcept {
    return guarded(why, len, [&]() -> int32_t {
        const std::unique_ptr<llama_batch_ext, decltype(&llama_batch_ext_free)> batch(llama_batch_ext_init(ctx),
                                                                                      llama_batch_ext_free);
        for (size_t i = 0; i < n; i++) {
            const int32_t at = llama_batch_ext_add_token(batch.get(), entries[i].lane, entries[i].token);
            if (at < 0 || !llama_batch_ext_set_pos(batch.get(), at, &entries[i].pos) ||
                !llama_batch_ext_set_output_logits(batch.get(), at, entries[i].asked)) {
                return JATAYU_NOT_A_BATCH;
            }
        }
        return llama_process(ctx, LLAMA_PROCESS_TYPE_DECODE, batch.get());
    });
}

// Say one text with a model that speaks: read it, then make the sound a frame
// at a time until the model ends it or there are `most`. `sampler` picks each
// frame's token for a model that wants one picked, and is null for one that
// picks its own. The
// samples are the generator's, good until it is next used.
//
// With a `piece`, the sound is handed to it as it is made, `to` with it, and
// what comes back at the end is only what is left; the samples it is given are
// good until it returns, and `false` from it stops the making. Only for a model
// that makes its sound in order.
//
// 0, or which part could not be done: 1, the text is not one the model takes;
// 2, reading it; 3, making the sound; 4, `piece` said to stop.
typedef bool (*jatayu_piece)(void * to, int32_t rate, const char * samples, size_t bytes);

int32_t jatayu_mtmd_say(mtmd_helper_gen_audio * generator,
                        llama_context * ctx,
                        llama_sampler * sampler,
                        const mtmd_helper_gen_audio_inp * inp,
                        int32_t most,
                        jatayu_piece piece,
                        void * to,
                        int32_t * rate,
                        const char ** samples,
                        size_t * bytes,
                        char * why,
                        size_t len) noexcept {
    return guarded(why, len, [&]() -> int32_t {
        mtmd_helper_gen_audio_inp asked = *inp;
        asked.stream = piece != nullptr;
        const int32_t taken = mtmd_helper_gen_audio_set_input(generator, &asked);
        if (taken != 0) {
            // 2 is what it answers for a text it does not take.
            return taken == 2 ? 1 : 2;
        }
        int32_t left = 0;
        do {
            left = mtmd_helper_gen_audio_step_prompt(generator, (int32_t) llama_n_batch(ctx));
        } while (left > 0);
        if (left < 0) {
            return 2;
        }
        const float * state = llama_get_embeddings_ith(ctx, -1);
        bool over = false;
        for (int32_t made = 0; !over && made < most; made++) {
            const llama_token token = sampler != nullptr ? llama_sampler_sample(sampler, ctx, -1) : LLAMA_TOKEN_NULL;
            const float * next = nullptr;
            if (mtmd_helper_gen_audio_step_gen(generator, token, state, &next, &over) != 0) {
                return 3;
            }
            if (piece != nullptr) {
                if (mtmd_helper_gen_audio_get_output(generator, rate, samples, bytes, nullptr) != 0) {
                    return 3;
                }
                if (*bytes > 0 && !piece(to, *rate, *samples, *bytes)) {
                    return 4;
                }
            }
            if (next == nullptr) {
                break;
            }
            state = next;
        }
        if (piece != nullptr && mtmd_helper_gen_audio_flush(generator) != 0) {
            return 3;
        }
        return mtmd_helper_gen_audio_get_output(generator, rate, samples, bytes, nullptr) == 0 ? 0 : 3;
    });
}

int32_t jatayu_llama_synchronize(llama_context * ctx, char * why, size_t len) noexcept {
    return guarded(why, len, [&] {
        llama_synchronize(ctx);
        return 0;
    });
}

int32_t jatayu_llama_memory_clear(llama_memory_t mem, bool data, char * why, size_t len) noexcept {
    return guarded(why, len, [&] {
        llama_memory_clear(mem, data);
        return 0;
    });
}

// All of one sequence, which `llama_memory_seq_rm` never refuses.
int32_t jatayu_llama_memory_seq_rm(llama_memory_t mem, llama_seq_id seq_id, char * why, size_t len) noexcept {
    return guarded(why, len, [&] {
        llama_memory_seq_rm(mem, seq_id, -1, -1);
        return 0;
    });
}

int32_t jatayu_mtmd_helper_eval_chunks(mtmd_context * ctx,
                                       llama_context * lctx,
                                       const mtmd_input_chunks * chunks,
                                       llama_pos n_past,
                                       llama_seq_id seq_id,
                                       int32_t n_batch,
                                       bool logits_last,
                                       llama_pos * new_n_past,
                                       char * why,
                                       size_t len) noexcept {
    return guarded(why, len, [&] {
        return mtmd_helper_eval_chunks(ctx, lctx, chunks, n_past, seq_id, n_batch, logits_last, new_n_past);
    });
}

// For `local::llama`'s tests, which cannot make a card run out of room:
// throws through the same catch as the calls above -- 1, a `system_error`,
// the class Vulkan's errors are made from; 2, something that is not an
// `std::exception` at all -- or answers `kind` itself. Nothing else calls
// it, and the linker leaves it out of the app.
int32_t jatayu_guard_check(int32_t kind, char * why, size_t len) noexcept {
    return guarded(why, len, [&]() -> int32_t {
        if (kind == 1) {
            throw std::system_error(std::make_error_code(std::errc::not_enough_memory),
                                    "vk::Device::allocateMemory: ErrorOutOfDeviceMemory");
        }
        if (kind == 2) {
            throw kind;
        }
        return kind;
    });
}

}  // extern "C"
