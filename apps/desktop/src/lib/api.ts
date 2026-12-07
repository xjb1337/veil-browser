import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type {
  AddKernelRequest,
  ApiInfo,
  BatchStartResult,
  BootstrapPayload,
  CreateProfileRequest,
  CreateTemplateRequest,
  DetectedProxy,
  FingerprintConfig,
  GeoProbeResult,
  KernelDownloadStatus,
  KernelEntry,
  ManagerEvent,
  OsType,
  Profile,
  ProfileTemplate,
  ProfileWithStatus,
  ProxyConfig,
  RuntimeProfileStatus,
  UpdateProfileRequest,
  UpdateTemplateRequest,
} from "../types";

const API_BASE = "http://127.0.0.1:47890/api/v1";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function isTauri(): boolean {
  return isTauriRuntime();
}

async function httpJson<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(`${API_BASE}${path}`, {
    headers: { "Content-Type": "application/json", ...(init?.headers ?? {}) },
    ...init,
  });
  if (!res.ok) {
    let msg = `HTTP ${res.status}`;
    try {
      const err = (await res.json()) as { error?: string };
      if (err.error) msg = err.error;
    } catch {
      // ignore json parse failure
    }
    throw new Error(msg);
  }
  if (res.status === 204) return undefined as T;
  return (await res.json()) as T;
}

