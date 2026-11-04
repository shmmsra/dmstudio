// DMS-030: the files staged beside the app executable form the bundled runtime.
import assert from "node:assert/strict";
import {
  existsSync,
  mkdirSync,
  mkdtempSync,
  readdirSync,
  readFileSync,
  writeFileSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";

import { runtimeFiles, stageRuntime } from "./stage-runtime.mjs";

function tree(files) {
  const root = mkdtempSync(join(tmpdir(), "dms-stage-"));
  for (const file of files) {
    mkdirSync(dirname(join(root, file)), { recursive: true });
    writeFileSync(join(root, file), file);
  }
  return root;
}

const LICENSES = [
  "LICENSE",
  "third_party/stable-diffusion.cpp/LICENSE",
  "third_party/stable-diffusion.cpp/ggml/LICENSE",
];

function layout(root) {
  return {
    repoRoot: root,
    nativeBin: join(root, "native/bin"),
    workerDir: join(root, "target/release"),
  };
}

test("macOS stages the worker, Metal bridge, and licenses", () => {
  const root = tree([
    ...LICENSES,
    "native/bin/libdmstudio-sdcpp-bridge.dylib",
    "target/release/dmstudio-inference-worker",
  ]);
  const files = runtimeFiles({ platform: "darwin", ...layout(root) });
  assert.deepEqual(files.map((file) => file.dest).sort(), [
    "dmstudio-inference-worker",
    "libdmstudio-sdcpp-bridge.dylib",
    "licenses/DM-Studio-LICENSE.txt",
    "licenses/ggml-LICENSE.txt",
    "licenses/stable-diffusion.cpp-LICENSE.txt",
  ]);
});

test("Windows stages the CUDA runtime DLLs and NVIDIA EULA from CUDA_PATH", () => {
  const root = tree([
    ...LICENSES,
    "native/bin/dmstudio-sdcpp-bridge.dll",
    "target/release/dmstudio-inference-worker.exe",
    "cuda/bin/cudart64_12.dll",
    "cuda/bin/cublas64_12.dll",
    "cuda/bin/cublasLt64_12.dll",
    "cuda/bin/cufft64_11.dll",
    "cuda/EULA.txt",
  ]);
  const files = runtimeFiles({
    platform: "win32",
    cudaPath: join(root, "cuda"),
    ...layout(root),
  });
  const dests = files.map((file) => file.dest);
  for (const name of [
    "cudart64_12.dll",
    "cublas64_12.dll",
    "cublasLt64_12.dll",
    "licenses/NVIDIA-CUDA-EULA.txt",
  ]) {
    assert.ok(dests.includes(name), name);
  }
  assert.ok(
    !dests.includes("cufft64_11.dll"),
    "only the libraries ggml-cuda links are bundled",
  );
});

test("CUDA 13 toolkits keep the DLLs under bin/x64", () => {
  const root = tree([
    ...LICENSES,
    "native/bin/dmstudio-sdcpp-bridge.dll",
    "target/release/dmstudio-inference-worker.exe",
    "cuda/bin/x64/cudart64_13.dll",
    "cuda/bin/x64/cublas64_13.dll",
    "cuda/bin/x64/cublasLt64_13.dll",
    "cuda/EULA.txt",
  ]);
  const files = runtimeFiles({
    platform: "win32",
    cudaPath: join(root, "cuda"),
    ...layout(root),
  });
  assert.ok(files.some((file) => file.dest === "cublasLt64_13.dll"));
});

test("a missing CUDA toolkit or library is an error, not a silent partial bundle", () => {
  const root = tree([
    ...LICENSES,
    "native/bin/dmstudio-sdcpp-bridge.dll",
    "target/release/dmstudio-inference-worker.exe",
    "cuda/bin/cudart64_12.dll",
    "cuda/EULA.txt",
  ]);
  assert.throws(
    () => runtimeFiles({ platform: "win32", ...layout(root) }),
    /CUDA_PATH/,
  );
  assert.throws(
    () =>
      runtimeFiles({
        platform: "win32",
        cudaPath: join(root, "cuda"),
        ...layout(root),
      }),
    /cublas64_/,
  );
});

test("a missing worker or bridge is an error", () => {
  const root = tree([...LICENSES, "target/release/dmstudio-inference-worker"]);
  assert.throws(
    () => runtimeFiles({ platform: "darwin", ...layout(root) }),
    /libdmstudio-sdcpp-bridge\.dylib/,
  );
});

test("staging replaces the output directory with exactly the runtime files", () => {
  const root = tree([
    ...LICENSES,
    "native/bin/libdmstudio-sdcpp-bridge.dylib",
    "target/release/dmstudio-inference-worker",
  ]);
  const out = join(root, "staged");
  mkdirSync(out);
  writeFileSync(join(out, "stale.dll"), "old");
  stageRuntime({ platform: "darwin", ...layout(root), outDir: out });
  assert.ok(!existsSync(join(out, "stale.dll")));
  assert.deepEqual(readdirSync(out).sort(), [
    "dmstudio-inference-worker",
    "libdmstudio-sdcpp-bridge.dylib",
    "licenses",
  ]);
  assert.equal(
    readFileSync(join(out, "licenses/ggml-LICENSE.txt"), "utf8"),
    "third_party/stable-diffusion.cpp/ggml/LICENSE",
  );
});
