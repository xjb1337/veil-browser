import {
  Dices,
  FileUp,
  Loader2,
  Play,
  Radar,
  ScanSearch,
  SlidersHorizontal,
  Wifi,
  X,
} from "lucide-react";
import { memo, useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import type {
  CreateProfileRequest,
  DetectedProxy,
  FingerprintConfig,
  KernelEntry,
  NoiseMode,
  OsType,
  ProfileTemplate,
  ProfileWithStatus,
  ProxyConfig,
  ProxyProtocol,
  StealthMode,
  UpdateProfileRequest,
  WebRtcMode,
} from "../types";
import { StartUrlCombobox } from "./StartUrlCombobox";
import { TimezoneCombobox } from "./TimezoneCombobox";

interface ProfileModalProps {
  open: boolean;
  editing: ProfileWithStatus | null;
  templates: ProfileTemplate[];
  initialTemplate?: ProfileTemplate | null;
  kernels: KernelEntry[];
  onClose: () => void;
  onSaveCreate: (req: CreateProfileRequest) => Promise<void>;
  onSaveCreateAndStart?: (req: CreateProfileRequest) => Promise<void>;
  onSaveUpdate: (id: string, patch: UpdateProfileRequest) => Promise<void>;
}

type ProxyMode = "direct" | "detect" | "import" | "manual";

const DEFAULT_PROXY: ProxyConfig = {
  protocol: "direct",
  host: "",
  port: 0,
  username: null,
  password: null,
  sync_geo: false,
};

export const ProfileModal = memo(function ProfileModal({
  open,
  editing,
  templates,
  initialTemplate,
  kernels,
  onClose,
  onSaveCreate,
  onSaveCreateAndStart,
  onSaveUpdate,
}: ProfileModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  const [selectedTemplateId, setSelectedTemplateId] = useState("");
  const [name, setName] = useState("");
  const [groupName, setGroupName] = useState("Default");
  const [notes, setNotes] = useState("");
  const [startUrl, setStartUrl] = useState("");
  const [kernelId, setKernelId] = useState<string>("");
  const [proxy, setProxy] = useState<ProxyConfig>(DEFAULT_PROXY);
  const [proxyMode, setProxyMode] = useState<ProxyMode>("direct");
  const [fp, setFp] = useState<FingerprintConfig | null>(null);

  const [detecting, setDetecting] = useState(false);
  const [detectedList, setDetectedList] = useState<DetectedProxy[]>([]);
  const [importText, setImportText] = useState("");
  const [importedList, setImportedList] = useState<DetectedProxy[]>([]);
  const [importing, setImporting] = useState(false);

  const [probing, setProbing] = useState(false);
  const [probeMsg, setProbeMsg] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [errMsg, setErrMsg] = useState<string | null>(null);

  const applyTemplateValues = (tpl: ProfileTemplate) => {
    setSelectedTemplateId(tpl.id);
    setGroupName(tpl.group_name);
    setNotes(tpl.description ?? "");
    setStartUrl(tpl.start_url ?? "");
    setKernelId(tpl.kernel_id ?? "");
    setProxy({ ...tpl.proxy });
    setProxyMode(tpl.proxy.protocol === "direct" ? "direct" : "manual");
    void api
      .generateFingerprint({
        os: tpl.os,
        seed: Math.floor(Math.random() * 1_000_000_000),
      })
      .then((res) => {
        setFp({
          ...res.fingerprint,
          timezone: tpl.timezone,
          languages:
            tpl.languages.length > 0 ? tpl.languages : res.fingerprint.languages,
          webrtc_mode: tpl.webrtc_mode,
          canvas_mode: tpl.canvas_mode,
          audio_mode: tpl.audio_mode,
          client_rects_mode: tpl.client_rects_mode,
        });
      });
  };

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (open) {
      setErrMsg(null);
      setProbeMsg(null);
      setDetectedList([]);
      setImportedList([]);
      setImportText("");
      if (editing) {
        setSelectedTemplateId("");
        setName(editing.name);
        setGroupName(editing.group_name);
        setNotes(editing.notes ?? "");
        setStartUrl(editing.start_url ?? "");
        setKernelId(editing.kernel_id ?? "");
        setProxy({ ...editing.proxy });
        setProxyMode(editing.proxy.protocol === "direct" ? "direct" : "manual");
        setFp({
          ...editing.fingerprint,
          stealth_mode: editing.fingerprint.stealth_mode ?? "native",
        });
      } else if (initialTemplate) {
        setName(`${initialTemplate.name} #${Math.floor(Math.random() * 900 + 100)}`);
        applyTemplateValues(initialTemplate);
      } else {
        setSelectedTemplateId("");
        setName("");
        setGroupName("Default");
        setNotes("");
        setStartUrl("");
        setKernelId("");
        setProxy({ ...DEFAULT_PROXY });
        setProxyMode("direct");
        void api.generateFingerprint({ os: "windows" }).then((res) => {
          setFp(res.fingerprint);
        });
      }
      if (!dialog.open) {
        dialog.showModal();
      }
    } else if (dialog.open) {
      dialog.close();
    }
  }, [open, editing, initialTemplate]);

  // Native closedby="any" fallback for runtimes without HTMLDialogElement.prototype.closedBy
  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog || "closedBy" in HTMLDialogElement.prototype) return;

    let pressedOutside = false;
    const isOutside = (e: PointerEvent) => {
      const r = dialog.getBoundingClientRect();
      return (
        e.clientX < r.left ||
        e.clientX > r.right ||
        e.clientY < r.top ||
        e.clientY > r.bottom
      );
    };
    const onDown = (e: PointerEvent) => {
      pressedOutside = isOutside(e);
    };
    const onUp = (e: PointerEvent) => {
      if (pressedOutside && isOutside(e)) dialog.close();
    };
    dialog.addEventListener("pointerdown", onDown);
    dialog.addEventListener("pointerup", onUp);
    return () => {
      dialog.removeEventListener("pointerdown", onDown);
      dialog.removeEventListener("pointerup", onUp);
    };
  }, []);

  const handleDialogClose = () => {
    const dialog = dialogRef.current;
    if (dialog) {
      dialog.returnValue = "";
    }
    onClose();
  };

  const regenerateFp = async (os: OsType, customSeed?: number) => {
    const res = await api.generateFingerprint({
      os,
      seed: customSeed ?? Math.floor(Math.random() * 1_000_000_000),
    });
    setFp((prev) =>
      prev
        ? {
            ...res.fingerprint,
            timezone: prev.timezone,
            languages: prev.languages,
            geolocation: prev.geolocation,
            stealth_mode: prev.stealth_mode ?? "native",
          }
        : res.fingerprint
    );
  };

  const handleModeSwitch = (mode: ProxyMode) => {
    setProxyMode(mode);
    setErrMsg(null);
    if (mode === "direct") {
      setProxy({ ...DEFAULT_PROXY });
    } else if (mode === "detect") {
      void runLocalDetect();
    } else if (mode === "manual" && proxy.protocol === "direct") {
      setProxy({ ...proxy, protocol: "http", port: proxy.port || 7890 });
    }
  };

  const runLocalDetect = async () => {
    setDetecting(true);
    setErrMsg(null);
    try {
      const list = await api.detectLocalProxies();
      setDetectedList(list);
      if (list.length > 0) {
        setProxy({ ...list[0].proxy });
      }
    } catch (e) {
      setErrMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setDetecting(false);
    }
  };

  const runImportParse = async (content: string, filename?: string) => {
    if (!content.trim()) return;
    setImporting(true);
    setErrMsg(null);
    try {
      const list = await api.importProxies(content, filename);
      setImportedList(list);
      if (list.length > 0) {
        setProxy({ ...list[0].proxy });
      }
    } catch (e) {
      setErrMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setImporting(false);
    }
  };

  const handleFilePicked = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const text = await file.text();
    setImportText(text);
    await runImportParse(text, file.name);
    e.target.value = "";
  };

  const handleProbe = async () => {
    setProbing(true);
    setProbeMsg(null);
    setErrMsg(null);
    try {
      const res = await api.probeProxy(proxy);
      setProbeMsg(
        `${res.ip} · ${res.country_code} ${res.city} · ${res.timezone} (${res.latency_ms}ms)`
      );
      if (fp) {
        setFp({
          ...fp,
          timezone: res.timezone,
          languages: res.languages,
          geolocation: {
            latitude: res.latitude,
            longitude: res.longitude,
            accuracy: 25,
          },
        });
      }
    } catch (e) {
      setErrMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setProbing(false);
    }
  };

  const submitProfile = async (andStart: boolean) => {
    if (!fp) return;
    if (!name.trim()) {
      setErrMsg("请输入环境名称");
      return;
    }
    if (proxy.protocol !== "direct" && (!proxy.host.trim() || proxy.port <= 0)) {
      setErrMsg("请先选择或填写有效的代理主机和端口");
      return;
    }

    setSaving(true);
    setErrMsg(null);
    try {
      const cleanedUrl = startUrl.trim() || null;
      if (editing) {
        await onSaveUpdate(editing.id, {
          name: name.trim(),
          group_name: groupName.trim() || "Default",
          notes: notes.trim(),
          proxy,
          fingerprint: fp,
          kernel_id: kernelId || null,
          start_url: cleanedUrl,
        });
      } else {
        const req: CreateProfileRequest = {
          name: name.trim(),
          group_name: groupName.trim() || "Default",
          notes: notes.trim(),
          proxy,
          fingerprint: fp,
          os: fp.os,
          seed: fp.seed,
          kernel_id: kernelId || null,
          extensions: [],
          start_url: cleanedUrl,
        };
        if (andStart && onSaveCreateAndStart) {
          await onSaveCreateAndStart(req);
        } else {
          await onSaveCreate(req);
        }
      }
      onClose();
    } catch (err) {
      setErrMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    await submitProfile(false);
  };

  const activeProxySummary =
    proxy.protocol === "direct"
      ? "直连 (Direct)"
      : `${proxy.protocol.toUpperCase()}://${proxy.host}:${proxy.port}`;

  return (
    <dialog
      ref={dialogRef}
      {...({ closedby: "any" } as Record<string, unknown>)}
      aria-labelledby="profile-modal-title"
      onClose={handleDialogClose}
    >
      <form
        onSubmit={handleSubmit}
        onKeyDown={(e) => {
          if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && !saving && fp) {
            e.preventDefault();
            void submitProfile(false);
          }
        }}
        className="flex flex-col max-h-[calc(100dvh-32px)]"
      >
        <div
          className="flex items-center justify-between px-5 py-4 border-b"
          style={{ borderColor: "var(--hairline)" }}
        >
          <h1 id="profile-modal-title" className="text-base font-semibold text-[#f7f8f8]">
            {editing ? "编辑环境" : "新建环境"}
          </h1>
          <button
            type="button"
            onClick={() => dialogRef.current?.close()}
            className="p-1 rounded-md text-[#8a8f98] hover:text-[#f7f8f8] hover:bg-[#18191a] cursor-pointer"
            aria-label="关闭窗口"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-5 overflow-y-auto flex flex-col gap-5">
          {!editing && templates.length > 0 && (
            <div
              className="flex flex-wrap items-center justify-between gap-2.5 px-3.5 py-2.5 rounded-xl border"
              style={{
                backgroundColor: "var(--surface-2)",
                borderColor: "var(--hairline)",
              }}
            >
              <span className="text-[12px] font-medium text-[#d0d6e0]">
                套用环境模板
              </span>
              <select
                aria-label="套用环境模板"
                value={selectedTemplateId}
                onChange={(e) => {
                  const tpl = templates.find((t) => t.id === e.target.value);
                  if (tpl) applyTemplateValues(tpl);
                }}
                className="veil-input w-64"
              >
                <option value="">不使用模板（空白环境）</option>
                {templates.map((t) => (
                  <option key={t.id} value={t.id}>
                    {t.is_builtin ? "[预设] " : ""}
                    {t.name}
                  </option>
                ))}
              </select>
            </div>
          )}

          {errMsg && (
            <div className="px-3 py-2 rounded-lg text-[12px] bg-[#e5484d]/15 border border-[#e5484d]/40 text-[#ffb3b5]">
              {errMsg}
            </div>
          )}

          {/* 基础设置 */}
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3.5">
            <label className="flex flex-col gap-1.5 text-[12px] text-[#8a8f98]">
              <span>环境名称</span>
              <input
                type="text"
                autoFocus
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="例如：Amazon-US-01"
                className="veil-input"
              />
            </label>

            <label className="flex flex-col gap-1.5 text-[12px] text-[#8a8f98]">
              <span>分组</span>
              <input
                type="text"
                value={groupName}
                onChange={(e) => setGroupName(e.target.value)}
                className="veil-input"
              />
            </label>

            <label className="flex flex-col gap-1.5 text-[12px] text-[#8a8f98]">
              <span>绑定内核</span>
              <select
                value={kernelId}
                onChange={(e) => setKernelId(e.target.value)}
                className="veil-input"
              >
                <option value="">默认内核</option>
                {kernels.map((k) => (
                  <option key={k.id} value={k.id}>
                    {k.name} ({k.version})
                  </option>
                ))}
              </select>
            </label>

            <div className="flex flex-col gap-1.5 text-[12px] text-[#8a8f98]">
              <span>起始页 URL</span>
              <StartUrlCombobox value={startUrl} onChange={setStartUrl} />
            </div>

            <label className="sm:col-span-2 flex flex-col gap-1.5 text-[12px] text-[#8a8f98]">
              <span>备注</span>
              <input
                type="text"
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                placeholder="可选，例如账号用途、地区说明..."
                className="veil-input"
              />
            </label>
          </div>

          {/* 代理配置：直连 / 检测本机代理 / 导入配置 / 手动配置 */}
          <div
            className="p-4 rounded-xl border flex flex-col gap-3"
            style={{
              backgroundColor: "var(--surface-2)",
              borderColor: "var(--hairline)",
            }}
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <span className="text-[13px] font-medium text-[#f7f8f8]">代理配置</span>
                <span className="font-mono-code text-[11px] px-2 py-0.5 rounded bg-[#18191a] text-[#d0d6e0] border border-[#23252a]">
                  {activeProxySummary}
                </span>
              </div>

              <button
                type="button"
                disabled={probing}
                onClick={handleProbe}
                className="veil-btn-secondary inline-flex items-center gap-1.5 text-[12px]"
              >
                {probing ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin" />
                ) : (
                  <Radar className="w-3.5 h-3.5" />
                )}
                <span>测试并同步地区</span>
              </button>
            </div>

            <div className="grid grid-cols-2 sm:grid-cols-4 gap-1.5 p-1 rounded-lg bg-[#0f1011] border border-[#23252a]">
              {(
                [
                  { id: "direct", label: "直连", icon: Wifi },
                  { id: "detect", label: "检测本机代理", icon: ScanSearch },
                  { id: "import", label: "导入配置", icon: FileUp },
                  { id: "manual", label: "手动配置", icon: SlidersHorizontal },
                ] as const
              ).map(({ id, label, icon: Icon }) => {
                const active = proxyMode === id;
                return (
                  <button
                    key={id}
                    type="button"
                    onClick={() => handleModeSwitch(id)}
                    className="flex items-center justify-center gap-1.5 py-1.5 px-2 rounded-md text-[12px] font-medium transition-colors cursor-pointer"
                    style={{
                      backgroundColor: active ? "var(--surface-3)" : "transparent",
                      color: active ? "var(--ink)" : "var(--ink-subtle)",
                    }}
                  >
                    <Icon className="w-3.5 h-3.5" />
                    <span>{label}</span>
                  </button>
                );
              })}
            </div>

            {proxyMode === "detect" && (
              <div className="flex flex-col gap-2">
                <div className="flex items-center justify-between gap-2">
                  <button
                    type="button"
                    disabled={detecting}
                    onClick={() => void runLocalDetect()}
                    className="veil-btn-secondary inline-flex items-center gap-1.5 text-[12px]"
                  >
                    {detecting ? (
                      <Loader2 className="w-3.5 h-3.5 animate-spin" />
                    ) : (
                      <ScanSearch className="w-3.5 h-3.5" />
                    )}
                    <span>{detecting ? "正在扫描..." : "重新扫描本机代理"}</span>
                  </button>

                  {detectedList.length > 0 && (
                    <span className="text-[11px] text-[#8a8f98]">
                      发现 {detectedList.length} 个可用通道
                    </span>
                  )}
                </div>

                {!detecting && detectedList.length === 0 && (
                  <div className="text-[12px] text-[#8a8f98] px-2.5 py-2 rounded-lg bg-[#0f1011] border border-[#23252a]">
                    未检测到系统代理或活跃本地代理端口，可切换「导入配置」或「手动配置」。
                  </div>
                )}

                {detectedList.length > 0 && (
                  <select
                    aria-label="选择检测到的本机代理"
                    value={`${proxy.protocol}|${proxy.host}|${proxy.port}`}
                    onChange={(e) => {
                      const picked = detectedList.find(
                        (d) =>
                          `${d.proxy.protocol}|${d.proxy.host}|${d.proxy.port}` ===
                          e.target.value
                      );
                      if (picked) setProxy({ ...picked.proxy });
                    }}
                    className="veil-input font-mono-code"
                  >
                    {detectedList.map((d, i) => (
                      <option
                        key={`${d.source}-${d.proxy.port}-${i}`}
                        value={`${d.proxy.protocol}|${d.proxy.host}|${d.proxy.port}`}
                      >
                        {d.label}
                      </option>
                    ))}
                  </select>
                )}
              </div>
            )}

            {proxyMode === "import" && (
              <div className="flex flex-col gap-2.5">
                <input
                  ref={fileInputRef}
                  type="file"
                  accept=".txt,.json,.csv,.yaml,.yml,.conf"
                  onChange={(e) => void handleFilePicked(e)}
                  className="hidden"
                />

                <div className="flex flex-wrap items-center gap-2">
                  <button
                    type="button"
                    disabled={importing}
                    onClick={() => fileInputRef.current?.click()}
                    className="veil-btn-secondary inline-flex items-center gap-1.5 text-[12px]"
                  >
                    <FileUp className="w-3.5 h-3.5" />
                    <span>选择配置文件</span>
                  </button>

                  <button
                    type="button"
                    disabled={importing || !importText.trim()}
                    onClick={() => void runImportParse(importText)}
                    className="veil-btn-secondary text-[12px] disabled:opacity-40"
                  >
                    {importing ? "解析中..." : "解析粘贴文本"}
                  </button>
                </div>

                <textarea
                  rows={3}
                  value={importText}
                  onChange={(e) => setImportText(e.target.value)}
                  placeholder="粘贴代理配置（URL / host:port:user:pass / CSV / JSON / Clash YAML / Sing-box）"
                  className="veil-input font-mono-code text-[12px] resize-y"
                />

                {importedList.length > 0 && (
                  <select
                    aria-label="选择已导入的代理节点"
                    value={`${proxy.protocol}|${proxy.host}|${proxy.port}|${proxy.username ?? ""}`}
                    onChange={(e) => {
                      const picked = importedList.find(
                        (d) =>
                          `${d.proxy.protocol}|${d.proxy.host}|${d.proxy.port}|${d.proxy.username ?? ""}` ===
                          e.target.value
                      );
                      if (picked) setProxy({ ...picked.proxy });
                    }}
                    className="veil-input font-mono-code"
                  >
                    {importedList.map((d, i) => (
                      <option
                        key={`${d.label}-${i}`}
                        value={`${d.proxy.protocol}|${d.proxy.host}|${d.proxy.port}|${d.proxy.username ?? ""}`}
                      >
                        {d.label}
                      </option>
                    ))}
                  </select>
                )}
              </div>
            )}

            {proxyMode === "manual" && (
              <div className="flex flex-col gap-2.5">
                <div className="grid grid-cols-1 sm:grid-cols-4 gap-2.5">
                  <select
                    aria-label="代理协议"
                    value={proxy.protocol}
                    onChange={(e) =>
                      setProxy({
                        ...proxy,
                        protocol: e.target.value as ProxyProtocol,
                      })
                    }
                    className="veil-input"
                  >
                    <option value="http">HTTP</option>
                    <option value="https">HTTPS</option>
                    <option value="socks5">SOCKS5</option>
                  </select>

                  <input
                    type="text"
                    value={proxy.host}
                    onChange={(e) => setProxy({ ...proxy, host: e.target.value })}
                    placeholder="Host / IP"
                    aria-label="代理主机"
                    className="veil-input sm:col-span-2"
                  />

                  <input
                    type="number"
                    value={proxy.port || ""}
                    onChange={(e) =>
                      setProxy({ ...proxy, port: Number(e.target.value) || 0 })
                    }
                    placeholder="Port"
                    aria-label="代理端口"
                    className="veil-input"
                  />
                </div>

                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                  <input
                    type="text"
                    value={proxy.username ?? ""}
                    onChange={(e) =>
                      setProxy({ ...proxy, username: e.target.value || null })
                    }
                    placeholder="用户名（可选）"
                    aria-label="代理用户名"
                    className="veil-input"
                  />
                  <input
                    type="password"
                    value={proxy.password ?? ""}
                    onChange={(e) =>
                      setProxy({ ...proxy, password: e.target.value || null })
                    }
                    placeholder="密码（可选）"
                    aria-label="代理密码"
                    className="veil-input"
                  />
                </div>
              </div>
            )}

            {proxy.protocol !== "direct" && (
              <label className="inline-flex items-center gap-2 text-[11px] text-[#8a8f98] cursor-pointer select-none">
                <input
                  type="checkbox"
                  checked={proxy.sync_geo}
                  onChange={(e) =>
                    setProxy({ ...proxy, sync_geo: e.target.checked })
                  }
                  className="accent-[#5e6ad2] rounded"
                />
                <span>启动时自动按出口 IP 覆盖时区与语言（默认以当前配置为准）</span>
              </label>
            )}

            {probeMsg && (
              <div className="font-mono-code text-[11px] text-[#27a644]">
                {probeMsg}
              </div>
            )}
          </div>

          {/* 确定性指纹 */}
          {fp && (
            <div
              className="p-4 rounded-xl border flex flex-col gap-3"
              style={{
                backgroundColor: "var(--surface-2)",
                borderColor: "var(--hairline)",
              }}
            >
              <div className="flex items-center justify-between">
                <span className="text-[13px] font-medium text-[#f7f8f8]">
                  确定性指纹
                </span>
                <button
                  type="button"
                  onClick={() => void regenerateFp(fp.os)}
                  className="veil-btn-secondary inline-flex items-center gap-1.5 text-[12px]"
                >
                  <Dices className="w-3.5 h-3.5" />
                  <span>随机重生成</span>
                </button>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                  <span>操作系统</span>
                  <select
                    value={fp.os}
                    onChange={(e) =>
                      void regenerateFp(e.target.value as OsType, fp.seed)
                    }
                    className="veil-input"
                  >
                    <option value="windows">Windows</option>
                    <option value="mac_os">macOS</option>
                    <option value="linux">Linux</option>
                  </select>
                </label>

                <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                  <span>Seed</span>
                  <input
                    type="number"
                    value={fp.seed}
                    onChange={(e) => {
                      const s = Number(e.target.value) || 1;
                      void regenerateFp(fp.os, s);
                    }}
                    className="veil-input font-mono-code"
                  />
                </label>

                <div className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                  <span>时区</span>
                  <TimezoneCombobox
                    value={fp.timezone}
                    onChange={(tz) => setFp({ ...fp, timezone: tz })}
                  />
                </div>
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2.5">
                <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                  <span>WebRTC 策略</span>
                  <select
                    value={fp.webrtc_mode}
                    onChange={(e) =>
                      setFp({ ...fp, webrtc_mode: e.target.value as WebRtcMode })
                    }
                    className="veil-input"
                  >
                    <option value="disabled">禁用防泄露</option>
                    <option value="altered">仅公开接口</option>
                    <option value="real">原生</option>
                  </select>
                </label>

                <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                  <span>伪装模式</span>
                  <select
                    value={fp.stealth_mode ?? "native"}
                    onChange={(e) =>
                      setFp({ ...fp, stealth_mode: e.target.value as StealthMode })
                    }
                    className="veil-input"
                  >
                    <option value="native">原生防篡改（推荐）</option>
                    <option value="spoofed">深度硬件伪装</option>
                  </select>
                </label>
              </div>

              {(fp.stealth_mode ?? "native") === "spoofed" && (
                <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
                  <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                    <span>Canvas 噪声</span>
                    <select
                      value={fp.canvas_mode}
                      onChange={(e) =>
                        setFp({ ...fp, canvas_mode: e.target.value as NoiseMode })
                      }
                      className="veil-input"
                    >
                      <option value="noise">确定性微扰</option>
                      <option value="off">关闭</option>
                    </select>
                  </label>

                  <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                    <span>Audio 噪声</span>
                    <select
                      value={fp.audio_mode}
                      onChange={(e) =>
                        setFp({ ...fp, audio_mode: e.target.value as NoiseMode })
                      }
                      className="veil-input"
                    >
                      <option value="noise">确定性微扰</option>
                      <option value="off">关闭</option>
                    </select>
                  </label>

                  <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                    <span>ClientRects 噪声</span>
                    <select
                      value={fp.client_rects_mode}
                      onChange={(e) =>
                        setFp({ ...fp, client_rects_mode: e.target.value as NoiseMode })
                      }
                      className="veil-input"
                    >
                      <option value="noise">确定性微扰</option>
                      <option value="off">关闭</option>
                    </select>
                  </label>
                </div>
              )}

              <div
                className="p-2.5 rounded-lg border font-mono-code text-[11px] text-[#8a8f98] flex flex-col gap-1"
                style={{
                  backgroundColor: "var(--surface-1)",
                  borderColor: "var(--hairline)",
                }}
              >
                <div className="truncate text-[#d0d6e0]">UA: {fp.user_agent}</div>
                <div className="truncate">
                  GPU: {fp.webgl_vendor} · {fp.webgl_renderer}
                </div>
                <div>
                  Screen: {fp.screen_width}×{fp.screen_height} @{fp.device_scale_factor}x · CPU{" "}
                  {fp.hardware_concurrency} · RAM {fp.device_memory}GB · Lang{" "}
                  {fp.languages.join(",")}
                </div>
              </div>
            </div>
          )}
        </div>

        <div
          className="flex items-center justify-between gap-2.5 px-5 py-3.5 border-t"
          style={{ borderColor: "var(--hairline)" }}
        >
          <span className="hidden sm:inline-flex items-center gap-1 text-[11px] text-[#62666d]">
            <kbd className="veil-kbd">Ctrl Enter</kbd> 快速保存
          </span>
          <div className="flex items-center gap-2.5 ml-auto">
            <button
              type="button"
              onClick={() => dialogRef.current?.close()}
              className="veil-btn-secondary"
            >
              取消
            </button>
            {!editing && onSaveCreateAndStart && (
              <button
                type="button"
                disabled={saving || !fp}
                onClick={() => void submitProfile(true)}
                className="veil-btn-secondary inline-flex items-center gap-1.5"
              >
                <Play className="w-3.5 h-3.5 fill-current text-[#828fff]" />
                <span>创建并启动</span>
              </button>
            )}
            <button type="submit" disabled={saving || !fp} className="veil-btn-primary">
              {saving ? "保存中..." : editing ? "保存更改" : "创建环境"}
            </button>
          </div>
        </div>
      </form>
    </dialog>
  );
});
