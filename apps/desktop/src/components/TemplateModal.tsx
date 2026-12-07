import { ScanSearch, X } from "lucide-react";
import { memo, useEffect, useRef, useState } from "react";
import { api } from "../lib/api";
import type {
  CreateTemplateRequest,
  DetectedProxy,
  KernelEntry,
  NoiseMode,
  OsType,
  ProfileTemplate,
  ProxyConfig,
  ProxyProtocol,
  UpdateTemplateRequest,
  WebRtcMode,
} from "../types";
import { StartUrlCombobox } from "./StartUrlCombobox";
import { TimezoneCombobox } from "./TimezoneCombobox";

interface TemplateModalProps {
  open: boolean;
  editing: ProfileTemplate | null;
  prefill?: CreateTemplateRequest | null;
  kernels: KernelEntry[];
  onClose: () => void;
  onCreate: (req: CreateTemplateRequest) => Promise<void>;
  onUpdate: (id: string, patch: UpdateTemplateRequest) => Promise<void>;
}

const DEFAULT_PROXY: ProxyConfig = {
  protocol: "direct",
  host: "",
  port: 0,
  username: null,
  password: null,
  sync_geo: false,
};

export const TemplateModal = memo(function TemplateModal({
  open,
  editing,
  prefill,
  kernels,
  onClose,
  onCreate,
  onUpdate,
}: TemplateModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);

  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [groupName, setGroupName] = useState("Default");
  const [os, setOs] = useState<OsType>("windows");
  const [timezone, setTimezone] = useState("America/New_York");
  const [languagesText, setLanguagesText] = useState("en-US,en");
  const [webrtcMode, setWebrtcMode] = useState<WebRtcMode>("disabled");
  const [canvasMode, setCanvasMode] = useState<NoiseMode>("noise");
  const [audioMode, setAudioMode] = useState<NoiseMode>("noise");
  const [kernelId, setKernelId] = useState("");
  const [startUrl, setStartUrl] = useState("");
  const [proxy, setProxy] = useState<ProxyConfig>(DEFAULT_PROXY);
  const [detectedList, setDetectedList] = useState<DetectedProxy[]>([]);
  const [detecting, setDetecting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [errMsg, setErrMsg] = useState<string | null>(null);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (open) {
      setErrMsg(null);
      setDetectedList([]);
      const src = editing ?? prefill;
      if (src) {
        setName(src.name);
        setDescription(src.description);
        setGroupName(src.group_name);
        setOs(src.os);
        setTimezone(src.timezone);
        setLanguagesText(src.languages.join(","));
        setWebrtcMode(src.webrtc_mode);
        setCanvasMode(src.canvas_mode);
        setAudioMode(src.audio_mode);
        setKernelId(src.kernel_id ?? "");
        setStartUrl(src.start_url ?? "");
        setProxy({ ...src.proxy });
      } else {
        setName("");
        setDescription("");
        setGroupName("Default");
        setOs("windows");
        setTimezone("America/New_York");
        setLanguagesText("en-US,en");
        setWebrtcMode("disabled");
        setCanvasMode("noise");
        setAudioMode("noise");
        setKernelId("");
        setStartUrl("");
        setProxy({ ...DEFAULT_PROXY });
      }
      if (!dialog.open) dialog.showModal();
    } else if (dialog.open) {
      dialog.close();
    }
  }, [open, editing, prefill]);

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

  const handleClose = () => {
    if (dialogRef.current) dialogRef.current.returnValue = "";
    onClose();
  };

  const handleDetectLocal = async () => {
    setDetecting(true);
    try {
      const list = await api.detectLocalProxies();
      setDetectedList(list);
      if (list.length > 0) setProxy({ ...list[0].proxy });
    } catch (e) {
      setErrMsg(e instanceof Error ? e.message : String(e));
    } finally {
      setDetecting(false);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) {
      setErrMsg("请输入模板名称");
      return;
    }
    const languages = languagesText
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);

    setSaving(true);
    setErrMsg(null);
    try {
      const payload: CreateTemplateRequest = {
        name: name.trim(),
        description: description.trim(),
        group_name: groupName.trim() || "Default",
        os,
        timezone,
        languages: languages.length > 0 ? languages : ["en-US", "en"],
        webrtc_mode: webrtcMode,
        canvas_mode: canvasMode,
        audio_mode: audioMode,
        client_rects_mode: "noise",
        proxy,
        kernel_id: kernelId || null,
        start_url: startUrl.trim() || null,
      };
      if (editing) {
        await onUpdate(editing.id, payload);
      } else {
        await onCreate(payload);
      }
      onClose();
    } catch (err) {
      setErrMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <dialog
      ref={dialogRef}
      {...({ closedby: "any" } as Record<string, unknown>)}
      aria-labelledby="template-modal-title"
      onClose={handleClose}
    >
      <form onSubmit={handleSubmit} className="flex flex-col max-h-[calc(100dvh-32px)]">
        <div
          className="flex items-center justify-between px-5 py-4 border-b"
          style={{ borderColor: "var(--hairline)" }}
        >
          <h1 id="template-modal-title" className="text-base font-semibold text-[#f7f8f8]">
            {editing ? "编辑环境模板" : "新建环境模板"}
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

        <div className="p-5 overflow-y-auto flex flex-col gap-4">
          {errMsg && (
            <div className="px-3 py-2 rounded-lg text-[12px] bg-[#e5484d]/15 border border-[#e5484d]/40 text-[#ffb3b5]">
              {errMsg}
            </div>
          )}

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <label className="flex flex-col gap-1.5 text-[12px] text-[#8a8f98]">
              <span>模板名称</span>
              <input
                type="text"
                autoFocus
                required
                value={name}
                onChange={(e) => setName(e.target.value)}
                placeholder="例如：美区 Shopify 店群"
                className="veil-input"
              />
            </label>

            <label className="flex flex-col gap-1.5 text-[12px] text-[#8a8f98]">
              <span>默认分组</span>
              <input
                type="text"
                value={groupName}
                onChange={(e) => setGroupName(e.target.value)}
                className="veil-input"
              />
            </label>

            <label className="flex flex-col gap-1.5 text-[12px] text-[#8a8f98] sm:col-span-2">
              <span>备注说明</span>
              <input
                type="text"
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="简述用途（可选）"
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
              <span>默认起始页</span>
              <StartUrlCombobox value={startUrl} onChange={setStartUrl} />
            </div>
          </div>

          <div
            className="p-4 rounded-xl border flex flex-col gap-3"
            style={{
              backgroundColor: "var(--surface-2)",
              borderColor: "var(--hairline)",
            }}
          >
            <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
              <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                <span>操作系统</span>
                <select
                  value={os}
                  onChange={(e) => setOs(e.target.value as OsType)}
                  className="veil-input"
                >
                  <option value="windows">Windows</option>
                  <option value="mac_os">macOS</option>
                  <option value="linux">Linux</option>
                </select>
              </label>

              <div className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                <span>时区</span>
                <TimezoneCombobox value={timezone} onChange={setTimezone} />
              </div>

              <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                <span>语言列表</span>
                <input
                  type="text"
                  value={languagesText}
                  onChange={(e) => setLanguagesText(e.target.value)}
                  placeholder="en-US,en"
                  className="veil-input font-mono-code"
                />
              </label>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-3 gap-2.5">
              <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                <span>WebRTC 策略</span>
                <select
                  value={webrtcMode}
                  onChange={(e) => setWebrtcMode(e.target.value as WebRtcMode)}
                  className="veil-input"
                >
                  <option value="disabled">禁用防泄露</option>
                  <option value="altered">仅公开接口</option>
                  <option value="real">原生</option>
                </select>
              </label>

              <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                <span>Canvas 噪声</span>
                <select
                  value={canvasMode}
                  onChange={(e) => setCanvasMode(e.target.value as NoiseMode)}
                  className="veil-input"
                >
                  <option value="noise">确定性微扰</option>
                  <option value="off">关闭</option>
                </select>
              </label>

              <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
                <span>Audio 噪声</span>
                <select
                  value={audioMode}
                  onChange={(e) => setAudioMode(e.target.value as NoiseMode)}
                  className="veil-input"
                >
                  <option value="noise">确定性微扰</option>
                  <option value="off">关闭</option>
                </select>
              </label>
            </div>
          </div>

          <div
            className="p-4 rounded-xl border flex flex-col gap-2.5"
            style={{
              backgroundColor: "var(--surface-2)",
              borderColor: "var(--hairline)",
            }}
          >
            <div className="flex items-center justify-between">
              <span className="text-[12px] font-medium text-[#f7f8f8]">默认代理</span>
              <button
                type="button"
                disabled={detecting}
                onClick={() => void handleDetectLocal()}
                className="veil-btn-secondary inline-flex items-center gap-1.5 text-[12px]"
              >
                <ScanSearch className="w-3.5 h-3.5" />
                <span>{detecting ? "扫描中..." : "填充本机代理"}</span>
              </button>
            </div>

            {detectedList.length > 1 && (
              <select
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
                    key={`${d.source}-${i}`}
                    value={`${d.proxy.protocol}|${d.proxy.host}|${d.proxy.port}`}
                  >
                    {d.label}
                  </option>
                ))}
              </select>
            )}

            <div className="grid grid-cols-1 sm:grid-cols-4 gap-2">
              <select
                value={proxy.protocol}
                onChange={(e) =>
                  setProxy({ ...proxy, protocol: e.target.value as ProxyProtocol })
                }
                className="veil-input"
              >
                <option value="direct">直连 (Direct)</option>
                <option value="http">HTTP</option>
                <option value="https">HTTPS</option>
                <option value="socks5">SOCKS5</option>
              </select>

              <input
                type="text"
                disabled={proxy.protocol === "direct"}
                value={proxy.host}
                onChange={(e) => setProxy({ ...proxy, host: e.target.value })}
                placeholder="Host / IP"
                className="veil-input sm:col-span-2 disabled:opacity-40"
              />

              <input
                type="number"
                disabled={proxy.protocol === "direct"}
                value={proxy.port || ""}
                onChange={(e) =>
                  setProxy({ ...proxy, port: Number(e.target.value) || 0 })
                }
                placeholder="Port"
                className="veil-input disabled:opacity-40"
              />
            </div>

            {proxy.protocol !== "direct" && (
              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                <input
                  type="text"
                  value={proxy.username ?? ""}
                  onChange={(e) =>
                    setProxy({ ...proxy, username: e.target.value || null })
                  }
                  placeholder="用户名（可选）"
                  className="veil-input"
                />
                <input
                  type="password"
                  value={proxy.password ?? ""}
                  onChange={(e) =>
                    setProxy({ ...proxy, password: e.target.value || null })
                  }
                  placeholder="密码（可选）"
                  className="veil-input"
                />
              </div>
            )}
          </div>
        </div>

        <div
          className="flex items-center justify-end gap-2.5 px-5 py-3.5 border-t"
          style={{ borderColor: "var(--hairline)" }}
        >
          <button
            type="button"
            onClick={() => dialogRef.current?.close()}
            className="veil-btn-secondary"
          >
            取消
          </button>
          <button type="submit" disabled={saving} className="veil-btn-primary">
            {saving ? "保存中..." : editing ? "保存模板" : "创建模板"}
          </button>
        </div>
      </form>
    </dialog>
  );
});
