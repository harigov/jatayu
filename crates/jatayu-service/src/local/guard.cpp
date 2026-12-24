// The calls into llama.cpp that can throw a C++ exception, each caught here
// before it reaches Rust. Built by this crate's `build.rs` with `decisions`;
// called through `local::llama`.
//
// ggml's Vulkan backend allocates some of its working memory on the card in
// the middle of a computation, and when the card has no room left it throws
// (`vk::OutOfDeviceMemoryError`). llama.cpp catches that while it loads a
// model or makes a context, but not in `llama_decode` -- nor in
// `mtmd_helper_eval_chunks`, which decodes, in `llama_memory_clear`, which
// writes to the card, or in `llama_synchronize`, which submits what a decode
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
#include <system_error>

#include "llama.h"
#include "mtmd-helper.h"
#include "mtmd.h"

namespace {

// Answered in place of a call's own result when it threw. None of the calls
// here answers it for itself.
constexpr int32_t JATAYU_THREW = INT32_MIN;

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

int32_t jatayu_llama_decode(llama_context * ctx, llama_batch batch, char * why, size_t len) noexcept {
    return guarded(why, len, [&] { return llama_decode(ctx, batch); });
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
