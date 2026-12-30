#!/usr/bin/env bash
# Bring `llama.cpp/` to another commit of upstream, with our patches on it.
#
#   git clone https://github.com/ggml-org/llama.cpp /tmp/llama.cpp
#   vendor/llama-cpp-sys-2/refresh.sh /tmp/llama.cpp <commit or tag>
#
# Copies only what the build reads: the backends Jatayu does not build (CUDA,
# SYCL and the rest are 25 MB), llama.cpp's own tools, its `common` library and
# its tests stay behind. Then applies `patches/*.patch` in order and stops at
# the first that no longer fits, for whoever runs this to mend.
set -euo pipefail

[ $# -eq 2 ] || { echo "usage: $0 <llama.cpp checkout> <commit>" >&2; exit 2; }
here=$(cd "$(dirname "$0")" && pwd)
from=$1
commit=$(git -C "$from" rev-parse "$2^{commit}")

rm -rf "$here/llama.cpp"
mkdir "$here/llama.cpp"
git -C "$from" archive "$commit" -- \
    CMakeLists.txt LICENSE cmake include src \
    ggml/CMakeLists.txt ggml/cmake ggml/include ggml/src \
    tools/mtmd vendor |
    tar -x -C "$here/llama.cpp" \
        --exclude='ggml/src/ggml-cann' \
        --exclude='ggml/src/ggml-cuda' \
        --exclude='ggml/src/ggml-et' \
        --exclude='ggml/src/ggml-hexagon' \
        --exclude='ggml/src/ggml-hip' \
        --exclude='ggml/src/ggml-hrx' \
        --exclude='ggml/src/ggml-musa' \
        --exclude='ggml/src/ggml-opencl' \
        --exclude='ggml/src/ggml-openvino' \
        --exclude='ggml/src/ggml-rpc' \
        --exclude='ggml/src/ggml-sycl' \
        --exclude='ggml/src/ggml-virtgpu' \
        --exclude='ggml/src/ggml-webgpu' \
        --exclude='ggml/src/ggml-zdnn' \
        --exclude='ggml/src/ggml-zendnn' \
        --exclude='ggml/src/ggml-cpu/arch/loongarch' \
        --exclude='ggml/src/ggml-cpu/arch/powerpc' \
        --exclude='ggml/src/ggml-cpu/arch/riscv' \
        --exclude='ggml/src/ggml-cpu/arch/s390' \
        --exclude='ggml/src/ggml-cpu/arch/wasm' \
        --exclude='ggml/src/ggml-cpu/spacemit' \
        --exclude='tools/mtmd/legacy-models' \
        --exclude='tools/mtmd/tests' \
        --exclude='tools/mtmd/tests.sh' \
        --exclude='tools/mtmd/*.md' \
        --exclude='tools/mtmd/test-*' \
        --exclude='tools/mtmd/requirements.txt' \
        --exclude='vendor/cpp-httplib'

for patch in "$here"/patches/*.patch; do
    [ -e "$patch" ] || continue
    patch -d "$here/llama.cpp" -p1 --no-backup-if-mismatch --forward <"$patch"
done
echo "$commit" >"$here/llama.cpp/COMMIT"
