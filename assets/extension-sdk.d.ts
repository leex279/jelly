/** API v1 for extension pages and panels. Injected by the host. */
export type Json = null | boolean | number | string | Json[] | {[key: string]: Json};
export type Settings = {[key: string]: Json};
export interface ExtensionContext {
  readonly extension: string;
  readonly jelly: string | null;
  readonly project: string | null;
  readonly theme: "light" | "dark";
  readonly permissions: readonly string[];
}
export interface JellySummary {
  name: string;
  project: string;
  kind?: string;
  about: string;
  version: number;
  archived: boolean;
  [key: string]: unknown;
}
export interface ExtensionJob {
  id: string;
  job: string;
  jelly: string;
  status: "queued" | "running" | "succeeded" | "failed" | "cancelled";
  progress: number;
  result: Json;
  error: string | null;
}
export interface CreateJelly {
  name: string;
  project?: string;
  about?: string;
  recipe: string;
}
export interface ExtensionSDK {
  readonly ready: Promise<ExtensionContext>;
  readonly context: ExtensionContext | undefined;
  jellies: {
    list(): Promise<JellySummary[]>;
    read(name?: string): Promise<Json>;
    invoke(name: string | undefined, verb: string, args?: Json): Promise<unknown>;
    create(options: CreateJelly): Promise<unknown>;
  };
  storage: {
    get(): Promise<Settings>;
    set(value: Settings): Promise<unknown>;
  };
  jobs: {
    list(): Promise<ExtensionJob[]>;
    run(job: string, name?: string): Promise<ExtensionJob>;
    get(id: string): Promise<ExtensionJob>;
    cancel(id: string): Promise<ExtensionJob>;
  };
  media: {
    list(name?: string): Promise<string[]>;
    read(name: string | undefined, file: string): Promise<Blob>;
    upload(name: string | undefined, file: string, bytes: Blob | ArrayBuffer): Promise<unknown>;
  };
  navigation: { open(name: string): Promise<boolean> };
  events(fn: (event: {[key: string]: unknown}) => void): () => void;
}
declare global {
  const jelly: ExtensionSDK;
}
