export type OsType = "windows" | "mac_os" | "linux";
export type WebRtcMode = "disabled" | "altered" | "real";
export type NoiseMode = "noise" | "off";
export type StealthMode = "native" | "spoofed";
export type ProxyProtocol = "direct" | "http" | "https" | "socks5";
export type KernelKind = "standard_chrome" | "chromium_for_testing" | "patched_chromium";

export interface GeoLocation {
  latitude: number;
  longitude: number;
  accuracy: number;
}

export interface FingerprintConfig {
  seed: number;
  os: OsType;
  os_version: string;
  browser_version: string;
  user_agent: string;
  platform: string;
  languages: string[];
  timezone: string;
  geolocation: GeoLocation | null;
  screen_width: number;
  screen_height: number;
  device_scale_factor: number;
  hardware_concurrency: number;
  device_memory: number;
  webgl_vendor: string;
  webgl_renderer: string;
  canvas_mode: NoiseMode;
  audio_mode: NoiseMode;
  client_rects_mode: NoiseMode;
  webrtc_mode: WebRtcMode;
  stealth_mode: StealthMode;
  fonts: string[];
}

export interface ProxyConfig {
  protocol: ProxyProtocol;
  host: string;
  port: number;
  username: string | null;
  password: string | null;
  sync_geo: boolean;
}

export interface Profile {
  id: string;
  name: string;
  group_name: string;
  notes: string;
  proxy: ProxyConfig;
  fingerprint: FingerprintConfig;
  kernel_id: string | null;
  extensions: string[];
  start_url: string | null;
  created_at: string;
  updated_at: string;
  sync_version: number;
}

export interface RuntimeProfileStatus {
  profile_id: string;
  running: boolean;
  pid: number | null;
  local_proxy_port: number | null;
  cdp_port: number | null;
  ws_endpoint: string | null;
  started_at: string | null;
}

export interface ProfileWithStatus extends Profile {
  runtime: RuntimeProfileStatus;
}

export interface GeoProbeResult {
  ip: string;
  country: string;
  country_code: string;
  region: string;
  city: string;
  timezone: string;
  latitude: number;
  longitude: number;
  language: string;
  languages: string[];
  latency_ms: number;
}

export interface DetectedProxy {
  label: string;
  source: string;
  proxy: ProxyConfig;
}

export interface KernelEntry {
  id: string;
  name: string;
  executable_path: string;
  version: string;
  kind: KernelKind;
  is_default: boolean;
  created_at: string;
}

export interface ApiInfo {
  api_url: string;
  data_dir: string;
  running_count: number;
}

export interface CreateProfileRequest {
  name: string;
  group_name: string;
  notes: string;
  proxy: ProxyConfig;
  fingerprint?: FingerprintConfig;
  os: OsType;
  seed?: number;
  browser_major?: number;
  kernel_id: string | null;
  extensions: string[];
  start_url: string | null;
}

export interface UpdateProfileRequest {
  name?: string;
  group_name?: string;
  notes?: string;
  proxy?: ProxyConfig;
  fingerprint?: FingerprintConfig;
  kernel_id?: string | null;
  extensions?: string[];
  start_url?: string | null;
}

export interface AddKernelRequest {
  name: string;
  executable_path: string;
  version: string;
  kind: KernelKind;
  is_default: boolean;
}

export interface ProfileTemplate {
  id: string;
  name: string;
  description: string;
  is_builtin: boolean;
  group_name: string;
  os: OsType;
  timezone: string;
  languages: string[];
  webrtc_mode: WebRtcMode;
  canvas_mode: NoiseMode;
  audio_mode: NoiseMode;
  client_rects_mode: NoiseMode;
  proxy: ProxyConfig;
  kernel_id: string | null;
  start_url: string | null;
  created_at: string;
  updated_at: string;
}

export interface CreateTemplateRequest {
  name: string;
  description: string;
  group_name: string;
  os: OsType;
  timezone: string;
  languages: string[];
  webrtc_mode: WebRtcMode;
  canvas_mode: NoiseMode;
  audio_mode: NoiseMode;
  client_rects_mode: NoiseMode;
  proxy: ProxyConfig;
  kernel_id: string | null;
  start_url: string | null;
}

export interface UpdateTemplateRequest {
  name?: string;
  description?: string;
  group_name?: string;
  os?: OsType;
  timezone?: string;
  languages?: string[];
  webrtc_mode?: WebRtcMode;
  canvas_mode?: NoiseMode;
  audio_mode?: NoiseMode;
  client_rects_mode?: NoiseMode;
  proxy?: ProxyConfig;
  kernel_id?: string | null;
  start_url?: string | null;
}

export type DownloadState =
  | "idle"
  | "fetching_meta"
  | "downloading"
  | "extracting"
  | "done"
  | "error";

export interface KernelDownloadStatus {
  state: DownloadState;
  version: string;
  source: string;
  downloaded_bytes: number;
  total_bytes: number | null;
  percent: number;
  message: string;
  kernel_id: string | null;
}

export type BusyAction = "starting" | "stopping" | "deleting" | "cloning";

export interface BootstrapPayload {
  profiles: ProfileWithStatus[];
  templates: ProfileTemplate[];
  kernels: KernelEntry[];
  api_info: ApiInfo;
}

export interface BatchStartResult {
  profile_id: string;
  status: RuntimeProfileStatus | null;
  error: string | null;
}

export type ManagerEvent =
  | { type: "profile_started"; status: RuntimeProfileStatus }
  | { type: "profile_stopped"; profile_id: string }
  | { type: "profile_upserted"; profile: Profile }
  | { type: "profile_deleted"; profile_id: string }
  | { type: "profiles_changed" }
  | { type: "templates_changed" }
  | { type: "kernels_changed" };
