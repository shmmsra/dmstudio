import { useEffect, useId, useState } from "react";
import {
  enqueueGeneration,
  getSetupEditor,
  saveCustomSetup,
  type CustomSetup,
  type GenerationJob,
  type GenerationSampler,
  type GenerationSchedulerOption,
  type SavedSetup,
  type SetupEditorResponse,
  type SetupSlot,
  type SetupTemplate,
} from "./core";
import ImageDetailDialog from "./ImageDetailDialog";
import { useToast } from "./Toasts";

export const setupRoleLabels: Record<SetupSlot, string> = {
  checkpoint: "Checkpoint",
  "diffusion-model": "Diffusion weights",
  "clip-l": "CLIP-L text encoder",
  "t5-xxl": "T5 text encoder",
  llm: "LLM text encoder",
  "llm-vision": "LLM vision encoder",
  tokenizer: "Tokenizer",
  vae: "VAE",
};

export function matchingTemplate(
  configuration: CustomSetup,
  templates: SetupTemplate[],
) {
  const matches = templates.filter(
    (template) =>
      template.configuration.profile.kind === configuration.profile.kind &&
      template.configuration.profile.id === configuration.profile.id &&
      template.configuration.profile.revision ===
        configuration.profile.revision,
  );
  return (
    matches.find((template) =>
      template.configuration.files.some((file) =>
        configuration.files.some(
          (selected) =>
            selected.slot === file.slot && selected.sha256 === file.sha256,
        ),
      ),
    ) ?? matches[0]
  );
}

function stackProblems(
  configuration: CustomSetup,
  template: SetupTemplate | undefined,
) {
  if (!template)
    return ["The original base is unavailable. Choose a current base setup."];
  const problems: string[] = [];
  for (const required of template.files) {
    const selected = configuration.files.find(
      (file) => file.slot === required.slot,
    );
    if (!selected)
      problems.push(`Choose a ${setupRoleLabels[required.slot]} file.`);
    else if (selected.sha256 !== required.sha256)
      problems.push(
        `${setupRoleLabels[required.slot]} is not verified for this stack.`,
      );
    else if (!required.available)
      problems.push(`${setupRoleLabels[required.slot]} is missing or changed.`);
  }
  if (
    configuration.files.some(
      (file) => !template.files.some((required) => required.slot === file.slot),
    )
  )
    problems.push("Remove files this base setup does not use.");
  if (
    configuration.loras.some(
      (lora) => !template.loras.some((choice) => choice.sha256 === lora.sha256),
    )
  )
    problems.push("A LoRA is missing or not verified for this exact stack.");
  return problems;
}

function failureMessage(error: unknown) {
  return error instanceof Error ? error.message : String(error);
}

