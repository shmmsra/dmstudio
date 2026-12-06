import { getGenerationOptions, type GenerationOptionsResponse } from "./core";
import { errorMessage } from "./modelLabels";

interface CapabilitySnapshot {
  revision: number;
  loading: boolean;
  response?: GenerationOptionsResponse;
  error?: string;
}

export class SetupCapabilityCache {
  private snapshot: CapabilitySnapshot = { revision: 0, loading: false };
  private pending?: Promise<void>;
  private listeners = new Set<() => void>();

  constructor(
    private readonly fetchOptions: () => Promise<GenerationOptionsResponse> = getGenerationOptions,
  ) {}

  getSnapshot = (): CapabilitySnapshot => this.snapshot;

  subscribe = (listener: () => void): (() => void) => {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  };

  invalidate = (): void => {
    this.pending = undefined;
    this.publish({ revision: this.snapshot.revision + 1, loading: false });
  };

  load = (): Promise<void> => {
    if (this.snapshot.response) return Promise.resolve();
    if (this.pending) return this.pending;
    const revision = this.snapshot.revision;
    this.publish({ revision, loading: true });
    this.pending = this.fetchOptions().then(
      (response) => {
        if (this.snapshot.revision !== revision) return;
        this.pending = undefined;
        this.publish({ revision, loading: false, response });
      },
      (failure: unknown) => {
        if (this.snapshot.revision !== revision) return;
        this.pending = undefined;
        this.publish({
          revision,
          loading: false,
          error: errorMessage(failure),
        });
      },
    );
    return this.pending;
  };

  private publish(snapshot: CapabilitySnapshot): void {
    this.snapshot = snapshot;
    for (const listener of this.listeners) listener();
  }
}
