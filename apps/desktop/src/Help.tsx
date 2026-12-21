import { useEffect, useRef, useState } from "react";

const concepts = [
  [
    "Stable Diffusion",
    "Basics",
    "An image-making model that learns patterns from training pictures. Starting with random noise, it repeatedly refines a picture to match your words. Inference means using a trained model, not training it again. SD 1.5 is an older, lighter family usually used around 512 pixels; more pixels do not automatically mean more detail.",
  ],
  [
    "Notifications",
    "Basics",
    "Completed actions such as saving, cloning or deleting a setup, queuing downloads, synchronizing the Gallery folder, or copying Settings connection details show a bottom-center toast instead of shifting the page content. Notifications remain visible when you switch tabs. Up to three appear at once; newer messages replace the oldest when the stack is full. Each dismisses automatically after six seconds of unpaused time. Hovering or focusing a notification pauses its timer; moving away resumes the remaining time. Use its Close button to dismiss it immediately. Dialog notifications remain keyboard-accessible inside the dialog and move back to the app when it closes. Toasts are temporary, not a persistent activity log, and do not survive app restarts. Blocking errors, compatibility warnings, readiness and ongoing progress stay inline so important information does not disappear.",
  ],
  [
    "SDXL",
    "Model families",
    "Stable Diffusion XL is a newer family designed around 1024-pixel images. It usually needs more memory than SD 1.5. Its checkpoints and companion files are not interchangeable with SD 1.5 files. A separate refiner is optional in some tools, not a requirement for DM Studio's base-model setup.",
  ],
  [
    "FLUX",
    "Model families",
    "A different image-model family using a flow-based process rather than the same architecture as Stable Diffusion. FLUX.1 schnell is designed for very few steps; dev has different guidance, step, and licensing needs. DM Studio's bundled schnell setup uses four steps and fixed guidance. Do not copy SDXL settings blindly.",
  ],
  [
    "MOSS-Image, Krea 2 and Qwen-Image",
    "Model families",
    "Experimental MOSS-Image Base and SFT setups use pinned diffusion weights, a Qwen3.5 text encoder, a FLUX.2 VAE and a tokenizer. The setups share the three companions and reuse exact matching local files. Their defaults are 512 × 512, 20 steps and guidance 3. The pinned MOSS stacks support image-to-image and inpainting on Apple silicon Macs with Metal. In Create, choose a source image, adjust Strength, and add a mask to limit an edit to a painted region. MOSS-Image Base and SFT support compatible LoRAs; adapters with unknown compatibility are marked but not blocked, and only selected examples have been tested. " +
      "Experimental Krea 2 Raw and Turbo setups share a Qwen3-VL 4B text encoder and Wan 2.1 VAE. Raw defaults to 52 steps and guidance 3.5; Turbo defaults to eight steps and guidance 1. The pinned Turbo stack also supports image-to-image and inpainting on Apple silicon Macs with Metal; Raw does not yet. Turbo is not a dedicated inpainting model, so expect visible seams at the mask edge and keep its default steps, guidance and flow shift; for quality masked edits, use SDXL Inpainting 0.1. Review the Krea 2 Community License and deployment terms, accept the corresponding official model's gated access terms, and save an authorized Hugging Face token before downloading. In the setup details, Accept Krea 2 Community License and request access opens the official model page; the license is accepted on Hugging Face, not in DM Studio. This button and Manage access in Settings appear only while access is blocked, above the License table. They share a row when space permits and wrap on narrower screens. Manage access in Settings opens Settings to save the token, then Check again verifies access. License restrictions remain visible after access is verified, and download confirmation still requires reviewing the files and license. " +
      "The experimental original Qwen-Image setup uses pinned diffusion weights, a Qwen2.5-VL text encoder and Qwen-Image VAE; its default is 512 × 512, 20 steps and guidance 2.5. Qwen-Image 2.1 uses a different VAE and Qwen3-VL text encoder, defaults to 512 × 512, 20 steps and guidance 6, and can output transparency when prompted. Qwen-Image 2.1 Turbo shares those companions and uses a fixed eight-step schedule with guidance 1. The pinned Turbo text setup also supports strength-based image-to-image on Apple silicon Macs with Metal, without masks. " +
      "Separate experimental Qwen-Image 2.1 Edit and Turbo Edit setups add a Qwen3-VL vision encoder and require a reference image on an Apple silicon Mac with Metal. Describe the desired change in the prompt. This is reference editing, with no denoising strength; it is not strength-based image-to-image. You cannot combine it with a mask or LoRA. Gallery retains the reference for re-runs and blocks a re-run if it is missing or changed; Re-run from this image uses the saved image as the new reference. Tested examples do not guarantee edit quality. The 2.1 licenses permit only non-commercial research and evaluation; review their terms before use. Memory estimates are not calibrated for these families, so fit is unknown. Krea 2 and Qwen-Image LoRAs are not yet supported. Qwen-Image inpainting is not yet supported. Qwen-Image Layered and MAGE variants are not supported. Recognizing a file does not establish that its companions, settings, or generation features are supported. Review each component's license and access terms before downloading or using it.",
  ],
  [
    "Model families and fine-tunes",
    "Model families",
    "A family is the underlying design, like a type of engine. A fine-tune is a version trained further for a style or subject. Model names are not reliable proof of family or compatibility: DM Studio inspects file headers. A catalog's declared family is only a hint.",
  ],
  [
    "Checkpoints and companion files",
    "Model files",
    "A checkpoint holds trained model weights. Some checkpoints package everything together; other setups need several files. The diffusion model makes the picture, text encoders interpret your words, and a VAE converts the model's compact image representation into visible pixels. A single downloaded file may not be a complete setup. My models groups known downloads by their source model page, independently of whether that page is bookmarked. A shared file counts toward each page with a verified checksum association, without storing another copy. Imported files and files without a verified source remain individual entries. Catalog model details put files first, followed by a separator and the description and other information. Setup previews instead put descriptive text, Create and sample prompts before required files. Catalog files include downloaded and not-yet-downloaded choices; CivitAI uses the selected version. Available local files have a green card border as well as a downloaded label. Expand Local file details to inspect location, compatibility and setup usage, create with a ready file, reveal it, or review its removal without leaving the model page. Select a setup's available required file to open its source model page with that file's local details expanded; files without a known source retain standalone details. A file from another version or no longer listed by the provider remains accessible under Local files from this model. If the catalog is unavailable, known local files and their actions remain accessible with an explicit catalog error. The link-out icon immediately before Close opens the provider page.",
  ],
  [
    "Tokenizer files",
    "Model files",
    "Some setups need a tokenizer JSON file alongside model weights. DM Studio accepts a local tokenizer only when its exact checksum and size match a trusted bundled setup; it is not a standalone model. Folder imports look for tokenizer.json only when a trusted setup expects it. Arbitrary JSON files are not imported. The MOSS-Image Base and SFT setups use the same pinned tokenizer.",
  ],
  [
    "Reusable generation setups",
    "Model files",
    "A setup remembers a named file stack, optional LoRA weights, generation defaults and named test prompts. Models separates My models, which lists downloads and model files, from Setups, which lists bundled and custom setups. Import files…, Import folder… and Refresh sit in the My models toolbar; New setup and Refresh sit in the Setups toolbar. Sort by orders files newest or oldest added, by name, largest or smallest, or by source; it orders setups custom first, by name, by size, or ready first. Each choice lasts until DM Studio quits. In Models, open the Setups tab, select a setup and choose Manage setups in the preview header to rename or edit a custom setup. Clone icons sit beside the setup rows; Delete icons appear only for custom setups. Both require explicit confirmation, and Cancel changes nothing. New setup in the Setups toolbar starts a configuration from a bundled setup or supported local checkpoint. The editor has one Save setup button on the right, not New, Clone or Delete controls. Create selects setups and generates images; it does not host the setup editor. A setup-name link in Create opens its preview in Models. Optional subtitle and description fields describe a custom setup: the subtitle appears beneath its card name, while the description is shown directly without a redundant heading. Bundled cards and descriptions explain each setup's intended use and limitations without new quality claims. A bundled clone starts with those notes, which you can edit. Descriptive text, Create and clickable sample prompt rows appear before required files; prompts include negative prompts where supplied. Bundled definitions stay unchanged; clones reuse the same model files rather than copying them. Deleting a setup never deletes shared model files or saved images. To free disk space, choose Delete setup files under a setup's required files. It lists what will be removed before anything happens: files only that setup uses are deleted, files other setups also use are kept unless you select Also delete shared files, and files imported from their original location are only removed from the list, never deleted. It is unavailable while a download is running. Download the setup again later to restore it. Custom configurations persist across app restarts. The file stack offers only verified local matches for each role, including declared LLM text, vision, or tokenizer assets where a bundled setup requires them. Missing required files and incompatible retained companions block generation; remove or replace them explicitly. A base swap keeps companion and LoRA choices for review, rather than silently substituting files. Multi-file companion choices and custom-setup LoRAs require an exact trusted stack declaration; matching family names, filenames and catalog labels are not enough. This conservative policy can leave no selectable alternatives, even when other downloaded files look similar. Use Review files and downloads in Models for missing bundled files, review access, license and size information, and confirm any download there. Arbitrary future assets are not inferred or accepted. Save setup explicitly to keep metadata, defaults and prompt edits; completion appears in a toast. Changes in Create are temporary and do not silently overwrite saved defaults. Advanced, Reset to recommended settings restores a custom setup's saved generation settings and LoRA weights; it also clears the negative prompt and selects a random seed, as before. There is no separate Use saved defaults button. After saving an unchanged ready configuration, Run beside a named test prompt sends it through the normal generation queue with saved settings and LoRAs, a random seed, and no source image or mask. Quick trials are text-to-image, so inpainting-only models still require their normal source and mask workflow in Create. Clicking a sample prompt row in a ready preview prefills Create without starting a job; rows stay visible but disabled until required files are ready. Edits cannot mutate an already queued job or saved image: each records its resolved file identities, weights and effective settings. If the selected setup changed or was deleted in Models, Create blocks generation until you explicitly select a current setup. Gallery retains recorded settings when exact files remain available and explains any replacement. Existing curated setup selections and their measured evidence are unchanged; no new best-quality or hardware-fit claim is implied.",
  ],
  [
    "Setup sample prompts",
    "Model files",
    "Sample prompts and Create actions in a setup preview are enabled only when the required files are ready and the setup is available on this device. If the setup is unsupported here or its readiness cannot be checked, the actions remain visible but disabled with an explanation. Selecting a disabled sample prompt does not open Create or start a generation.",
  ],
  [
    "Setup capabilities",
    "Model files",
    "A setup's Capabilities table shows what its pinned files support, so you can decide before downloading. Supported and Not supported are fixed by the setup: downloading files or installing the image engine never changes them. Whether you can generate now is shown separately as the setup's readiness (missing files, image engine). When a supported capability needs hardware this device lacks, its row adds a Not available on this device note instead of hiding the capability. Supported does not guarantee image quality or compatibility with every LoRA. Unknown appears only for a saved setup whose unpinned local checkpoint is absent, so its layout cannot be inspected. Dedicated 9-channel SD 1.5 and SDXL checkpoints, including SDXL Inpainting 0.1, require a source image and painted mask: ordinary text-to-image and unmasked image-to-image are Not supported. Inpainting, including these dedicated checkpoints, requires an Apple silicon Mac with Metal; compatible LoRAs follow that same restriction for inpainting-only setups. Readiness checks that files are present at their expected sizes; setup details do not re-hash multi-gigabyte weights, and generation verifies component checksums before loading files, so changed content is rejected before use. The app keeps capability results in memory and loads them when you open a setup detail; opening the saved setup list does not wait for this request. Reopening an unchanged setup does not repeat the capability request. Imports, completed downloads, file removals and saved setup changes invalidate this shared snapshot; Check again and Refresh also refresh it. Returning focus to the app alone does not. The snapshot is not saved to disk and cannot bypass generation-time validation. A failed refresh shows an error with Retry capabilities rather than stale rows.",
  ],
  [
    "Model search filters",
    "Model files",
    "In Models, Find a model, open the File types dropdown beside the search field to select Checkpoint, Diffusion model, Text encoder, VAE or LoRA. It shows the selection count; Clear removes all selections. Escape closes the dropdown and returns focus to its trigger; clicking outside also closes it. Multiple selections match any selected category (OR); no selection includes all supported categories. These are model/component roles, not file extensions such as SafeTensors or GGUF. Hover, focus or click the Catalog coverage and limitations info icon beside the search hint for provider details. Escape, moving the pointer away or moving focus away closes the overlay. CivitAI supports Checkpoint, VAE and LoRA categories; diffusion weights and text encoders have no separate supported category in this integration, so selecting only those returns no CivitAI results, not an unfiltered search. CivitAI VAE files still require supported formats, checksums and successful scans before download and cannot generate alone. Hugging Face discovers repositories from explicit category tags or bounded inspection of configuration and SafeTensors headers: at most 20 repositories, 12 additional range reads total, and 256 KiB per read. Missing, gated, oversized or unrecognized evidence can omit valid repositories. Names only guide what to inspect; they do not prove a type or compatibility. No full model weights are downloaded during discovery. Hugging Face LoRA discovery does not add equivalent LoRA-specific remote compatibility checking. Always inspect the selected files: a matching category is not a guarantee of runtime compatibility. Mature-content settings, creator permissions, authentication and explicit download confirmation still apply.",
  ],
  [
    "Downloads",
    "Model files",
    "My models shows one transfer at a time; other downloads wait in the queue, and you can keep searching. Rows stay in place as progress arrives. The matching file on a model page also shows its queue status, received bytes, download progress, verification, saving, or error, with Cancel or Retry as appropriate. Setup downloads show aggregate progress above their required files. Cancel stops an active transfer and deletes its partial data. Cancelling stays visible until cleanup finishes; cancelled jobs disappear from Downloads afterward. Failed or interrupted jobs offer Retry and Cancel in My models. Cancelling these inactive jobs preserves completed files and retained partials; delete retained partials separately if needed. If Retry reports that the dependency plan changed, cancel the old job, return to the setup, check its current files, and confirm a new download plan. To download a cancelled file again, return to its model page and add it to the queue. Completed downloads appear under Files grouped by source model page rather than Downloads. Transfer speeds depend on the source and your connection; a large file can remain at 0% while its received-byte count increases.",
  ],
  [
    "Model bookmarks",
    "Model files",
    "Use the star beside a model page to save it in Bookmarks. Setups are not bookmarked; open them from the Setups tab. Setup bookmarks saved by an earlier version remain listed and can be removed. Stars are stored locally in DM Studio's app data across restarts; they do not require a provider account or download. Bookmarks are listed newest first, based on when they were starred. A Hugging Face bookmark covers the whole repository, and a CivitAI bookmark covers all model versions. Downloading a file automatically bookmarks its source model page, not the individual file. Existing verified download provenance also restores model-page bookmarks; names and matching filenames are not used to guess a source. Downloaded means at least one known downloaded file from that page is currently available locally, not that the whole model is ready or compatible. You can remove its star without deleting files; it stays removed across restarts until another file from that page is downloaded. Removing files clears Downloaded but keeps the bookmark. Bookmarks show cached details offline, which may be outdated, and a star does not confirm availability or compatibility. Removing a star never deletes model files. CivitAI mature bookmarks remain saved but hidden while mature catalog results are off in Settings; existing downloads with unknown model maturity also stay hidden until it is verified. Storage and refresh errors are shown so you can retry.",
  ],
  [
    "LoRA",
    "Model files",
    "A small add-on that changes a base model's style or subject; it is not a standalone checkpoint. Import a local SafeTensors LoRA or find one in CivitAI, then in Create open Advanced and choose one from the LoRA dropdown to add it immediately, up to eight. Advanced opens automatically when a setup or re-run preselects adapters. If a LoRA blocks generation, select Review LoRA settings in Advanced to reopen the controls. The dropdown resets after each selection and is disabled at eight adapters until you remove one. The number beside each added adapter is its weight or strength, from -2 to 2 (default 1); 0 has no effect. Select X (Remove) to remove a row. Added adapters leave the dropdown until removed. Disabled dropdown entries belong to a different model family or have missing or changed files; their names stay visible without explanatory suffixes. Hover, focus, or click the info icon beside LoRA adapters for guidance and a link here. Long adapter names are truncated; hover to see the full name. A missing or incompatible recorded adapter stays visible as a greyed-out row with a disabled weight input, an enabled X, and a warning below the whole row. GGUF adapters are not accepted, though GGUF base models are unaffected. A detected family is only a hint, not a compatibility guarantee. Known family mismatches are blocked. An adapter whose compatibility is unknown shows a (compatibility unknown) note and can still be used; the result may fail or differ. Validation is limited to selected examples on macOS, not all adapters or devices. LoRAs may increase memory use; base-model fit estimates do not cover them. Saved images record selections and weights. Supported macOS/Metal image-to-image models can use the same adapters; their saved outputs also record the source checksum and strength. If a recorded adapter is missing or changed, re-import it or remove it with X. Changing a re-run's recorded LoRAs is allowed without an extra confirmation step, but the result will differ from the saved image. If saved settings cannot be verified, select another history item or start a New Session before generating. Some setups, such as SD 1.5 Stickers and SDXL Pixel Art, include a LoRA: downloading the setup fetches it, and choosing the setup in Create adds it at its default weight. Select one of a setup's sample prompts in Models to open it in Create without generating. Most LoRAs need their trigger words (listed by the creator) in the prompt, and they work best on the base model the creator recommends; a LoRA mostly refines a style the base model can already produce, so a matching family alone may show little change.",
  ],
  [
    "Quantization and file formats",
    "Model files",
    "Quantization stores weights using fewer bits to reduce size and memory use, sometimes at a quality cost. Q8 and Q4 describe different precision levels, not different model families. GGUF often contains quantized weights; SafeTensors stores tensors safely without executing Python. Neither extension alone guarantees compatibility, speed, or trustworthy provenance.",
  ],
  [
    "Prompt",
    "Inference controls",
    "Describe the subject, setting, composition, lighting, and style you want. Start simply and change one thing at a time. Longer prompts are not always better; models understand words differently.",
  ],
  [
    "Image-to-image",
    "Inference controls",
    "After selecting a source, use Replace source image or Remove source image on its thumbnail. These icons appear on hover or keyboard focus and remain visible on touch devices. Denoising strength guidance is available through the adjacent info button. " +
      "Choose an opaque PNG, JPEG/JPG, or BMP as the starting image for a new generation. RGB and grayscale PNGs are accepted, as are PNGs and BMPs with alpha only when every pixel is fully opaque; transparent images are rejected. Both the selected file and retained PNG are limited to 64 MiB, and the image is limited to 16 megapixels (16,777,216 pixels) before being center-cropped and resized to the selected output dimensions. Existing PNGs are retained unchanged. JPEG and BMP are converted to RGB PNG for previews and re-runs, applying JPEG EXIF orientation; the original file is untouched and the converted PNG does not retain metadata. Embedded color profiles are not color-managed, so wide-gamut JPEGs may look different from color-managed viewers. Conversion can use temporary memory, and the retained PNG can be larger than the original. Older image engines support retained sources up to 16 MiB only; larger retained sources require rebuilding or reinstalling the generation runtime. GIF, TIFF, WebP, HEIC/HEIF, and AVIF are not accepted. Denoising strength ranges from 0.05 to 1.00 and controls how much the starting image can change: lower values usually preserve more of its layout and details, while higher values allow stronger prompt-driven changes. It is not a quality setting, and the same value can behave differently with another model or image. At low step counts, multiple strengths can use the same denoising steps. On FLUX.1 Schnell's default four steps, the tested strength of 0.75 produced the same pixels as text-to-image both with and without a LoRA; try a lower strength when the source has too little influence. SSIM (structural similarity) compares the output with the source image; this test metric looks at luminance structure, not prompt accuracy or whether an image looks good. In one fixed test portrait, SSIM was 0.626 at strength 0.25 and 0.382 at 0.75, meaning the lower-strength result stayed closer to that source. These are test-only measurements, not ratings or guarantees for your generations. On macOS with Metal, image-to-image is enabled for standard SD 1.5, SDXL, and FLUX.1 model families with or without LoRAs. Select adapters in Advanced or use a setup's defaults; their normal compatibility checks still apply. Representative native tests cover the pinned SD 1.5 and SDXL base checkpoints and FLUX.1 schnell with selected adapters; other checkpoints and adapters in these families have not each been individually tested. A specialized variant detected as one of these families can pass the gate but is not individually validated; other architecture families and platforms remain unsupported. Image-to-image support means the source is passed through the runtime, not that every model produces good results; quality depends on the checkpoint, prompt, and settings. The source stays in local app data so Gallery can re-run it. Gallery image details show whether a reference was used and its strength; the View larger dialog previews the retained source when available. If the source is missing, its recorded use remains visible and the dialog reports that the preview is unavailable. Saved PNG metadata records the source checksum and strength, not the original path or image bytes. If the retained source is missing or changed, Create keeps its identity and strength visible with a local error. Generate is blocked until you replace or explicitly remove the source; the request never silently becomes text-to-image.",
  ],
  [
    "Inpainting",
    "Inference controls",
    "Use the info button beside Inpainting for mask guidance; Edit mask and Remove mask share a row. The info button beside Denoising strength explains stronger replacements and approximate previews. A compatible inpainting-only download needs a source image and painted mask, not text-to-image readiness; it is not an unusable download. " +
      "Around mask ignores retained Width and Height because the app calculates generation dimensions from the selected model and mask. When switching to Whole image, review and correct those retained dimensions if the new model does not support them. The memory estimate uses the model's default size; the actual generation size depends on the painted area. " +
      "Choose the Inpaint area in the mask dialog. Around mask, the default for new masks and recommended for small edits, generates only a blue-outlined context box around the painted area at the model's native resolution and blends it back into the full-size source: the result keeps the source size, Width and Height are hidden, and unpainted pixels stay unchanged. It gives small regions such as an eye far more detail and coherence with their surroundings, but it is not a quality guarantee. Whole image uses the chosen output size as described below. With Whole image, check the outlined output crop in the mask dialog: shaded areas are excluded. Save checks that painted pixels survive cropping and nearest-neighbor resizing; changing output dimensions rechecks the saved mask before Generate can be enabled. An area outside the crop needs different output dimensions or painting inside the crop; an area lost in resizing needs a larger painted region or output size. These are not missing or changed files. If feathering makes the entire area transparent, reduce feathering or paint a larger area. Low strength such as 0.20 may mainly reconstruct the source, with fewer actual denoising updates than the configured step count. For stronger replacements, try 0.65-0.85 while keeping the same source, mask, prompt, seed, model and sampling settings. This is model-dependent guidance, not an automatic settings change or a prompt-accuracy guarantee. Approximate masked preview means a coarse latent projection, not a fully decoded image; judge semantic results from the final image. Masked content controls what the model starts from inside the mask. Keep original, the default, starts from the source pixels and suits changing or refining an object. Fill from surroundings first replaces the painted pixels with colors pulled in from the unpainted edge, then denoises that fill; use it to remove an object, paint slightly beyond its outline including shadows, describe the background rather than the object in the prompt, and try strength 0.85-1.00. The fill is a simple color spread, not content-aware fill, so results depend on the model and remaining context. Gallery shows filled from surroundings in the image details, and saved PNG metadata records the choice. Older image engines must be rebuilt or reinstalled to use it. " +
      'Inpainting changes a painted part of a source image. On a supported model, choose an opaque source under Image-to-image and select Paint a mask to open a dialog with the image on the left and controls on the right. Paint the area to change in red. Use Paint, Erase, Clear mask, and the preview toggle; adjust brush size in source pixels. You can also focus the painting area, move with arrow keys (Shift moves faster), and press Space or Enter to paint or erase. Save mask before generating: Save commits the draft and closes the dialog. Close or Escape discards unsaved strokes and feather changes without removing a previously saved mask. The source thumbnail shows the saved red mask preview; Edit mask reopens it and Remove mask deletes the selection. Generate stays disabled while the dialog is open or inputs are unavailable, with a visible reason beside the button. The source and mask are center-cropped together and resized to the chosen output size, so parts outside the crop are not used. Feather ranges from 0 to 64 output pixels. Inside softens the transition within the painted area and preserves every unpainted pixel of the transformed source. Across boundary can also change the surrounding feather halo, but preserves pixels beyond it. These are post-generation blends, not soft-mask denoising; neither setting guarantees seamless or accurate results. Intermediate step previews are fast, low-detail projections resized and blended with the source using the same feather boundary; they are not full-quality decoded outputs. Denoising strength and the prompt affect the edited region, and different strengths can produce the same result with few-step models. Inpainting is available on Apple silicon Macs with Metal for ready standard SD 1.5 and SDXL checkpoints and complete, ready FLUX.1 configurations with diffusion model, CLIP-L, T5-XXL, and VAE slots. Individual checkpoints and component sets are not all tested; support is based on family and readiness, not a quality guarantee. Testing used an M3 Max; other Apple silicon devices are best-effort. Dedicated SD 1.5 and SDXL inpainting checkpoints (9-channel models that take the mask and masked image as extra inputs, usually named "inpainting") are labeled inpainting only and require a saved mask; they usually blend edits with their surroundings better than standard checkpoints. Native comparisons include Realistic Vision V5.1, ZenityX and SDXL Inpainting 0.1; other checkpoints are allowed by detected layout, not individually validated. Instruct-edit variants and other platforms remain unsupported; ordinary image-to-image support does not imply inpainting support. Selected or setup-default LoRAs can be used with a painted mask on supported models; normal compatibility and confirmation checks still apply. Individual model and adapter combinations have not all been tested, and adapters do not guarantee better results. The source and opaque binary mask are retained locally, each bounded to 64 MiB and 16 megapixels, so Gallery and session history can restore them without opening the editor. Saved PNG metadata records their checksums, strength, feather, placement, and selected adapter identities and weights, not the original path or image or mask bytes. A missing, changed, empty, corrupt, or mismatched mask blocks the request instead of being silently dropped. An older image engine must be rebuilt or reinstalled to use inpainting with LoRAs. ' +
      "SDXL Inpainting 0.1 is an experimental setup in Models. Its 6.46 GiB checkpoint is not lightweight; download it, choose it in Create, add a source and save a mask. It cannot generate from text alone or from an unmasked source. Its defaults are 832x1216, 20 steps, CFG 7, Euler a and Normal. Around mask uses approximately this pixel count and keeps the full source size. For clothing replacement, try strength 0.90 or 0.99 explicitly, Keep original and Around mask; these are suggestions, not automatic strength changes. In one fixed-seed clothing comparison on an M3 Max with 48 GiB, these strengths followed the black-outfit prompt better than 0.75 and took about 74 seconds. This does not guarantee correct anatomy, pose or identity preservation. Keep arms, hands and other details outside the painted area when they must stay unchanged; anything inside the mask may be regenerated. The pinned conversion comes from benjamin-paine/sd-xl-alternative-bases under OpenRAIL++; review its license before use. Photoshop-like clothing swaps can need additional pose or structure control, which is not included here.",
  ],
  [
    "Denoising strength and LoRA weight",
    "Inference controls",
    "Denoising strength controls how much the source image can change; LoRA weight controls how strongly an adapter modifies the base model. They are independent controls, not interchangeable measures of quality or style. A low denoising strength usually leaves less room for a prompt or adapter to change the source; raising LoRA weight does not guarantee that its style will appear or that source details will be preserved. For a source-led variation, try a lower denoising strength with the creator's recommended weight and trigger words, using the recommended base model. To compare results, keep the same source, prompt, seed, model, size, and sampling settings, and change one control at a time. Compare source plus LoRA against source without LoRA to assess the adapter, and against text plus LoRA without a source to assess source influence. There is no universal best combination: checkpoint, adapter, source, and step count all matter, especially with few-step models such as FLUX.1 Schnell.",
  ],
  [
    "Negative prompt",
    "Inference controls",
    "Describes things you want to avoid, such as blur. Not every family supports it: DM Studio disables it for the bundled FLUX.1 schnell setup. It is not a guaranteed content filter.",
  ],
  [
    "Seed",
    "Inference controls",
    "The number that chooses the initial random noise. Keep it fixed to compare settings; randomize it to explore compositions. The same seed alone does not reproduce an image: model files, prompt, size, sampler, scheduler, settings, and runtime/backend also matter. Runtime updates can change a re-run even with the same seed and settings. Different tools can differ too.",
  ],
  [
    "Steps",
    "Inference controls",
    "How many refinement passes the model takes. More steps take longer and eventually give diminishing returns. Fast or distilled models can need only a few steps; too many can make results worse. Start with the family's defaults.",
  ],
  [
    "Guidance / CFG",
    "Inference controls",
    "How strongly the model is pushed toward your prompt. Higher is not always better: it can cause harsh contrast, unnatural colors, or artifacts. CFG and newer flow-model guidance are not interchangeable controls. Some fast models use fixed guidance.",
  ],
  [
    "Sampler",
    "Inference controls",
    "The numerical method used to turn noise into an image, like choosing a route to the destination. Euler, Euler ancestral, Heun, and DPM++ 2M take different routes. They can change appearance, speed, and useful step counts; no sampler is universally best.",
  ],
  [
    "Scheduler",
    "Inference controls",
    "How the noise levels are spaced across the refinement steps, like deciding how long to spend on each part of the route. Karras, exponential, and uniform schedules distribute effort differently. DM Studio shows runtime normal scheduling as Normal. Use a sampler/scheduler combination recommended for the family.",
  ],
  [
    "Create workspace",
    "Inference controls",
    "Select the linked Model name beneath Create's model selector to open that setup in Models > Setups, or that local model in Models > My models. Files with a known source open their model page with the matching local file details expanded. " +
      "Create stays within the window: session history is on the left, the image preview is in the middle, and generation controls are on the right. Each pane scrolls independently; Generate stays at the bottom of the controls while the settings above it scroll. The Model family line describes the selected model's architecture, not its settings-profile revision. Source image guidance is in the info icon beside Image-to-image: hover, focus, or click to open it, and use Escape to dismiss it. Its overlay uses the available panel width, up to 300px, rather than the narrow legend width. The right-side source preview is capped at 200px high without distorting the image; its top-right X removes the source, including during loading or an error. The X appears on source hover or keyboard focus; on devices without hover it stays visible. Center/result previews are unchanged. Gallery re-runs populate the form once generation options are available, while saved settings are rechecked inline. An image-to-image source loads and validates separately in its own area; Generate stays disabled until the required checks pass. Edits made during these checks are preserved. Selecting a history card restores its prompt, model, compatible settings, and fixed seed for review; completed images use the same availability checks as Gallery re-run. Model substitutions and unsupported settings are explained in Notes. Re-runs from Gallery or CivitAI show their source image in the center instead of an unrelated previous generation. This image is a visual reference only, not an image-to-image input, unless you chose Re-run from this image; it is replaced when you select another history item, start New Session, or queue a new generation. Changing the model in Create's dropdown keeps the current parameters; adjust any settings that the new model does not support before generating. Models' Create with this model or Create with this file action instead loads the selected model's recommended generation settings, including when you choose the same model again. It preserves your prompt, negative prompt, seed and source inputs; incompatible inputs still require review or explicit removal. Simply returning to the Create tab does not reset settings. Use + New Session at the top of history to clear the selected result and reset the form to fresh-launch defaults; previous generations and running jobs are preserved. Tall previews are contained rather than filling the page; View larger becomes available after generation completes. Preparation details and non-blocking warnings start collapsed under Notes, with a count. Review Notes before generating; blocking errors remain visible.",
  ],
  [
    "Resolution and aspect ratio",
    "Inference controls",
    "Width and height choose the shape and pixel count. Twice the width and height means four times as many pixels, often much more work and memory. Use the family's Square, Portrait, or Landscape presets first, or edit the Width and Height fields below them for a custom size. Selecting a preset updates both fields. Custom dimensions must stay within the selected model's limits and use the displayed pixel multiple. Stretching a small model far beyond its training size can duplicate subjects or distort anatomy.",
  ],
  [
    "Memory and fit estimates",
    "Hardware",
    "GPU memory (VRAM) holds data used by the graphics processor. Apple unified memory is shared with the system; discrete GPU memory is separate from system RAM. DM Studio's fit estimate is guidance, not a guarantee. Other apps, resolution, precision, and companion files affect memory. CPU offload can save VRAM but may slow generation.",
  ],
  [
    "Generation speed",
    "Hardware",
    "The first image may load gigabytes of weights; later images can reuse the loaded model. Model loading, image refinement, and saving are different costs. GPU backend, memory pressure, image size, steps, and model precision all affect speed. Lower steps or size can help, within the family's supported settings.",
  ],
  [
    "Compatibility, licenses, and access",
    "Model files",
    "Compatibility means DM Studio recognizes the file and can use it in a supported setup; it does not grant legal permission or promise hardware fit. Read the creator's license. On Hugging Face and CivitAI model pages, select files, then choose Download selected files beside Check compatibility. A dialog shows the selected files, sizes, license or creator permissions, and compatibility warnings. Review the terms and select the confirmation checkbox before adding files to the queue. Cancel queues nothing; opening the dialog again requires a fresh confirmation. Gated or sign-in-required files may need an approved account and a saved catalog key. Catalog keys are stored locally in DM Studio's app data and are not protected by Keychain or another OS credential manager. Keys saved before this storage change must be entered again. A checksum identifies exact bytes and helps detect transfer corruption, not whether a model is good or safe.",
  ],
  [
    "Gallery filters, sorting, and folder synchronization",
    "Gallery",
    "Use Include NSFW to include potentially NSFW-marked images. Initially it is off when Gallery thumbnail blurring is enabled in Settings, and on when blurring is disabled. Until you choose a value it follows that setting; your choice afterward changes visibility, not blurring. In Models, select any combination of saved models; Clear all shows every model. Unknown model includes images with missing or unreadable generation metadata. Date created sorts newest first, using file modification time for images without recorded metadata. Model sorts alphabetically; NSFW status puts unmarked/unknown images first. Use the direction button to reverse each order. Filtering and sorting apply before Show more. Reset filters clears model selections and returns NSFW visibility to its settings-based default without changing sorting. Choices survive tab navigation, not app restarts. Unmarked and Unknown never mean verified safe. Gallery listings come from a local SQLite index containing filenames and metadata, never image bytes. PNG files stay on disk with their embedded generation information intact. Existing outputs are indexed once; new generations and in-app deletions update the index automatically. After copying, editing, or deleting files outside DM Studio, use Sync folder to update the index. Ordinary navigation and app restarts do not scan the folder. Interrupted app-managed saves/deletions recover by checking their named files on the next Gallery listing.",
  ],
  [
    "Gallery and potentially NSFW labels",
    "Gallery",
    "New PNGs keep their generation settings and any LoRA selections for inspection and re-run. If the original model or its files are unavailable, Gallery warns before choosing the first available model. The saved prompt and seed are kept; saved settings are reused if compatible, otherwise the replacement model's defaults are used. The new image may be different, and some models do not use negative prompts. If no model is ready, re-run is unavailable. A CivitAI warning means the source marked the model or an adapter mature, not that DM Studio analyzed the image. Unrated images are Unknown, not verified safe. Use Mark image as NSFW below a completed Create result or in Gallery to label that image yourself. Unchecking it overrides source-based blurring only for that image, not other outputs from the model. Your local labels persist without rewriting the PNG. Re-run from this image, in image details and View larger, uses the saved image itself as the image-to-image source with the recorded prompt, model, and settings and the recorded strength (0.75 when none was recorded); any recorded mask is not carried over, so paint a new one if needed. For Qwen 2.1 reference-edit images it instead uses the saved image as a strengthless reference. Re-run with these settings keeps the original source and mask. Flagged thumbnails are blurred by default; selecting one intentionally shows the full image. Gallery blurring and showing mature catalog results are separate settings.",
  ],
  [
    "CivitAI example images",
    "Gallery",
    "The selected CivitAI model version may have example images above Files. Scroll horizontally through the continuous image strip, or focus an image and use Left/Right arrows or Home/End. Select any image to open its details; the X or Escape closes the dialog. The background cannot scroll while it is open; long image information scrolls independently. Ratings belong to each image: a CivitAI rating greater than 2 is flagged as potentially NSFW and blurs its thumbnail when mature-image blurring is enabled. Ratings from 0 through 2 are not flagged, and a missing rating remains Unknown. Opening an example intentionally reveals it and shows the metadata CivitAI provided. Unusable optional metadata does not hide the image: the dialog shows warnings. Seeds outside the local supported range are shown unchanged, not rounded. Prepare re-run fills Create for review even if the original model is not installed. It prefers the exact ready local model, otherwise the first ready model, and explains any substitution. Compatible parameters are copied individually; missing or unsupported settings use the selected model's defaults, missing text stays blank, and a missing or unsupported seed becomes random with a notice. Source resources, including LoRAs, are not applied automatically; select available adapters and weights deliberately. With no ready model, source parameters are retained and Generate stays disabled; add a model in Models and return to Create to match its settings. Choosing another local model preserves your current parameters; adjust unsupported values before generating. Re-run from this image does the same, and also downloads the example image from CivitAI and uses it as the image-to-image source at strength 0.75. Only PNG, JPEG, or BMP examples up to 64 MiB can be used; other formats such as WebP show an error and Create is not changed. Neither action downloads a model or starts generation. Results may differ: review everything and select Generate yourself.",
  ],
  [
    "AI agent access (MCP)",
    "Settings",
    "The optional MCP server lets compatible local chat clients use selected DM Studio model discovery, download queue, generation/editing, job, and Gallery workflows while the desktop app is running. It is off by default and binds only to this computer at http://127.0.0.1:39127/mcp. In Settings, enable it and copy the URL and bearer token into the client as an Authorization header. The token is stored in DM Studio's private app data, is shown only in these settings, and can be rotated; rotation immediately invalidates the previous token. Never share it or put it in a public prompt, repository, or log. MCP does not expose catalog API keys, arbitrary Tauri commands, shell access, or filesystem browsing. Downloads happen only when the corresponding download tool is called. Image edits can pass bounded base64 image data; DM Studio still applies its normal model, source, mask, and settings validation. The app must remain open; the separate headless server and OpenAI-compatible API are not part of this feature.",
  ],
  [
    "Loaded models",
    "Settings",
    "After a job, DM Studio keeps the model loaded so the next image with it starts without reloading. On Apple Silicon it keeps up to two models by default; Settings > Loaded models shows the current numeric maximum and lets you choose one, two, or three. Choosing two restores the device default. The limit is a ceiling, not a guarantee: an extra model stays loaded only while enough memory is free, and jobs that move part of the model to system memory keep only that one. Windows (CUDA) keeps one. Loaded models lists them, most recently used first; select a name to open it in Models. Unload or Unload all frees memory for other apps; they are unavailable while an image is generating. Every model unloads automatically after 10 minutes without a job. Changing LoRAs never reloads a model. While an image starts, Create names each stage: Checking model file appears only when DM Studio must confirm a model's checksum. Windows performs a full checksum whenever verification is required; macOS can reuse verification for an unchanged file. Loading model appears only when the model is not already loaded; Preparing image covers encoding the prompt and source image; Finishing image covers decoding and saving after the last step.",
  ],
] as const;