export default function SetupEditor({
  initialModelId,
  initialSubtitle,
  initialDescription,
  onClose,
  onSaved,
  onGenerated,
  onOpenModels,
}: {
  initialModelId: string | null;
  initialSubtitle?: string;
  initialDescription?: string;
  onClose: () => void;
  onSaved: (saved: SavedSetup) => Promise<void>;
  onGenerated: (job: GenerationJob) => void;
  onOpenModels: (modelId: string) => void;
}) {
  const [snapshot, setSnapshot] = useState<SetupEditorResponse | null>(null);
  const [draft, setDraft] = useState<CustomSetup | null>(null);
  const [saved, setSaved] = useState<SavedSetup | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const notify = useToast();
  const formId = useId();

  useEffect(() => {
    let disposed = false;
    void getSetupEditor()
      .then((response) => {
        if (disposed) return;
        setSnapshot(response);
        const current = response.setups.find((item) =>
          initialModelId?.startsWith(`custom:${item.id}:`),
        );
        setSaved(current ?? null);
        const base =
          response.templates.find((item) => item.modelId === initialModelId)
            ?.configuration ?? response.templates[0]?.configuration;
        setDraft(
          current?.configuration ??
            (base
              ? {
                  ...base,
                  subtitle: base.subtitle || initialSubtitle || "",
                  description: base.description || initialDescription || "",
                }
              : null),
        );
      })
      .catch((failure: unknown) => {
        if (!disposed) setError(failureMessage(failure));
      });
    return () => {
      disposed = true;
    };
  }, [initialModelId, initialSubtitle, initialDescription, attempt]);

  const template =
    draft && snapshot ? matchingTemplate(draft, snapshot.templates) : undefined;
  const problems = draft ? stackProblems(draft, template) : [];
  const dirty =
    !saved || JSON.stringify(saved.configuration) !== JSON.stringify(draft);

  const action = async (operation: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await operation();
    } catch (failure: unknown) {
      setError(failureMessage(failure));
    } finally {
      setBusy(false);
    }
  };

  const chooseSaved = (item: SavedSetup) => {
    setSaved(item);
    setDraft(item.configuration);
    setError(null);
  };

  return (
    <ImageDetailDialog
      title="Generation setups"
      closeLabel="Close setup editor"
      infoLabel="Saved setups"
      className="setup-editor-dialog"
      onClose={() => {
        if (!busy) onClose();
      }}
      stage={
        <form
          id={formId}
          className="setup-editor-form"
          aria-label="Edit setup"
          onSubmit={(event) => {
            event.preventDefault();
            if (!draft || busy) return;
            void action(async () => {
              const result = await saveCustomSetup(draft, saved);
              setSaved(result);
              setDraft(result.configuration);
              setSnapshot(
                (current) =>
                  current && {
                    ...current,
                    setups: [
                      ...current.setups.filter((item) => item.id !== result.id),
                      result,
                    ],
                  },
              );
              await onSaved(result);
              notify("Setup saved.");
            });
          }}
        >
          {error && (
            <p role="alert" className="dependency-error">
              {error}
            </p>
          )}
          {!snapshot && !error && (
            <p role="status">Loading setups and verifying local files...</p>
          )}
          {!snapshot && error && (
            <button
              type="button"
              className="button-secondary"
              onClick={() => {
                setError(null);
                setAttempt((value) => value + 1);
              }}
            >
              Try again
            </button>
          )}
          {draft && snapshot && (
            <>
              <label>
                Setup name
                <input
                  required
                  maxLength={100}
                  value={draft.name}
                  disabled={busy}
                  onChange={(event) =>
                    setDraft({ ...draft, name: event.target.value })
                  }
                />
              </label>
              <label>
                Subtitle
                <input
                  maxLength={160}
                  value={draft.subtitle ?? ""}
                  disabled={busy}
                  placeholder="A short summary shown beneath the setup name"
                  onChange={(event) =>
                    setDraft({ ...draft, subtitle: event.target.value })
                  }
                />
              </label>
              <label>
                Description
                <textarea
                  maxLength={2000}
                  value={draft.description ?? ""}
                  disabled={busy}
                  placeholder="Describe the setup and how you use it"
                  onChange={(event) =>
                    setDraft({ ...draft, description: event.target.value })
                  }
                />
              </label>
              <label>
                Base setup
                <select
                  value={template?.modelId ?? ""}
                  disabled={busy}
                  onChange={(event) => {
                    const next = snapshot.templates.find(
                      (item) => item.modelId === event.target.value,
                    );
                    if (!next) return;
                    const baseFiles = next.configuration.files.filter(
                      (file) =>
                        file.slot === "checkpoint" ||
                        file.slot === "diffusion-model",
                    );
                    setDraft({
                      ...draft,
                      profile: next.configuration.profile,
                      defaults: next.configuration.defaults,
                      files: [
                        ...baseFiles,
                        ...draft.files.filter(
                          (file) =>
                            file.slot !== "checkpoint" &&
                            file.slot !== "diffusion-model",
                        ),
                      ],
                    });
                  }}
                >
                  {!template && <option value="">Choose a base setup</option>}
                  {snapshot.templates.map((item) => (
                    <option key={item.modelId} value={item.modelId}>
                      {item.displayName}
                    </option>
                  ))}
                </select>
              </label>
              <p className="muted-copy">
                Changing the base keeps companion choices for review. Conflicts
                block generation; no files are silently replaced.
              </p>
              <fieldset disabled={busy}>
                <legend>File stack</legend>
                {template?.files.map((required) => {
                  const selected = draft.files.find(
                    (file) => file.slot === required.slot,
                  );
                  const mismatch =
                    selected && selected.sha256 !== required.sha256;
                  return (
                    <div className="setup-file-row" key={required.slot}>
                      <label>
                        {setupRoleLabels[required.slot]}
                        <select
                          value={selected?.sha256 ?? ""}
                          onChange={(event) =>
                            setDraft({
                              ...draft,
                              files: [
                                ...draft.files.filter(
                                  (file) => file.slot !== required.slot,
                                ),
                                ...(event.target.value
                                  ? [
                                      {
                                        slot: required.slot,
                                        sha256: event.target.value,
                                      },
                                    ]
                                  : []),
                              ],
                            })
                          }
                        >
                          <option value="">
                            Choose a compatible local file
                          </option>
                          {mismatch && (
                            <option value={selected.sha256} disabled>
                              Incompatible current file
                            </option>
                          )}
                          <option
                            value={required.sha256}
                            disabled={!required.available}
                          >
                            {required.available ? "" : "Missing: "}
                            {required.displayName}
                          </option>
                        </select>
                      </label>
                      <button
                        type="button"
                        className="button-secondary"
                        disabled={!selected}
                        onClick={() =>
                          setDraft({
                            ...draft,
                            files: draft.files.filter(
                              (file) => file.slot !== required.slot,
                            ),
                          })
                        }
                      >
                        Remove {setupRoleLabels[required.slot]}
                      </button>
                    </div>
                  );
                })}
                {draft.files
                  .filter(
                    (file) =>
                      !template?.files.some(
                        (required) => required.slot === file.slot,
                      ),
                  )
                  .map((file) => (
                    <p key={file.slot}>
                      {setupRoleLabels[file.slot]} is not used by this base.{" "}
                      <button
                        className="button-secondary"
                        type="button"
                        onClick={() =>
                          setDraft({
                            ...draft,
                            files: draft.files.filter(
                              (item) => item.slot !== file.slot,
                            ),
                          })
                        }
                      >
                        Remove {setupRoleLabels[file.slot]}
                      </button>
                    </p>
                  ))}
                <p className="muted-copy">
                  Only verified local matches are selectable. Other encoders,
                  VAEs and adapters need exact-stack compatibility evidence, not
                  just a matching family name.
                </p>
              </fieldset>
              <div
                role="status"
                className={problems.length ? "dependency-error" : "muted-copy"}
              >
                {problems.length ? problems.join(" ") : "Ready"}
              </div>
              {template && problems.length > 0 && (
                <button
                  type="button"
                  className="button-secondary"
                  disabled={busy}
                  onClick={() => {
                    onOpenModels(template.modelId);
                  }}
                >
                  Review files and downloads in Models
                </button>
              )}
              <fieldset disabled={busy}>
                <legend>LoRAs</legend>
                {draft.loras.map((lora, index) => (
                  <div className="setup-file-row" key={lora.sha256}>
                    <span>
                      {template?.loras.find(
                        (item) => item.sha256 === lora.sha256,
                      )?.displayName ?? "Missing or unverified LoRA"}
                    </span>
                    <label>
                      Weight {index + 1}
                      <input
                        required
                        type="number"
                        min={-2}
                        max={2}
                        step={0.05}
                        value={lora.weight}
                        onChange={(event) =>
                          setDraft({
                            ...draft,
                            loras: draft.loras.map((item, position) =>
                              position === index
                                ? {
                                    ...item,
                                    weight: Number(event.target.value),
                                  }
                                : item,
                            ),
                          })
                        }
                      />
                    </label>
                    <button
                      type="button"
                      className="button-secondary"
                      onClick={() =>
                        setDraft({
                          ...draft,
                          loras: draft.loras.filter(
                            (_, position) => position !== index,
                          ),
                        })
                      }
                    >
                      Remove LoRA {index + 1}
                    </button>
                  </div>
                ))}
                <label>
                  Add compatible LoRA
                  <select
                    value=""
                    disabled={draft.loras.length >= 8}
                    onChange={(event) => {
                      if (event.target.value)
                        setDraft({
                          ...draft,
                          loras: [
                            ...draft.loras,
                            { sha256: event.target.value, weight: 1 },
                          ],
                        });
                    }}
                  >
                    <option value="">Choose a verified local adapter</option>
                    {template?.loras
                      .filter(
                        (item) =>
                          !draft.loras.some(
                            (selected) => selected.sha256 === item.sha256,
                          ),
                      )
                      .map((item) => (
                        <option key={item.sha256} value={item.sha256}>
                          {item.displayName}
                        </option>
                      ))}
                  </select>
                </label>
                {template?.loras.length === 0 && (
                  <p className="muted-copy">
                    No local LoRAs have verified compatibility with this exact
                    stack. The existing direct-file workflow remains available
                    for explicitly reviewed adapters.
                  </p>
                )}
              </fieldset>
              {template && (
                <fieldset className="setup-defaults" disabled={busy}>
                  <legend>Saved generation defaults</legend>
                  {(["width", "height", "steps", "cfgScale"] as const).map(
                    (field) => (
                      <label key={field}>
                        {
                          {
                            width: "Width",
                            height: "Height",
                            steps: "Steps",
                            cfgScale: "Guidance (CFG)",
                          }[field]
                        }
                        <input
                          required
                          type="number"
                          min={template.options[field].minimum}
                          max={template.options[field].maximum}
                          step={
                            field === "width" || field === "height"
                              ? template.options.dimensionMultiple
                              : field === "cfgScale"
                                ? 0.1
                                : 1
                          }
                          value={draft.defaults[field]}
                          onChange={(event) =>
                            setDraft({
                              ...draft,
                              defaults: {
                                ...draft.defaults,
                                [field]: Number(event.target.value),
                              },
                            })
                          }
                        />
                      </label>
                    ),
                  )}
                  <label>
                    Sampler
                    <select
                      value={draft.defaults.sampler}
                      onChange={(event) => {
                        const sampler = template.options.samplers.find(
                          (item: GenerationSampler) =>
                            item === event.target.value,
                        );
                        if (sampler)
                          setDraft({
                            ...draft,
                            defaults: { ...draft.defaults, sampler },
                          });
                      }}
                    >
                      {template.options.samplers.map((item) => (
                        <option key={item}>{item}</option>
                      ))}
                    </select>
                  </label>
                  <label>
                    Scheduler
                    <select
                      value={draft.defaults.scheduler}
                      onChange={(event) => {
                        const scheduler = template.options.schedulers.find(
                          (item: GenerationSchedulerOption) =>
                            item === event.target.value,
                        );
                        if (scheduler)
                          setDraft({
                            ...draft,
                            defaults: { ...draft.defaults, scheduler },
                          });
                      }}
                    >
                      {template.options.schedulers.map((item) => (
                        <option key={item}>{item}</option>
                      ))}
                    </select>
                  </label>
                </fieldset>
              )}
              <fieldset disabled={busy}>
                <legend>Named test prompts</legend>
                {draft.prompts.map((prompt, index) => (
                  <div className="setup-test-prompt" key={index}>
                    <label>
                      Test name {index + 1}
                      <input
                        required
                        maxLength={100}
                        value={prompt.name}
                        onChange={(event) =>
                          setDraft({
                            ...draft,
                            prompts: draft.prompts.map((item, position) =>
                              position === index
                                ? { ...item, name: event.target.value }
                                : item,
                            ),
                          })
                        }
                      />
                    </label>
                    <label>
                      Prompt {index + 1}
                      <textarea
                        required
                        maxLength={2000}
                        value={prompt.prompt}
                        onChange={(event) =>
                          setDraft({
                            ...draft,
                            prompts: draft.prompts.map((item, position) =>
                              position === index
                                ? { ...item, prompt: event.target.value }
                                : item,
                            ),
                          })
                        }
                      />
                    </label>
                    <label>
                      Negative prompt {index + 1}
                      <textarea
                        maxLength={2000}
                        value={prompt.negativePrompt}
                        onChange={(event) =>
                          setDraft({
                            ...draft,
                            prompts: draft.prompts.map((item, position) =>
                              position === index
                                ? {
                                    ...item,
                                    negativePrompt: event.target.value,
                                  }
                                : item,
                            ),
                          })
                        }
                      />
                    </label>
                    <button
                      type="button"
                      className="button-secondary"
                      disabled={
                        dirty ||
                        problems.length > 0 ||
                        !saved ||
                        template?.inpaintingOnly
                      }
                      onClick={() => {
                        if (saved)
                          void action(async () => {
                            const response = await enqueueGeneration({
                              modelId: `custom:${saved.id}:${saved.revision}`,
                              prompt: prompt.prompt,
                              negativePrompt: prompt.negativePrompt,
                              settings: saved.configuration.defaults,
                              seed: null,
                              loras: saved.configuration.loras,
                            });
                            onGenerated(response.job);
                            notify(`Queued ${prompt.name}.`);
                          });
                      }}
                    >
                      Run {prompt.name || `test ${index + 1}`}
                    </button>
                    <button
                      type="button"
                      className="button-secondary"
                      onClick={() =>
                        setDraft({
                          ...draft,
                          prompts: draft.prompts.filter(
                            (_, position) => position !== index,
                          ),
                        })
                      }
                    >
                      Remove test {index + 1}
                    </button>
                  </div>
                ))}
                <button
                  type="button"
                  className="button-secondary"
                  disabled={draft.prompts.length >= 16}
                  onClick={() =>
                    setDraft({
                      ...draft,
                      prompts: [
                        ...draft.prompts,
                        { name: "", prompt: "", negativePrompt: "" },
                      ],
                    })
                  }
                >
                  Add test prompt
                </button>
                <p className="muted-copy">
                  Save changes before running a test. Tests use saved defaults
                  and the normal generation queue, without source images or
                  masks.
                </p>
                {template?.inpaintingOnly && (
                  <p className="muted-copy">
                    This setup is inpainting only. Use Create with a source
                    image and saved mask instead of a text-only trial.
                  </p>
                )}
              </fieldset>
            </>
          )}
        </form>
      }
    >
      <p className="muted-copy setup-editor-introduction">
        A reusable file stack, defaults and test prompts. Bundled setups stay
        unchanged; clones share the same model files.
      </p>
      <button
        className="button-primary setup-editor-save"
        type="submit"
        form={formId}
        disabled={busy || !draft || !dirty}
      >
        {busy ? "Working..." : "Save setup"}
      </button>
      <h3>Saved setups</h3>
      <ul className="setup-saved-list">
        {snapshot?.setups.map((item) => (
          <li key={item.id}>
            <button
              className="button-secondary"
              type="button"
              disabled={busy}
              aria-pressed={saved?.id === item.id}
              onClick={() => chooseSaved(item)}
            >
              {item.configuration.name}
            </button>
          </li>
        ))}
      </ul>
    </ImageDetailDialog>
  );
}
