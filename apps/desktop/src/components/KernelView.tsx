import { Download, Loader2, Plus, RefreshCw, Star, Trash2 } from "lucide-react";
import { memo, useEffect, useState } from "react";
import { api } from "../lib/api";
import type {
  AddKernelRequest,
  KernelDownloadStatus,
  KernelEntry,
  KernelKind,
} from "../types";

interface KernelViewProps {
  kernels: KernelEntry[];
  onRescan: () => Promise<void>;
  onAddKernel: (req: AddKernelRequest) => Promise<void>;
  onSetDefault: (id: string) => Promise<void>;
  onDelete: (id: string) => Promise<void>;
  onReloadKernels: () => Promise<void>;
}

function formatMb(bytes: number): string {
  return (bytes / (1024 * 1024)).toFixed(1);
}

export const KernelView = memo(function KernelView({
  kernels,
  onRescan,
  onAddKernel,
  onSetDefault,
  onDelete,
  onReloadKernels,
}: KernelViewProps) {
  const [name, setName] = useState("");
  const [execPath, setExecPath] = useState("");
  const [kind, setKind] = useState<KernelKind>("chromium_for_testing");
  const [scanning, setScanning] = useState(false);
  const [dlStatus, setDlStatus] = useState<KernelDownloadStatus | null>(null);
  const [error, setError] = useState<string | null>(null);

  const isDownloading =
    dlStatus?.state === "fetching_meta" ||
    dlStatus?.state === "downloading" ||
    dlStatus?.state === "extracting";

  useEffect(() => {
    void api.getCftDownloadStatus().then((st) => {
      if (st.state !== "idle") setDlStatus(st);
    });
  }, []);

  useEffect(() => {
    if (!isDownloading) return;
    const timer = setInterval(() => {
      void api.getCftDownloadStatus().then(async (st) => {
        setDlStatus(st);
        if (st.state === "done") {
          await onReloadKernels();
        } else if (st.state === "error") {
          setError(st.message);
        }
      });
    }, 600);
    return () => clearInterval(timer);
  }, [isDownloading, onReloadKernels]);

  const handleStartDownload = async () => {
    setError(null);
    try {
      const st = await api.startCftDownload();
      setDlStatus(st);
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    }
  };

  const handleRescan = async () => {
    setScanning(true);
    setError(null);
    try {
      await onRescan();
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
    } finally {
      setScanning(false);
    }
  };

  const handleAdd = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!execPath.trim()) return;
    setError(null);
    try {
      await onAddKernel({
        name: name.trim() || "Custom Chromium",
        executable_path: execPath.trim(),
        version: "",
        kind,
        is_default: kernels.length === 0,
      });
      setName("");
      setExecPath("");
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    }
  };

  return (
    <section className="flex flex-col gap-4 h-full overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <h1 className="text-base font-semibold text-[#f7f8f8] tracking-tight">
          Chromium 内核管理
        </h1>

        <div className="flex items-center gap-2">
          <button
            type="button"
            disabled={scanning}
            onClick={handleRescan}
            className="veil-btn-secondary inline-flex items-center gap-1.5"
          >
            <RefreshCw className={`w-3.5 h-3.5 ${scanning ? "animate-spin" : ""}`} />
            <span>重新扫描</span>
          </button>

          <button
            type="button"
            disabled={isDownloading}
            onClick={() => void handleStartDownload()}
            className="veil-btn-primary inline-flex items-center gap-1.5 disabled:opacity-50"
          >
            {isDownloading ? (
              <Loader2 className="w-3.5 h-3.5 animate-spin" />
            ) : (
              <Download className="w-3.5 h-3.5" />
            )}
            <span>
              {isDownloading ? "正在拉取 Stable..." : "下载 Chrome for Testing"}
            </span>
          </button>
        </div>
      </div>

      {dlStatus && dlStatus.state !== "idle" && dlStatus.state !== "error" && (
        <div
          className="p-3.5 rounded-xl border flex flex-col gap-2"
          style={{
            backgroundColor: "var(--surface-1)",
            borderColor:
              dlStatus.state === "done"
                ? "rgba(39, 166, 68, 0.45)"
                : "var(--hairline)",
          }}
        >
          <div className="flex items-center justify-between text-[12px]">
            <span className="text-[#f7f8f8] font-medium">{dlStatus.message}</span>
            <span className="font-mono-code text-[#8a8f98]">
              {dlStatus.source ? `${dlStatus.source} · ` : ""}
              {dlStatus.total_bytes
                ? `${formatMb(dlStatus.downloaded_bytes)} / ${formatMb(dlStatus.total_bytes)} MB (${dlStatus.percent.toFixed(0)}%)`
                : `${dlStatus.percent.toFixed(0)}%`}
            </span>
          </div>

          <div className="h-1.5 w-full rounded-full overflow-hidden bg-[#18191a]">
            <div
              className="h-full transition-[width,background-color] duration-200"
              style={{
                width: `${Math.max(4, dlStatus.percent)}%`,
                backgroundColor:
                  dlStatus.state === "done" ? "var(--success)" : "var(--primary)",
              }}
            />
          </div>

          {dlStatus.state === "done" && dlStatus.kernel_id && (
            <div className="flex items-center justify-end">
              <button
                type="button"
                onClick={() => void onSetDefault(dlStatus.kernel_id!)}
                className="veil-btn-secondary text-[12px] py-1 px-2.5 inline-flex items-center gap-1"
              >
                <Star className="w-3 h-3 text-[#828fff]" />
                <span>设为默认内核</span>
              </button>
            </div>
          )}
        </div>
      )}

      {error && (
        <div className="px-3 py-2 rounded-lg text-[12px] bg-[#e5484d]/15 border border-[#e5484d]/40 text-[#ffb3b5]">
          {error}
        </div>
      )}

      <form
        onSubmit={handleAdd}
        className="p-4 rounded-xl border grid grid-cols-1 md:grid-cols-4 gap-2.5 items-end"
        style={{
          backgroundColor: "var(--surface-1)",
          borderColor: "var(--hairline)",
        }}
      >
        <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
          <span>内核名称</span>
          <input
            type="text"
            value={name}
            onChange={(e) => setName(e.target.value)}
            placeholder="Chrome for Testing / Veil Core"
            className="veil-input"
          />
        </label>

        <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
          <span>可执行文件路径</span>
          <input
            type="text"
            required
            value={execPath}
            onChange={(e) => setExecPath(e.target.value)}
            placeholder="C:\...\chrome.exe"
            className="veil-input font-mono-code"
          />
        </label>

        <label className="flex flex-col gap-1 text-[11px] text-[#8a8f98]">
          <span>内核类型</span>
          <select
            value={kind}
            onChange={(e) => setKind(e.target.value as KernelKind)}
            className="veil-input"
          >
            <option value="standard_chrome">Standard Chrome</option>
            <option value="chromium_for_testing">Chromium / CfT / Ungoogled</option>
            <option value="patched_chromium">Patched Chromium (C++)</option>
          </select>
        </label>

        <button
          type="submit"
          className="veil-btn-primary inline-flex items-center justify-center gap-1.5"
        >
          <Plus className="w-4 h-4" />
          <span>导入内核</span>
        </button>
      </form>

      <div
        tabIndex={0}
        role="region"
        aria-labelledby="kernels-table-caption"
        className="table-wrapper flex-1"
      >
        <table className="veil-table">
          <caption id="kernels-table-caption" className="sr-only">
            已注册 Chromium 内核列表
          </caption>
          <thead>
            <tr>
              <th>名称</th>
              <th>类型</th>
              <th>版本</th>
              <th>路径</th>
              <th className="text-right">操作</th>
            </tr>
          </thead>
          <tbody>
            {kernels.map((k) => (
              <tr key={k.id}>
                <th scope="row">
                  <div className="flex items-center gap-2">
                    <span>{k.name}</span>
                    {k.is_default && (
                      <span
                        className="px-2 py-0.5 rounded-full text-[11px]"
                        style={{
                          backgroundColor: "rgba(94, 106, 210, 0.18)",
                          color: "#828fff",
                        }}
                      >
                        默认
                      </span>
                    )}
                  </div>
                </th>
                <td data-label="类型" className="font-mono-code text-[12px] text-[#d0d6e0]">
                  {k.kind}
                </td>
                <td data-label="版本" className="font-mono-code text-[12px] text-[#8a8f98]">
                  {k.version}
                </td>
                <td
                  data-label="路径"
                  className="font-mono-code text-[12px] text-[#8a8f98] truncate max-w-[340px]"
                  title={k.executable_path}
                >
                  {k.executable_path}
                </td>
                <td data-label="操作" className="text-right">
                  <div className="inline-flex items-center gap-1.5">
                    {!k.is_default && (
                      <button
                        type="button"
                        onClick={() => void onSetDefault(k.id)}
                        className="veil-btn-secondary p-1.5"
                        aria-label={`设为默认 ${k.name}`}
                      >
                        <Star className="w-3.5 h-3.5" />
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => void onDelete(k.id)}
                      className="veil-btn-secondary p-1.5 hover:text-[#e5484d]"
                      aria-label={`删除 ${k.name}`}
                    >
                      <Trash2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </section>
  );
});
