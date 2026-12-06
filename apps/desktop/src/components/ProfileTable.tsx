import {
  BookmarkPlus,
  Check,
  Copy,
  CopyPlus,
  Layers,
  Pencil,
  Play,
  Plus,
  Search,
  Sparkles,
  Square,
  Trash2,
  Zap,
} from "lucide-react";
import { useMemo, useState } from "react";
import type { ProfileTemplate, ProfileWithStatus } from "../types";

interface ProfileTableProps {
  profiles: ProfileWithStatus[];
  templates: ProfileTemplate[];
  busyIds: Record<string, boolean>;
  onCreateClick: () => void;
  onEditClick: (profile: ProfileWithStatus) => void;
  onDeleteClick: (id: string) => void;
  onStartClick: (id: string) => void;
  onStopClick: (id: string) => void;
  onCloneClick: (id: string) => void;
  onSaveAsTemplateClick: (profile: ProfileWithStatus) => void;
  onQuickCreateFromTemplate: (tpl: ProfileTemplate) => void;
  onApplyTemplateToNew: (tpl: ProfileTemplate) => void;
  onCopyCdp: (ws: string) => void;
}

type StatusFilter = "all" | "running" | "stopped";

export function ProfileTable({
  profiles,
  templates,
  busyIds,
  onCreateClick,
  onEditClick,
  onDeleteClick,
  onStartClick,
  onStopClick,
  onCloneClick,
  onSaveAsTemplateClick,
  onQuickCreateFromTemplate,
  onApplyTemplateToNew,
  onCopyCdp,
}: ProfileTableProps) {
  const [search, setSearch] = useState("");
  const [groupFilter, setGroupFilter] = useState("ALL");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [copiedId, setCopiedId] = useState<string | null>(null);

  const groups = useMemo(() => {
    const set = new Set(profiles.map((p) => p.group_name));
    return ["ALL", ...Array.from(set)];
  }, [profiles]);

  const runningCount = useMemo(
    () => profiles.filter((p) => p.runtime.running).length,
    [profiles]
  );

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return profiles.filter((p) => {
      if (statusFilter === "running" && !p.runtime.running) return false;
      if (statusFilter === "stopped" && p.runtime.running) return false;
      if (groupFilter !== "ALL" && p.group_name !== groupFilter) return false;
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        p.group_name.toLowerCase().includes(q) ||
        p.proxy.host.toLowerCase().includes(q) ||
        p.fingerprint.timezone.toLowerCase().includes(q)
      );
    });
  }, [profiles, search, groupFilter, statusFilter]);

  const copyWs = (id: string, ws: string) => {
    onCopyCdp(ws);
    setCopiedId(id);
    setTimeout(() => setCopiedId(null), 1500);
  };

  const featuredTemplates = useMemo(() => templates.slice(0, 4), [templates]);

  return (
    <section className="flex flex-col gap-4 h-full overflow-hidden">
      {/* 页头 + 状态筛选胶囊 */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex flex-wrap items-center gap-3">
          <h1 className="text-base font-semibold text-[#f7f8f8] tracking-tight">
            环境列表
          </h1>

          <div className="flex items-center gap-1 p-1 rounded-full bg-[#0f1011] border border-[#23252a]">
            {(
              [
                { id: "all", label: `全部 ${profiles.length}` },
                { id: "running", label: `运行中 ${runningCount}` },
                {
                  id: "stopped",
                  label: `已停止 ${profiles.length - runningCount}`,
                },
              ] as const
            ).map(({ id, label }) => {
              const active = statusFilter === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => setStatusFilter(id)}
                  className="veil-pill"
                  style={{
                    backgroundColor: active ? "var(--surface-3)" : "transparent",
                    color: active ? "var(--ink)" : "var(--ink-subtle)",
                  }}
                >
                  {label}
                </button>
              );
            })}
          </div>
        </div>

        <button
          type="button"
          onClick={onCreateClick}
          className="veil-btn-primary inline-flex items-center gap-1.5"
        >
          <Plus className="w-4 h-4" />
          <span>新建环境</span>
        </button>
      </div>

      {/* 工具栏：搜索框 + 分组筛选 */}
      {profiles.length > 0 && (
        <div className="flex flex-wrap items-center gap-2.5">
          <div className="relative flex-1 min-w-[220px] max-w-sm">
            <Search className="w-3.5 h-3.5 text-[#62666d] absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
            <input
              type="search"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="搜索环境名称、分组、代理或时区..."
              aria-label="搜索环境"
              className="veil-input pl-9"
            />
          </div>

          <select
            value={groupFilter}
            onChange={(e) => setGroupFilter(e.target.value)}
            aria-label="分组筛选"
            className="veil-input w-40 shrink-0"
          >
            {groups.map((g) => (
              <option key={g} value={g}>
                {g === "ALL" ? "全部分组" : g}
              </option>
            ))}
          </select>
        </div>
      )}

      {/* 首次空状态：模板快速启动面板 */}
      {profiles.length === 0 ? (
        <div
          className="flex-1 overflow-y-auto rounded-xl border p-6 flex flex-col items-center justify-center"
          style={{
            backgroundColor: "var(--surface-1)",
            borderColor: "var(--hairline)",
          }}
        >
          <div className="w-full max-w-3xl flex flex-col gap-6">
            <div className="flex flex-col items-center text-center gap-2">
              <div className="w-10 h-10 rounded-xl bg-[#5e6ad2]/15 border border-[#5e6ad2]/35 flex items-center justify-center text-[#828fff]">
                <Layers className="w-5 h-5" />
              </div>
              <h2 className="text-[15px] font-semibold text-[#f7f8f8]">
                还没有浏览器环境
              </h2>
              <p className="text-[12px] text-[#8a8f98]">
                从场景模板一键生成隔离环境，或新建自定义配置
              </p>
            </div>

            <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
              {featuredTemplates.map((tpl) => (
                <div
                  key={tpl.id}
                  className="p-3.5 rounded-xl border flex flex-col justify-between gap-3 transition-colors hover:border-[#34343a]"
                  style={{
                    backgroundColor: "var(--surface-2)",
                    borderColor: "var(--hairline)",
                  }}
                >
                  <div>
                    <div className="flex items-center justify-between gap-2">
                      <span className="text-[13px] font-medium text-[#f7f8f8] truncate">
                        {tpl.name}
                      </span>
                      <span className="font-mono-code text-[10px] px-1.5 py-0.5 rounded bg-[#18191a] text-[#8a8f98] border border-[#23252a] shrink-0">
                        {tpl.os.toUpperCase()}
                      </span>
                    </div>
                    <div className="font-mono-code text-[11px] text-[#8a8f98] mt-1 truncate">
                      {tpl.timezone} · {tpl.start_url ?? "about:blank"}
                    </div>
                  </div>

                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => onQuickCreateFromTemplate(tpl)}
                      className="veil-btn-primary flex-1 inline-flex items-center justify-center gap-1 py-1.5 text-[12px]"
                    >
                      <Zap className="w-3.5 h-3.5" />
                      <span>一键创建</span>
                    </button>
                    <button
                      type="button"
                      onClick={() => onApplyTemplateToNew(tpl)}
                      className="veil-btn-secondary inline-flex items-center justify-center gap-1 py-1.5 text-[12px]"
                    >
                      <Sparkles className="w-3.5 h-3.5" />
                      <span>微调</span>
                    </button>
                  </div>
                </div>
              ))}
            </div>

            <div className="flex justify-center">
              <button
                type="button"
                onClick={onCreateClick}
                className="veil-btn-secondary inline-flex items-center gap-1.5"
              >
                <Plus className="w-3.5 h-3.5" />
                <span>空白自定义新建</span>
              </button>
            </div>
          </div>
        </div>
      ) : (
        <div
          tabIndex={0}
          role="region"
          aria-labelledby="profiles-table-caption"
          className="table-wrapper flex-1"
        >
          <table className="veil-table">
            <caption id="profiles-table-caption" className="sr-only">
              浏览器指纹环境列表
            </caption>
            <thead>
              <tr>
                <th>环境名称</th>
                <th>分组</th>
                <th>指纹配置</th>
                <th>代理通道</th>
                <th>运行 / CDP</th>
                <th className="text-right">操作</th>
              </tr>
            </thead>
            <tbody>
              {filtered.length === 0 ? (
                <tr>
                  <td colSpan={6} className="text-center py-12 text-[#8a8f98]">
                    <div className="flex flex-col items-center gap-2.5">
                      <span>当前筛选条件下无匹配环境</span>
                      <button
                        type="button"
                        onClick={() => {
                          setSearch("");
                          setGroupFilter("ALL");
                          setStatusFilter("all");
                        }}
                        className="veil-btn-secondary text-[12px]"
                      >
                        重置筛选
                      </button>
                    </div>
                  </td>
                </tr>
              ) : (
                filtered.map((item) => {
                  const isRunning = item.runtime.running;
                  const isBusy = !!busyIds[item.id];
                  const proxyLabel =
                    item.proxy.protocol === "direct"
                      ? "直连 (Direct)"
                      : `${item.proxy.protocol.toUpperCase()} ${item.proxy.host}:${item.proxy.port}`;

                  return (
                    <tr key={item.id}>
                      <th scope="row">
                        <div className="flex items-center gap-2.5">
                          <span
                            className="w-2 h-2 rounded-full shrink-0"
                            style={{
                              backgroundColor: isRunning
                                ? "var(--success)"
                                : "var(--ink-tertiary)",
                            }}
                            title={isRunning ? "运行中" : "已停止"}
                          />
                          <div className="min-w-0">
                            <div className="text-[#f7f8f8] font-medium truncate">
                              {item.name}
                            </div>
                            <div className="font-mono-code text-[11px] text-[#62666d]">
                              #{item.fingerprint.seed}
                            </div>
                          </div>
                        </div>
                      </th>

                      <td data-label="分组">
                        <span
                          className="inline-flex items-center px-2 py-0.5 rounded-full text-[11px]"
                          style={{
                            backgroundColor: "var(--surface-3)",
                            color: "var(--ink-muted)",
                          }}
                        >
                          {item.group_name}
                        </span>
                      </td>

                      <td data-label="指纹配置">
                        <div className="text-[#d0d6e0] text-[12px]">
                          {item.fingerprint.os.toUpperCase()} ·{" "}
                          {item.fingerprint.screen_width}×
                          {item.fingerprint.screen_height} ·{" "}
                          {item.fingerprint.hardware_concurrency}C/
                          {item.fingerprint.device_memory}G
                        </div>
                        <div className="text-[#8a8f98] text-[11px] truncate max-w-[240px]">
                          {item.fingerprint.timezone} ·{" "}
                          {item.fingerprint.languages[0] ?? "en-US"}
                        </div>
                      </td>

                      <td data-label="代理通道">
                        <div className="font-mono-code text-[12px] text-[#d0d6e0]">
                          {proxyLabel}
                        </div>
                        {item.runtime.local_proxy_port && (
                          <div className="font-mono-code text-[11px] text-[#8a8f98]">
                            GW 127.0.0.1:{item.runtime.local_proxy_port}
                          </div>
                        )}
                      </td>

                      <td data-label="运行 / CDP">
                        {isRunning ? (
                          <div className="flex items-center gap-1.5">
                            <span className="text-[12px] text-[#27a644] font-medium">
                              PID {item.runtime.pid ?? "-"}
                            </span>
                            {item.runtime.ws_endpoint && (
                              <button
                                type="button"
                                onClick={() =>
                                  copyWs(item.id, item.runtime.ws_endpoint!)
                                }
                                className="veil-btn-secondary py-1 px-2 text-[11px] inline-flex items-center gap-1"
                                title={item.runtime.ws_endpoint}
                              >
                                {copiedId === item.id ? (
                                  <Check className="w-3 h-3 text-[#27a644]" />
                                ) : (
                                  <Copy className="w-3 h-3" />
                                )}
                                <span>CDP</span>
                              </button>
                            )}
                          </div>
                        ) : (
                          <span className="text-[12px] text-[#62666d]">未启动</span>
                        )}
                      </td>

                      <td data-label="操作" className="text-right">
                        <div className="inline-flex items-center gap-1.5 justify-end">
                          {isRunning ? (
                            <button
                              type="button"
                              disabled={isBusy}
                              onClick={() => onStopClick(item.id)}
                              className="veil-btn-secondary inline-flex items-center gap-1 py-1.5 px-2.5 text-[#e5484d] disabled:opacity-50"
                            >
                              <Square className="w-3.5 h-3.5 fill-current" />
                              <span>停止</span>
                            </button>
                          ) : (
                            <button
                              type="button"
                              disabled={isBusy}
                              onClick={() => onStartClick(item.id)}
                              className="veil-btn-primary inline-flex items-center gap-1 py-1.5 px-2.5 disabled:opacity-50"
                            >
                              <Play className="w-3.5 h-3.5 fill-current" />
                              <span>启动</span>
                            </button>
                          )}

                          <button
                            type="button"
                            disabled={isRunning || isBusy}
                            onClick={() => onEditClick(item)}
                            className="veil-btn-secondary p-1.5 disabled:opacity-40"
                            title="编辑环境"
                            aria-label={`编辑 ${item.name}`}
                          >
                            <Pencil className="w-3.5 h-3.5" />
                          </button>

                          <button
                            type="button"
                            disabled={isBusy}
                            onClick={() => onCloneClick(item.id)}
                            className="veil-btn-secondary p-1.5 disabled:opacity-40"
                            title="克隆为新环境"
                            aria-label={`克隆 ${item.name}`}
                          >
                            <CopyPlus className="w-3.5 h-3.5" />
                          </button>

                          <button
                            type="button"
                            disabled={isBusy}
                            onClick={() => onSaveAsTemplateClick(item)}
                            className="veil-btn-secondary p-1.5 disabled:opacity-40"
                            title="另存为模板"
                            aria-label={`另存为模板 ${item.name}`}
                          >
                            <BookmarkPlus className="w-3.5 h-3.5" />
                          </button>

                          <button
                            type="button"
                            disabled={isBusy}
                            onClick={() => onDeleteClick(item.id)}
                            className="veil-btn-secondary p-1.5 text-[#8a8f98] hover:text-[#e5484d] disabled:opacity-40"
                            title="删除环境"
                            aria-label={`删除 ${item.name}`}
                          >
                            <Trash2 className="w-3.5 h-3.5" />
                          </button>
                        </div>
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      )}
    </section>
  );
}
