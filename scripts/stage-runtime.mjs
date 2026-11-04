#!/usr/bin/env node
// DMS-030: stage the self-contained inference runtime that the release bundle
// ships beside the app (Tauri resources). Windows also gets the CUDA runtime
// libraries ggml-cuda links (cudart, cuBLAS, cuBLASLt) so only the NVIDIA
// driver is needed on the user's machine.
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  rmSync,
  statSync,
} from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const CUDA_LIBRARIES = ["cudart64_", "cublas64_", "cublasLt64_"];

function required(path, what) {
  if (!existsSync(path)) {
    throw new Error(`missing ${what}: ${path}`);
  }
  return path;
}

function cudaLibrary(cudaPath, prefix) {
  for (const dir of [join(cudaPath, "bin"), join(cudaPath, "bin", "x64")]) {
    if (!existsSync(dir)) continue;
    const matches = readdirSync(dir).filter(
      (name) => name.startsWith(prefix) && /^\D+\d+_\d+\.dll$/.test(name),
    );
    if (matches.length > 1) {
      throw new Error(
        `ambiguous CUDA library ${prefix}*.dll in ${dir}: ${matches.join(", ")}`,
      );
    }
    if (matches.length === 1) {
      return { src: join(dir, matches[0]), dest: matches[0] };
    }
  }
  throw new Error(`missing CUDA library ${prefix}*.dll under ${cudaPath}`);
}

export function runtimeFiles({
  platform,
  repoRoot,
  nativeBin,
  workerDir,
  cudaPath,
}) {
  const windows = platform === "win32";
  const bridge =
    platform === "darwin"
      ? "libdmstudio-sdcpp-bridge.dylib"
      : windows
        ? "dmstudio-sdcpp-bridge.dll"
        : "libdmstudio-sdcpp-bridge.so";
  const worker = windows
    ? "dmstudio-inference-worker.exe"
    : "dmstudio-inference-worker";
  const sdcpp = join(repoRoot, "third_party", "stable-diffusion.cpp");

  const files = [
    { src: required(join(workerDir, worker), "release worker"), dest: worker },
    { src: required(join(nativeBin, bridge), "native bridge"), dest: bridge },
    {
      src: required(join(repoRoot, "LICENSE"), "license"),
      dest: "licenses/DM-Studio-LICENSE.txt",
    },
    {
      src: required(join(sdcpp, "LICENSE"), "license"),
      dest: "licenses/stable-diffusion.cpp-LICENSE.txt",
    },
    {
      src: required(join(sdcpp, "ggml", "LICENSE"), "license"),
      dest: "licenses/ggml-LICENSE.txt",
    },
  ];
  if (windows) {
    if (!cudaPath) {
      throw new Error(
        "CUDA_PATH is not set; the Windows bundle needs the CUDA Toolkit runtime libraries",
      );
    }
    files.push(
      ...CUDA_LIBRARIES.map((prefix) => cudaLibrary(cudaPath, prefix)),
    );
    const eula = [
      join(cudaPath, "EULA.txt"),
      join(cudaPath, "doc", "EULA.txt"),
    ].find(existsSync);
    files.push({
      src: required(eula ?? join(cudaPath, "EULA.txt"), "NVIDIA CUDA EULA"),
      dest: "licenses/NVIDIA-CUDA-EULA.txt",
    });
  }
  return files;
}

export function stageRuntime({ outDir, ...options }) {
  const files = runtimeFiles(options);
  rmSync(outDir, { recursive: true, force: true });
  for (const { src, dest } of files) {
    const target = join(outDir, dest);
    mkdirSync(dirname(target), { recursive: true });
    copyFileSync(src, target);
    chmodSync(target, statSync(src).mode);
  }
  return files;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const [nativeBin, workerDir, outDir] = process.argv.slice(2);
  if (!outDir) {
    console.error(
      "usage: node scripts/stage-runtime.mjs <native-bin-dir> <release-worker-dir> <out-dir>",
    );
    process.exit(2);
  }
  const files = stageRuntime({
    platform: process.platform,
    repoRoot: resolve(dirname(fileURLToPath(import.meta.url)), ".."),
    nativeBin: resolve(nativeBin),
    workerDir: resolve(workerDir),
    outDir: resolve(outDir),
    cudaPath: process.env.CUDA_PATH,
  });
  for (const { src, dest } of files) {
    console.log(`${dest} <- ${src}`);
  }
}
