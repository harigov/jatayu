//! See [`jatayu_model_server::program`].

fn main() -> std::process::ExitCode {
    jatayu_model_server::program::run(std::env::args().skip(1))
}
