"""Generate DMS-028 fixed-seed reference images with ComfyUI.

Run with ComfyUI's own Python; DM Studio itself never depends on Python:

    <comfyui>/.venv/bin/python3 scripts/parity/generate_references.py \
        --comfyui <comfyui> --checkpoint <model.safetensors> \
        --manifest recipes/parity/stable-diffusion-1-5/manifest.json

ComfyUI is imported as a library (no server or UI). Noise matches DM Studio's
stable-diffusion.cpp engine (CPU_RNG): one torch CPU generator seeded with the
case seed draws the initial latent noise, and ancestral samplers keep drawing
their per-step noise from that same generator. Images and the reference
provenance are written beside the manifest (or to --out) and recorded in it.
"""

import argparse
import hashlib
import json
import platform
import subprocess
import sys
from datetime import date
from pathlib import Path

SAMPLERS = {"euler": "euler", "euler_a": "euler_ancestral", "heun": "heun", "dpmpp2m": "dpmpp_2m"}
ANCESTRAL = {"euler_a"}
SCHEDULERS = {"normal": "normal", "karras": "karras", "exponential": "exponential", "sgm_uniform": "sgm_uniform"}
NOISE = "torch CPU generator seeded per case; ancestral noise continues the same generator (sd.cpp CPU_RNG)"


def sha256(path):
    digest = hashlib.sha256()
    with open(path, "rb") as file:
        for chunk in iter(lambda: file.read(1 << 24), b""):
            digest.update(chunk)
    return digest.hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--comfyui", required=True, type=Path, help="ComfyUI source directory")
    parser.add_argument("--checkpoint", required=True, type=Path)
    parser.add_argument("--manifest", required=True, type=Path)
    parser.add_argument("--out", type=Path, help="output directory (default: beside the manifest)")
    parser.add_argument("--device", choices=["mps", "cpu"], default="mps")
    parser.add_argument("--case", action="append", help="generate only these case ids")
    options = parser.parse_args()

    manifest = json.loads(options.manifest.read_text())
    out = options.out or options.manifest.parent
    out.mkdir(parents=True, exist_ok=True)
    print(f"verifying checkpoint {options.checkpoint}", flush=True)
    if sha256(options.checkpoint) != manifest["checkpoint_sha256"]:
        sys.exit("checkpoint SHA-256 does not match the manifest")

    sys.path.insert(0, str(options.comfyui))
    sys.argv = [sys.argv[0], "--force-fp32"] + (["--cpu"] if options.device == "cpu" else [])
    import comfy.options

    comfy.options.enable_args_parsing()
    import torch
    import comfy.model_management
    import comfy.sample
    import comfy.samplers
    import comfy.sd
    import comfyui_version
    from PIL import Image

    model, clip, vae, *_ = comfy.sd.load_checkpoint_guess_config(str(options.checkpoint))
    device = comfy.model_management.get_torch_device()

    def encode(text):
        return clip.encode_from_tokens_scheduled(clip.tokenize(text or ""))

    for case in manifest["cases"]:
        if options.case and case["id"] not in options.case:
            continue
        print(f"generating {case['id']}", flush=True)
        shape = [1, 4, case["height"] // 8, case["width"] // 8]
        generator = torch.Generator(device="cpu")
        generator.manual_seed(case["seed"])
        noise = torch.randn(shape, generator=generator, dtype=torch.float32, device="cpu")

        def noise_sampler(_sigma, _sigma_next):
            return torch.randn(shape, generator=generator, dtype=torch.float32, device="cpu").to(device)

        extra = {"noise_sampler": noise_sampler} if case["sampler"] in ANCESTRAL else {}
        sampler = comfy.samplers.ksampler(SAMPLERS[case["sampler"]], extra)
        sigmas = comfy.samplers.calculate_sigmas(
            model.get_model_object("model_sampling"), SCHEDULERS[case["scheduler"]], case["steps"]
        )
        samples = comfy.sample.sample_custom(
            model,
            noise,
            case["cfg_scale"],
            sampler,
            sigmas,
            encode(case["prompt"]),
            encode(case["negative_prompt"]),
            torch.zeros(shape),
            seed=case["seed"],
        )
        pixels = vae.decode(samples)[0].clamp(0, 1).mul(255).round().to(torch.uint8).cpu().numpy()
        name = f"{case['id']}.png"
        Image.fromarray(pixels).save(out / name, optimize=True)
        case["image"] = name
        case["image_sha256"] = sha256(out / name)

    commit = subprocess.run(
        ["git", "-C", str(options.comfyui), "rev-parse", "HEAD"], capture_output=True, text=True
    ).stdout.strip()
    manifest["reference"] = {
        "tool": "ComfyUI",
        "version": comfyui_version.__version__,
        "commit": commit or None,
        "torch": torch.__version__,
        "device": str(device),
        "precision": "fp32",
        "noise": NOISE,
        "platform": f"{platform.system()} {platform.release()} {platform.machine()}",
        "generated_on": date.today().isoformat(),
    }
    (out / options.manifest.name).write_text(json.dumps(manifest, indent=2) + "\n")
    print(f"wrote references to {out}")


if __name__ == "__main__":
    main()
