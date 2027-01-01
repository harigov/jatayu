//! With `decisions`, compiles `src/local/guard.cpp`: the calls into
//! llama.cpp that can throw a C++ exception, caught there before it reaches
//! Rust -- see that file. Without it there is nothing to build.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/local/guard.cpp");
    #[cfg(feature = "decisions")]
    guard();
}

#[cfg(feature = "decisions")]
fn guard() {
    // `llama-cpp-sys-2` builds llama.cpp with CMake and installs it in its
    // own output folder, which it names to the crates that use it; the
    // headers -- `mtmd.h` among them -- are in its `include`.
    let root = std::env::var_os("DEP_LLAMA_ROOT")
        .expect("llama-cpp-sys-2 names where it installed llama.cpp (DEP_LLAMA_ROOT)");
    let mut build = cc::Build::new();
    build
        .cpp(true)
        .std("c++17")
        .include(std::path::Path::new(&root).join("include"))
        .file("src/local/guard.cpp")
        // `llama-cpp-sys-2` links the C++ library already; a second `-lc++`
        // only makes Apple's linker complain.
        .cpp_link_stdlib(None);
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // MSVC catches nothing without it.
        build.flag("/EHsc");
    }
    build.compile("jatayu_llama_guard");
}