export const api = {
  async bootstrapState(): Promise<BootstrapPayload> {
    if (isTauri()) return invoke<BootstrapPayload>("bootstrap_state");
    const [profiles, templates, kernels, api_info] = await Promise.all([
      api.listProfiles(),
      api.listTemplates(),
      api.listKernels(),
      api.getApiInfo(),
    ]);
    return { profiles, templates, kernels, api_info };
  },

  async subscribeEvents(onEvent: (ev: ManagerEvent) => void): Promise<() => void> {
    if (!isTauri()) return () => {};
    return listen<ManagerEvent>("veil://event", (event) => {
      onEvent(event.payload);
    });
  },

  async batchStartProfiles(
    ids: string[],
    options?: { enable_cdp?: boolean; start_url?: string; headless?: boolean }
  ): Promise<BatchStartResult[]> {
    if (isTauri()) {
      return invoke<BatchStartResult[]>("batch_start_profiles", { ids, options });
    }
    const results: BatchStartResult[] = new Array(ids.length);
    let cursor = 0;
    const worker = async () => {
      while (cursor < ids.length) {
        const idx = cursor++;
        const id = ids[idx];
        try {
          const status = await api.startProfile(id, options);
          results[idx] = { profile_id: id, status, error: null };
        } catch (err) {
          results[idx] = {
            profile_id: id,
            status: null,
            error: err instanceof Error ? err.message : String(err),
          };
        }
      }
    };
    await Promise.all(
      Array.from({ length: Math.min(4, ids.length) }, () => worker())
    );
    return results;
  },

  async batchStopProfiles(ids: string[]): Promise<number> {
    if (isTauri()) return invoke<number>("batch_stop_profiles", { ids });
    await Promise.all(ids.map((id) => api.stopProfile(id)));
    return ids.length;
  },

  async stopAllProfiles(): Promise<number> {
    if (isTauri()) return invoke<number>("stop_all_profiles");
    const list = await api.listProfiles();
    const runningIds = list.filter((p) => p.runtime.running).map((p) => p.id);
    if (runningIds.length === 0) return 0;
    await Promise.all(runningIds.map((id) => api.stopProfile(id)));
    return runningIds.length;
  },

  async getApiInfo(): Promise<ApiInfo> {
    if (isTauri()) return invoke<ApiInfo>("get_api_info");
    const health = await httpJson<{ running_count: number }>("/health");
    return {
      api_url: "http://127.0.0.1:47890",
      data_dir: "local",
      running_count: health.running_count,
    };
  },

  async listProfiles(): Promise<ProfileWithStatus[]> {
    if (isTauri()) return invoke<ProfileWithStatus[]>("list_profiles");
    return httpJson<ProfileWithStatus[]>("/profiles");
  },

  async createProfile(req: CreateProfileRequest): Promise<Profile> {
    if (isTauri()) return invoke<Profile>("create_profile", { req });
    return httpJson<Profile>("/profiles", {
      method: "POST",
      body: JSON.stringify(req),
    });
  },

  async updateProfile(id: string, patch: UpdateProfileRequest): Promise<Profile> {
    if (isTauri()) return invoke<Profile>("update_profile", { id, patch });
    return httpJson<Profile>(`/profiles/${id}`, {
      method: "PUT",
      body: JSON.stringify(patch),
    });
  },

  async deleteProfile(id: string): Promise<void> {
    if (isTauri()) return invoke<void>("delete_profile", { id });
    await httpJson<void>(`/profiles/${id}`, { method: "DELETE" });
  },

  async startProfile(
    id: string,
    options?: { enable_cdp?: boolean; start_url?: string; headless?: boolean }
  ): Promise<RuntimeProfileStatus> {
    if (isTauri()) return invoke<RuntimeProfileStatus>("start_profile", { id, options });
    return httpJson<RuntimeProfileStatus>(`/profiles/${id}/start`, {
      method: "POST",
      body: JSON.stringify(options ?? {}),
    });
  },

  async stopProfile(id: string): Promise<void> {
    if (isTauri()) return invoke<void>("stop_profile", { id });
    await httpJson<void>(`/profiles/${id}/stop`, { method: "POST" });
  },

  async generateFingerprint(params: {
    seed?: number;
    os?: OsType;
    browser_major?: number;
  }): Promise<{ fingerprint: FingerprintConfig; warnings: string[] }> {
    if (isTauri()) {
      return invoke<{ fingerprint: FingerprintConfig; warnings: string[] }>(
        "generate_fingerprint",
        params
      );
    }
    return httpJson<{ fingerprint: FingerprintConfig; warnings: string[] }>(
      "/fingerprint/generate",
      {
        method: "POST",
        body: JSON.stringify(params),
      }
    );
  },

  async probeProxy(proxy: ProxyConfig): Promise<GeoProbeResult> {
    if (isTauri()) return invoke<GeoProbeResult>("probe_proxy", { proxy });
    return httpJson<GeoProbeResult>("/proxies/probe", {
      method: "POST",
      body: JSON.stringify(proxy),
    });
  },

  async detectLocalProxies(): Promise<DetectedProxy[]> {
    if (isTauri()) return invoke<DetectedProxy[]>("detect_local_proxies");
    return httpJson<DetectedProxy[]>("/proxies/detect");
  },

  async importProxies(
    content: string,
    filename?: string
  ): Promise<DetectedProxy[]> {
    if (isTauri()) {
      return invoke<DetectedProxy[]>("import_proxies", {
        content,
        filename: filename ?? null,
      });
    }
    return httpJson<DetectedProxy[]>("/proxies/import", {
      method: "POST",
      body: JSON.stringify({ content, filename: filename ?? null }),
    });
  },

  async listKernels(): Promise<KernelEntry[]> {
    if (isTauri()) return invoke<KernelEntry[]>("list_kernels");
    return httpJson<KernelEntry[]>("/kernels");
  },

  async addKernel(req: AddKernelRequest): Promise<KernelEntry> {
    if (isTauri()) return invoke<KernelEntry>("add_kernel", { req });
    return httpJson<KernelEntry>("/kernels", {
      method: "POST",
      body: JSON.stringify(req),
    });
  },

  async rescanKernels(): Promise<KernelEntry[]> {
    if (isTauri()) return invoke<KernelEntry[]>("rescan_kernels");
    return httpJson<KernelEntry[]>("/kernels/rescan", { method: "POST" });
  },

  async setDefaultKernel(id: string): Promise<void> {
    if (isTauri()) return invoke<void>("set_default_kernel", { id });
    await httpJson<void>(`/kernels/${id}/default`, { method: "POST" });
  },

  async deleteKernel(id: string): Promise<void> {
    if (isTauri()) return invoke<void>("delete_kernel", { id });
    await httpJson<void>(`/kernels/${id}`, { method: "DELETE" });
  },

  async cloneProfile(id: string, name?: string): Promise<Profile> {
    if (isTauri()) {
      return invoke<Profile>("clone_profile", { id, name: name ?? null });
    }
    return httpJson<Profile>(`/profiles/${id}/clone`, {
      method: "POST",
      body: JSON.stringify({ name: name ?? null }),
    });
  },

  async listTemplates(): Promise<ProfileTemplate[]> {
    if (isTauri()) return invoke<ProfileTemplate[]>("list_templates");
    return httpJson<ProfileTemplate[]>("/templates");
  },

  async createTemplate(req: CreateTemplateRequest): Promise<ProfileTemplate> {
    if (isTauri()) return invoke<ProfileTemplate>("create_template", { req });
    return httpJson<ProfileTemplate>("/templates", {
      method: "POST",
      body: JSON.stringify(req),
    });
  },

  async updateTemplate(
    id: string,
    patch: UpdateTemplateRequest
  ): Promise<ProfileTemplate> {
    if (isTauri()) {
      return invoke<ProfileTemplate>("update_template", { id, patch });
    }
    return httpJson<ProfileTemplate>(`/templates/${id}`, {
      method: "PUT",
      body: JSON.stringify(patch),
    });
  },

  async deleteTemplate(id: string): Promise<void> {
    if (isTauri()) return invoke<void>("delete_template", { id });
    await httpJson<void>(`/templates/${id}`, { method: "DELETE" });
  },

  async createProfileFromTemplate(
    templateId: string,
    name?: string
  ): Promise<Profile> {
    if (isTauri()) {
      return invoke<Profile>("create_profile_from_template", {
        templateId,
        name: name ?? null,
      });
    }
    return httpJson<Profile>(`/templates/${templateId}/instantiate`, {
      method: "POST",
      body: JSON.stringify({ name: name ?? null }),
    });
  },

  async startCftDownload(): Promise<KernelDownloadStatus> {
    if (isTauri()) return invoke<KernelDownloadStatus>("start_cft_download");
    return httpJson<KernelDownloadStatus>("/kernels/download-cft", {
      method: "POST",
    });
  },

  async getCftDownloadStatus(): Promise<KernelDownloadStatus> {
    if (isTauri()) return invoke<KernelDownloadStatus>("get_cft_download_status");
    return httpJson<KernelDownloadStatus>("/kernels/download-status");
  },
};