const chapters = [
  {
    title: "Basics",
    category: "Basics",
    summary: "How image generation works",
  },
  {
    title: "Model families",
    category: "Model families",
    summary: "SDXL, FLUX, and fine-tunes",
  },
  {
    title: "Model files",
    category: "Model files",
    summary: "Checkpoints, bookmarks, LoRA, formats, and access",
  },
  {
    title: "Inference controls",
    category: "Inference controls",
    summary: "Prompts, seed, sampling, and resolution",
  },
  {
    title: "Hardware and performance",
    category: "Hardware",
    summary: "Memory, fit estimates, and speed",
  },
  {
    title: "Gallery",
    category: "Gallery",
    summary: "Saved settings and content labels",
  },
  {
    title: "Settings",
    category: "Settings",
    summary: "Loaded models and local MCP access",
  },
].map((chapter) => ({
  ...chapter,
  concepts: concepts.filter(([, category]) => category === chapter.category),
}));

export default function Help({ initialTopic }: { initialTopic?: string }) {
  const preview = useRef<HTMLElement>(null);
  const [query, setQuery] = useState("");
  const [selectedTitle, setSelectedTitle] = useState(
    chapters.find((chapter) =>
      chapter.concepts.some(([title]) => title === initialTopic),
    )?.title ?? chapters[0].title,
  );
  const search = query.trim().toLowerCase();
  const matches = chapters.filter((chapter) =>
    [chapter.title, chapter.summary, ...chapter.concepts.flat()]
      .join(" ")
      .toLowerCase()
      .includes(search),
  );
  const selected =
    matches.find(({ title }) => title === selectedTitle) ?? matches[0];
  useEffect(() => {
    if (preview.current) preview.current.scrollTop = 0;
  }, [selected?.title]);
  useEffect(() => {
    if (initialTopic) {
      Array.from(preview.current?.querySelectorAll("h4") ?? [])
        .find((heading) => heading.textContent === initialTopic)
        ?.focus();
    }
  }, [initialTopic]);
  return (
    <section className="help-workspace" aria-label="Quick reference">
      <div className="help-browser">
        <section className="help-navigation" aria-label="Concepts">
          <h2>Quick reference</h2>
          <p className="muted-copy">
            Plain-language guidance, available offline.
          </p>
          <label htmlFor="help-search">Search the reference</label>
          <input
            id="help-search"
            type="search"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Try seed, SDXL, memory…"
          />
          <p className="muted-copy" role="status">
            {matches.length
              ? `${matches.length} chapters`
              : "No matching chapters. Try another term."}
          </p>
          <ul className="model-search-results">
            {matches.map(({ title, summary }) => (
              <li key={title}>
                <button
                  type="button"
                  className="model-search-result help-concept"
                  aria-pressed={selected?.title === title}
                  onClick={() => setSelectedTitle(title)}
                >
                  <strong>{title}</strong>
                  <span aria-hidden="true">{summary}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
        <section
          ref={preview}
          className="help-preview"
          aria-label="Concept explanation"
        >
          {selected ? (
            <article key={selected.title}>
              <span className="eyebrow">Quick reference</span>
              <h3>{selected.title}</h3>
              {selected.concepts.map(([title, , explanation]) => (
                <section key={title} className="help-topic">
                  <h4 tabIndex={title === initialTopic ? -1 : undefined}>
                    {title}
                  </h4>
                  <p>{explanation}</p>
                </section>
              ))}
              <p className="help-reading-note">
                Start with family defaults and change one setting at a time.
              </p>
            </article>
          ) : (
            <div className="model-detail-empty">
              <h3>Find a chapter</h3>
              <p>Search by name or topic to explore the reference.</p>
            </div>
          )}
        </section>
      </div>
    </section>
  );
}
