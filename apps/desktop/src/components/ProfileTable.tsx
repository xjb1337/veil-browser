import {
  Activity,
  ArrowDown,
  ArrowUp,
  BookmarkPlus,
  Check,
  Copy,
  CopyPlus,
  Layers,
  Loader2,
  Pencil,
  Play,
  Plus,
  Search,
  Sparkles,
  Square,
  Trash2,
  X,
  Zap,
} from "lucide-react";
import {
  memo,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  useSyncExternalStore,
} from "react";
import { api } from "../lib/api";
import type {
  BusyAction,
  GeoProbeResult,
  ProfileTemplate,
  ProfileWithStatus,
} from "../types";

interface ProfileTableProps {
  loading: boolean;
  profiles: ProfileWithStatus[];
  templates: ProfileTemplate[];
  busyActions: Record<string, BusyAction | undefined>;
  searchInputRef: React.RefObject<HTMLInputElement | null>;
  onCreateClick: () => void;
  onEditClick: (profile: ProfileWithStatus) => void;
  onDeleteRequest: (ids: string[], label: string) => void;
  onStartClick: (id: string) => void;
  onStopClick: (id: string) => void;
  onBatchStart: (ids: string[]) => void;
  onBatchStop: (ids: string[]) => void;
  onStopAllClick: () => void;
  onCloneClick: (id: string) => void;
  onSaveAsTemplateClick: (profile: ProfileWithStatus) => void;
  onQuickCreateFromTemplate: (tpl: ProfileTemplate) => void;
  onApplyTemplateToNew: (tpl: ProfileTemplate) => void;
  onCopyCdp: (ws: string) => void;
  onOpenCommandPalette: () => void;
}

type StatusFilter = "all" | "running" | "stopped";
type SortKey = "updated" | "name" | "group" | "proxy" | "status";
type SortDir = "asc" | "desc";

type ProbeEntry =
  | { state: "loading" }
  | { state: "ok"; data: GeoProbeResult }
  | { state: "err"; msg: string };

function formatUptime(startedAt: string | null, nowMs: number): string {
  if (!startedAt) return "";
  const diffSec = Math.max(0, Math.floor((nowMs - Date.parse(startedAt)) / 1000));
  if (Number.isNaN(diffSec)) return "";
  const h = Math.floor(diffSec / 3600);
  const m = Math.floor((diffSec % 3600) / 60);
  const s = diffSec % 60;
  const mm = String(m).padStart(2, "0");
  const ss = String(s).padStart(2, "0");
  return h > 0 ? `${h}:${mm}:${ss}` : `${mm}:${ss}`;
}

const VIRTUALIZE_THRESHOLD = 40;
const VIRTUALIZE_OVERSCAN = 8;

let clockNowMs = Date.now();
const clockListeners = new Set<() => void>();
let clockTimer: ReturnType<typeof setInterval> | null = null;

function subscribeClock(listener: () => void): () => void {
  clockListeners.add(listener);
  if (clockTimer === null) {
    clockNowMs = Date.now();
    clockTimer = setInterval(() => {
      clockNowMs = Date.now();
      for (const fn of clockListeners) {
        fn();
      }
    }, 1000);
  }
  return () => {
    clockListeners.delete(listener);
    if (clockListeners.size === 0 && clockTimer !== null) {
      clearInterval(clockTimer);
      clockTimer = null;
    }
  };
}

function getClockSnapshot(): number {
  return clockNowMs;
}

const UptimeCell = memo(function UptimeCell({
  startedAt,
}: {
  startedAt: string | null;
}) {
  const nowMs = useSyncExternalStore(
    subscribeClock,
    getClockSnapshot,
    getClockSnapshot
  );
  const text = formatUptime(startedAt, nowMs);
  if (!text) return null;
  return (
    <span className="font-mono-code text-[11px] text-[#8a8f98] tabular-nums">
      {text}
    </span>
  );
});

interface ProfileRowProps {
  item: ProfileWithStatus;
  selected: boolean;
  focused: boolean;
  busyAction?: BusyAction;
  copied: boolean;
  probeState?: ProbeEntry;
  onToggleSelect: (id: string, shiftKey: boolean) => void;
  onFocusRow: (id: string) => void;
  onStartClick: (id: string) => void;
  onStopClick: (id: string) => void;
  onEditClick: (item: ProfileWithStatus) => void;
  onCloneClick: (id: string) => void;
  onSaveAsTemplateClick: (item: ProfileWithStatus) => void;
  onDeleteOne: (item: ProfileWithStatus) => void;
  onCopyWs: (id: string, ws: string) => void;
  onProbeRow: (item: ProfileWithStatus) => void;
}

const ProfileRow = memo(function ProfileRow({
  item,
  selected,
  focused,
  busyAction,
  copied,
  probeState,
  onToggleSelect,
  onFocusRow,
  onStartClick,
  onStopClick,
  onEditClick,
  onCloneClick,
  onSaveAsTemplateClick,
  onDeleteOne,
  onCopyWs,
  onProbeRow,
}: ProfileRowProps) {
  const isRunning = item.runtime.running;
  const isBusy = !!busyAction;
  const proxyLabel =
    item.proxy.protocol === "direct"
      ? "直连 (Direct)"
      : `${item.proxy.protocol.toUpperCase()} ${item.proxy.host}:${item.proxy.port}`;

  const rowClasses = selected || focused ? "veil-row-selected" : "";

  const latencyColor =
    probeState?.state === "ok"
      ? probeState.data.latency_ms < 200
        ? "#27a644"
        : probeState.data.latency_ms < 600
        ? "#e5a93b"
        : "#e5484d"
      : "#e5484d";

  return (
    <tr
      className={rowClasses}
      onClick={() => onFocusRow(item.id)}
      onDoubleClick={() => {
        if (!isRunning && !isBusy) onEditClick(item);
      }}
    >
      <td className="w-9 pr-0" onClick={(e) => e.stopPropagation()}>
        <input
          type="checkbox"
          checked={selected}
          onChange={(e) => {
            const native = e.nativeEvent as MouseEvent;
            onToggleSelect(item.id, !!native.shiftKey);
          }}
          aria-label={`选择 ${item.name}`}
          className="w-3.5 h-3.5 accent-[#5e6ad2] cursor-pointer align-middle"
        />
      </td>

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
            <div className="font-mono-code text-[11px] text-[#62666d] truncate max-w-[200px]">
              #{item.fingerprint.seed}
              {item.notes ? ` · ${item.notes}` : ""}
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
        <div className="text-[#d0d6e0] text-[12px] tabular-nums">
          {item.fingerprint.os.toUpperCase()} ·{" "}
          {item.fingerprint.screen_width}×{item.fingerprint.screen_height} ·{" "}
          {item.fingerprint.hardware_concurrency}C/
          {item.fingerprint.device_memory}G ·{" "}
          <span className="text-[#8a8f98]">
            {(item.fingerprint.stealth_mode ?? "native") === "native"
              ? "原生"
              : "伪装"}
          </span>
        </div>
        <div className="text-[#8a8f98] text-[11px] truncate max-w-[250px]">
          {item.fingerprint.timezone} ·{" "}
          {item.fingerprint.languages[0] ?? "en-US"}
        </div>
      </td>

      <td data-label="代理通道">
        <div className="flex items-center gap-1.5">
          <span className="font-mono-code text-[12px] text-[#d0d6e0] truncate max-w-[200px]">
            {proxyLabel}
          </span>
          {item.proxy.protocol !== "direct" && (
            <button
              type="button"
              disabled={probeState?.state === "loading"}
              onClick={(e) => {
                e.stopPropagation();
                onProbeRow(item);
              }}
              className="p-1 rounded hover:bg-[#191a1b] text-[#8a8f98] hover:text-[#f7f8f8] cursor-pointer disabled:opacity-50"
              title="检测代理出口与延迟"
              aria-label={`检测 ${item.name} 代理延迟`}
            >
              {probeState?.state === "loading" ? (
                <Loader2 className="w-3 h-3 animate-spin text-[#828fff]" />
              ) : (
                <Activity className="w-3 h-3" />
              )}
            </button>
          )}
          {probeState?.state === "ok" && (
            <span
              className="font-mono-code text-[10px] px-1.5 py-0.5 rounded bg-[#18191a] border border-[#23252a] shrink-0"
              style={{ color: latencyColor }}
              title={`${probeState.data.ip} · ${probeState.data.city || probeState.data.country} · ${probeState.data.timezone}`}
            >
              {probeState.data.country_code} {probeState.data.latency_ms}ms
            </span>
          )}
          {probeState?.state === "err" && (
            <span
              className="font-mono-code text-[10px] px-1.5 py-0.5 rounded bg-[#e5484d]/15 border border-[#e5484d]/30 text-[#ffb3b5] shrink-0"
              title={probeState.msg}
            >
              超时
            </span>
          )}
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
            <span className="text-[12px] text-[#27a644] font-medium tabular-nums">
              PID {item.runtime.pid ?? "-"}
            </span>
            {item.runtime.started_at && (
              <UptimeCell startedAt={item.runtime.started_at} />
            )}
            {item.runtime.ws_endpoint && (
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  onCopyWs(item.id, item.runtime.ws_endpoint!);
                }}
                className="veil-btn-secondary py-1 px-2 text-[11px] inline-flex items-center gap-1"
                title={item.runtime.ws_endpoint}
              >
                {copied ? (
                  <Check className="w-3 h-3 text-[#27a644]" />
                ) : (
                  <Copy className="w-3 h-3" />
                )}
                <span>CDP</span>
              </button>
            )}
          </div>
        ) : busyAction === "starting" ? (
          <span className="text-[12px] text-[#828fff] inline-flex items-center gap-1">
            <Loader2 className="w-3 h-3 animate-spin" />
            <span>启动中</span>
          </span>
        ) : (
          <span className="text-[12px] text-[#62666d]">未启动</span>
        )}
      </td>

      <td
        data-label="操作"
        className="text-right"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="inline-flex items-center gap-1.5 justify-end">
          {isRunning ? (
            <button
              type="button"
              disabled={isBusy}
              onClick={() => onStopClick(item.id)}
              className="veil-btn-secondary inline-flex items-center gap-1 py-1.5 px-2.5 text-[#e5484d] disabled:opacity-50"
            >
              {busyAction === "stopping" ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Square className="w-3.5 h-3.5 fill-current" />
              )}
              <span>{busyAction === "stopping" ? "停止中" : "停止"}</span>
            </button>
          ) : (
            <button
              type="button"
              disabled={isBusy}
              onClick={() => onStartClick(item.id)}
              className="veil-btn-primary inline-flex items-center gap-1 py-1.5 px-2.5 disabled:opacity-50"
            >
              {busyAction === "starting" ? (
                <Loader2 className="w-3.5 h-3.5 animate-spin" />
              ) : (
                <Play className="w-3.5 h-3.5 fill-current" />
              )}
              <span>{busyAction === "starting" ? "启动中" : "启动"}</span>
            </button>
          )}

          <button
            type="button"
            disabled={isRunning || isBusy}
            onClick={() => onEditClick(item)}
            className="veil-btn-secondary p-1.5 disabled:opacity-40"
            title="编辑环境 (E)"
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
            onClick={() => onDeleteOne(item)}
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
});

export const ProfileTable = memo(function ProfileTable({
  loading,
  profiles,
  templates,
  busyActions,
  searchInputRef,
  onCreateClick,
  onEditClick,
  onDeleteRequest,
  onStartClick,
  onStopClick,
  onBatchStart,
  onBatchStop,
  onStopAllClick,
  onCloneClick,
  onSaveAsTemplateClick,
  onQuickCreateFromTemplate,
  onApplyTemplateToNew,
  onCopyCdp,
  onOpenCommandPalette,
}: ProfileTableProps) {
  const [search, setSearch] = useState("");
  const [groupFilter, setGroupFilter] = useState("ALL");
  const [statusFilter, setStatusFilter] = useState<StatusFilter>("all");
  const [sortKey, setSortKey] = useState<SortKey>("updated");
  const [sortDir, setSortDir] = useState<SortDir>("desc");
  const [copiedId, setCopiedId] = useState<string | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [focusedId, setFocusedId] = useState<string | null>(null);
  const [probeStates, setProbeStates] = useState<Record<string, ProbeEntry>>({});
  const [scrollTop, setScrollTop] = useState(0);
  const [viewportSize, setViewportSize] = useState({ height: 600, width: 1000 });
  const lastClickedIdRef = useRef<string | null>(null);
  const selectAllRef = useRef<HTMLInputElement>(null);
  const tableScrollRef = useRef<HTMLDivElement>(null);
  const scrollRafRef = useRef<number | null>(null);

  const groups = useMemo(() => {
    const set = new Set(profiles.map((p) => p.group_name));
    return ["ALL", ...Array.from(set)];
  }, [profiles]);

  const runningCount = useMemo(
    () => profiles.filter((p) => p.runtime.running).length,
    [profiles]
  );

  const showTable = !loading && profiles.length > 0;

  useEffect(() => {
    const el = tableScrollRef.current;
    if (!showTable || !el) return;

    const updateSize = () => {
      setViewportSize((prev) =>
        prev.height === el.clientHeight && prev.width === el.clientWidth
          ? prev
          : { height: el.clientHeight, width: el.clientWidth }
      );
    };
    updateSize();

    const ro = new ResizeObserver(updateSize);
    ro.observe(el);
    return () => {
      ro.disconnect();
    };
  }, [showTable]);

  useEffect(() => {
    return () => {
      if (scrollRafRef.current !== null) {
        cancelAnimationFrame(scrollRafRef.current);
      }
    };
  }, []);

  useEffect(() => {
    setScrollTop(0);
    if (tableScrollRef.current) {
      tableScrollRef.current.scrollTop = 0;
    }
  }, [search, groupFilter, statusFilter, sortKey, sortDir]);

  const handleTableScroll = useCallback(() => {
    if (scrollRafRef.current !== null) return;
    scrollRafRef.current = requestAnimationFrame(() => {
      scrollRafRef.current = null;
      const top = tableScrollRef.current?.scrollTop ?? 0;
      setScrollTop(top);
    });
  }, []);

  // Prune stale IDs after delete
  useEffect(() => {
    setSelectedIds((prev) => {
      if (prev.size === 0) return prev;
      const existing = new Set(profiles.map((p) => p.id));
      let changed = false;
      const next = new Set<string>();
      for (const id of prev) {
        if (existing.has(id)) {
          next.add(id);
        } else {
          changed = true;
        }
      }
      return changed ? next : prev;
    });
  }, [profiles]);

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    const list = profiles.filter((p) => {
      if (statusFilter === "running" && !p.runtime.running) return false;
      if (statusFilter === "stopped" && p.runtime.running) return false;
      if (groupFilter !== "ALL" && p.group_name !== groupFilter) return false;
      if (!q) return true;
      return (
        p.name.toLowerCase().includes(q) ||
        p.group_name.toLowerCase().includes(q) ||
        p.notes.toLowerCase().includes(q) ||
        p.proxy.host.toLowerCase().includes(q) ||
        p.fingerprint.timezone.toLowerCase().includes(q)
      );
    });

    if (sortKey === "updated" && sortDir === "desc") {
      return list;
    }

    const sorted = [...list].sort((a, b) => {
      let cmp = 0;
      if (sortKey === "updated") {
        cmp = a.updated_at.localeCompare(b.updated_at);
      } else if (sortKey === "name") {
        cmp = a.name.localeCompare(b.name, "zh-CN");
      } else if (sortKey === "group") {
        cmp = a.group_name.localeCompare(b.group_name, "zh-CN");
      } else if (sortKey === "proxy") {
        const pa = `${a.proxy.protocol}:${a.proxy.host}:${a.proxy.port}`;
        const pb = `${b.proxy.protocol}:${b.proxy.host}:${b.proxy.port}`;
        cmp = pa.localeCompare(pb);
      } else if (sortKey === "status") {
        cmp = Number(a.runtime.running) - Number(b.runtime.running);
      }
      return sortDir === "asc" ? cmp : -cmp;
    });
    return sorted;
  }, [profiles, search, groupFilter, statusFilter, sortKey, sortDir]);

  const allVisibleSelected =
    filtered.length > 0 && filtered.every((p) => selectedIds.has(p.id));
  const someVisibleSelected =
    !allVisibleSelected && filtered.some((p) => selectedIds.has(p.id));

  useEffect(() => {
    if (selectAllRef.current) {
      selectAllRef.current.indeterminate = someVisibleSelected;
    }
  }, [someVisibleSelected]);

  const toggleSort = (key: SortKey) => {
    if (sortKey === key) {
      setSortDir((prev) => (prev === "asc" ? "desc" : "asc"));
    } else {
      setSortKey(key);
      setSortDir(key === "status" ? "desc" : "asc");
    }
  };

  const handleToggleSelectAll = () => {
    if (allVisibleSelected) {
      setSelectedIds(new Set());
    } else {
      setSelectedIds(new Set(filtered.map((p) => p.id)));
    }
  };

  const filteredRef = useRef(filtered);
  filteredRef.current = filtered;

  const isVirtualized = filtered.length > VIRTUALIZE_THRESHOLD;
  const rowHeight = viewportSize.width < 720 ? 220 : 61;
  const startIndex = isVirtualized
    ? Math.max(0, Math.floor(scrollTop / rowHeight) - VIRTUALIZE_OVERSCAN)
    : 0;
  const visibleCount = isVirtualized
    ? Math.ceil(viewportSize.height / rowHeight) + VIRTUALIZE_OVERSCAN * 2
    : filtered.length;
  const endIndex = isVirtualized
    ? Math.min(filtered.length, startIndex + visibleCount)
    : filtered.length;
  const visibleRows = isVirtualized
    ? filtered.slice(startIndex, endIndex)
    : filtered;
  const topSpacerHeight = isVirtualized ? startIndex * rowHeight : 0;
  const bottomSpacerHeight = isVirtualized
    ? Math.max(0, (filtered.length - endIndex) * rowHeight)
    : 0;

  const handleToggleSelect = useCallback((id: string, shiftKey: boolean) => {
    const currentFiltered = filteredRef.current;
    setSelectedIds((prev) => {
      const next = new Set(prev);
      if (shiftKey && lastClickedIdRef.current) {
        const idxA = currentFiltered.findIndex((p) => p.id === lastClickedIdRef.current);
        const idxB = currentFiltered.findIndex((p) => p.id === id);
        if (idxA !== -1 && idxB !== -1) {
          const [lo, hi] = idxA < idxB ? [idxA, idxB] : [idxB, idxA];
          const shouldCheck = !prev.has(id);
          for (let i = lo; i <= hi; i++) {
            if (shouldCheck) next.add(currentFiltered[i].id);
            else next.delete(currentFiltered[i].id);
          }
          return next;
        }
      }
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });
    lastClickedIdRef.current = id;
  }, []);

  const handleCopyWs = useCallback(
    (id: string, ws: string) => {
      onCopyCdp(ws);
      setCopiedId(id);
      setTimeout(() => setCopiedId(null), 1500);
    },
    [onCopyCdp]
  );

  const handleDeleteOne = useCallback(
    (item: ProfileWithStatus) => {
      onDeleteRequest([item.id], `环境「${item.name}」`);
    },
    [onDeleteRequest]
  );

  const handleProbeRow = useCallback((item: ProfileWithStatus) => {
    setProbeStates((prev) => ({ ...prev, [item.id]: { state: "loading" } }));
    void api
      .probeProxy(item.proxy)
      .then((data) => {
        setProbeStates((prev) => ({
          ...prev,
          [item.id]: { state: "ok", data },
        }));
      })
      .catch((err) => {
        setProbeStates((prev) => ({
          ...prev,
          [item.id]: {
            state: "err",
            msg: err instanceof Error ? err.message : String(err),
          },
        }));
      });
  }, []);

  const handleTableKeyDown = (e: React.KeyboardEvent) => {
    const tag = (e.target as HTMLElement)?.tagName;
    if (tag === "INPUT" || tag === "SELECT" || tag === "TEXTAREA") return;
    if (filtered.length === 0) return;

    if (e.key === "ArrowDown") {
      e.preventDefault();
      const idx = filtered.findIndex((p) => p.id === focusedId);
      const nextIdx = (idx + 1) % filtered.length;
      const next = filtered[nextIdx];
      setFocusedId(next.id);
      if (isVirtualized && tableScrollRef.current) {
        const container = tableScrollRef.current;
        const rowTop = nextIdx * rowHeight;
        const rowBottom = rowTop + rowHeight;
        const headerHeight = 40;
        if (rowTop < container.scrollTop) {
          container.scrollTo({ top: rowTop });
        } else if (rowBottom > container.scrollTop + container.clientHeight - headerHeight) {
          container.scrollTo({
            top: Math.max(0, rowBottom - container.clientHeight + headerHeight),
          });
        }
      }
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      const idx = filtered.findIndex((p) => p.id === focusedId);
      const nextIdx = (idx <= 0 ? filtered.length : idx) - 1;
      const next = filtered[nextIdx];
      setFocusedId(next.id);
      if (isVirtualized && tableScrollRef.current) {
        const container = tableScrollRef.current;
        const rowTop = nextIdx * rowHeight;
        const rowBottom = rowTop + rowHeight;
        const headerHeight = 40;
        if (rowTop < container.scrollTop) {
          container.scrollTo({ top: rowTop });
        } else if (rowBottom > container.scrollTop + container.clientHeight - headerHeight) {
          container.scrollTo({
            top: Math.max(0, rowBottom - container.clientHeight + headerHeight),
          });
        }
      }
    } else if (e.key === "Enter" && focusedId) {
      const target = filtered.find((p) => p.id === focusedId);
      if (target && !busyActions[target.id]) {
        e.preventDefault();
        if (target.runtime.running) onStopClick(target.id);
        else onStartClick(target.id);
      }
    } else if ((e.key === "e" || e.key === "E") && focusedId) {
      const target = filtered.find((p) => p.id === focusedId);
      if (target && !target.runtime.running && !busyActions[target.id]) {
        e.preventDefault();
        onEditClick(target);
      }
    } else if (e.key === "Escape") {
      setSelectedIds(new Set());
      setFocusedId(null);
    }
  };

  const { selectedAllIds, selectedStoppedIds, selectedRunningIds } = useMemo(() => {
    if (selectedIds.size === 0) {
      return {
        selectedAllIds: [] as string[],
        selectedStoppedIds: [] as string[],
        selectedRunningIds: [] as string[],
      };
    }
    const all: string[] = [];
    const stopped: string[] = [];
    const running: string[] = [];
    for (const p of profiles) {
      if (!selectedIds.has(p.id)) continue;
      all.push(p.id);
      if (p.runtime.running) running.push(p.id);
      else stopped.push(p.id);
    }
    return {
      selectedAllIds: all,
      selectedStoppedIds: stopped,
      selectedRunningIds: running,
    };
  }, [selectedIds, profiles]);

  const featuredTemplates = useMemo(() => templates.slice(0, 4), [templates]);

  const renderSortArrow = (key: SortKey) => {
    if (sortKey !== key) return null;
    return sortDir === "asc" ? (
      <ArrowUp className="w-3 h-3 inline ml-1 text-[#828fff]" />
    ) : (
      <ArrowDown className="w-3 h-3 inline ml-1 text-[#828fff]" />
    );
  };

  return (
    <section
      className="relative flex flex-col gap-4 h-full overflow-hidden"
      onKeyDown={handleTableKeyDown}
    >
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
                  className="veil-pill tabular-nums"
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

        <div className="flex items-center gap-2">
          {runningCount >= 2 && (
            <button
              type="button"
              onClick={onStopAllClick}
              className="veil-btn-secondary inline-flex items-center gap-1.5 text-[#e5484d] tabular-nums"
            >
              <Square className="w-3.5 h-3.5 fill-current" />
              <span>停止全部 ({runningCount})</span>
            </button>
          )}
          <button
            type="button"
            onClick={onCreateClick}
            className="veil-btn-primary inline-flex items-center gap-1.5"
            title="新建环境 (N)"
          >
            <Plus className="w-4 h-4" />
            <span>新建环境</span>
          </button>
        </div>
      </div>

      {/* 工具栏：搜索框 + 分组筛选 */}
      {profiles.length > 0 && (
        <div className="flex flex-wrap items-center justify-between gap-2.5">
          <div className="flex flex-wrap items-center gap-2.5 flex-1">
            <div className="relative flex-1 min-w-[220px] max-w-sm">
              <Search className="w-3.5 h-3.5 text-[#62666d] absolute left-3 top-1/2 -translate-y-1/2 pointer-events-none" />
              <input
                ref={searchInputRef}
                type="search"
                value={search}
                onChange={(e) => setSearch(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Escape") {
                    setSearch("");
                    (e.target as HTMLInputElement).blur();
                  }
                }}
                placeholder="搜索名称、备注、分组、代理或时区... (/)"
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

          <button
            type="button"
            onClick={onOpenCommandPalette}
            className="hidden sm:inline-flex items-center gap-1.5 text-[11px] text-[#62666d] hover:text-[#d0d6e0] cursor-pointer"
          >
            <kbd className="veil-kbd">Ctrl K</kbd>
            <span>快捷命令</span>
          </button>
        </div>
      )}

      {/* 骨架屏（仅首次加载且尚未拿到数据时显示，防闪烁） */}
      {loading && profiles.length === 0 ? (
        <div
          className="veil-panel flex-1 rounded-xl border p-4 flex flex-col gap-3"
          style={{
            backgroundColor: "var(--surface-1)",
            borderColor: "var(--hairline)",
          }}
        >
          {[0, 1, 2, 3].map((idx) => (
            <div
              key={idx}
              className="h-12 rounded-lg bg-[#141516] border border-[#23252a] animate-pulse"
            />
          ))}
        </div>
      ) : profiles.length === 0 ? (
        /* 首次空状态：模板快速启动面板 */
        <div
          className="veil-panel flex-1 overflow-y-auto rounded-xl border p-6 flex flex-col items-center justify-center"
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
                  className="p-3.5 rounded-xl border flex flex-col justify-between gap-3 transition-[border-color] duration-120 hover:border-[#34343a]"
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
          ref={tableScrollRef}
          onScroll={handleTableScroll}
          tabIndex={0}
          role="region"
          aria-labelledby="profiles-table-caption"
          className="veil-panel table-wrapper flex-1 focus:outline-none"
        >
          <table className="veil-table">
            <caption id="profiles-table-caption" className="sr-only">
              浏览器指纹环境列表
            </caption>
            <thead>
              <tr>
                <th className="w-9 pr-0">
                  <input
                    ref={selectAllRef}
                    type="checkbox"
                    checked={allVisibleSelected}
                    onChange={handleToggleSelectAll}
                    aria-label="全选当前列表"
                    className="w-3.5 h-3.5 accent-[#5e6ad2] cursor-pointer align-middle"
                  />
                </th>
                <th
                  aria-sort={
                    sortKey === "name"
                      ? sortDir === "asc"
                        ? "ascending"
                        : "descending"
                      : "none"
                  }
                >
                  <button
                    type="button"
                    onClick={() => toggleSort("name")}
                    className="hover:text-[#f7f8f8] cursor-pointer font-medium"
                  >
                    环境名称{renderSortArrow("name")}
                  </button>
                </th>
                <th
                  aria-sort={
                    sortKey === "group"
                      ? sortDir === "asc"
                        ? "ascending"
                        : "descending"
                      : "none"
                  }
                >
                  <button
                    type="button"
                    onClick={() => toggleSort("group")}
                    className="hover:text-[#f7f8f8] cursor-pointer font-medium"
                  >
                    分组{renderSortArrow("group")}
                  </button>
                </th>
                <th>指纹配置</th>
                <th
                  aria-sort={
                    sortKey === "proxy"
                      ? sortDir === "asc"
                        ? "ascending"
                        : "descending"
                      : "none"
                  }
                >
                  <button
                    type="button"
                    onClick={() => toggleSort("proxy")}
                    className="hover:text-[#f7f8f8] cursor-pointer font-medium"
                  >
                    代理通道{renderSortArrow("proxy")}
                  </button>
                </th>
                <th
                  aria-sort={
                    sortKey === "status"
                      ? sortDir === "asc"
                        ? "ascending"
                        : "descending"
                      : "none"
                  }
                >
                  <button
                    type="button"
                    onClick={() => toggleSort("status")}
                    className="hover:text-[#f7f8f8] cursor-pointer font-medium"
                  >
                    运行 / CDP{renderSortArrow("status")}
                  </button>
                </th>
                <th className="text-right">操作</th>
              </tr>
            </thead>
            <tbody>
              {filtered.length === 0 ? (
                <tr>
                  <td colSpan={7} className="text-center py-12 text-[#8a8f98]">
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
                <>
                  {topSpacerHeight > 0 && (
                    <tr aria-hidden="true" className="veil-virtual-spacer">
                      <td colSpan={7} style={{ height: topSpacerHeight }} />
                    </tr>
                  )}
                  {visibleRows.map((item) => (
                    <ProfileRow
                      key={item.id}
                      item={item}
                      selected={selectedIds.has(item.id)}
                      focused={focusedId === item.id}
                      busyAction={busyActions[item.id]}
                      copied={copiedId === item.id}
                      probeState={probeStates[item.id]}
                      onToggleSelect={handleToggleSelect}
                      onFocusRow={setFocusedId}
                      onStartClick={onStartClick}
                      onStopClick={onStopClick}
                      onEditClick={onEditClick}
                      onCloneClick={onCloneClick}
                      onSaveAsTemplateClick={onSaveAsTemplateClick}
                      onDeleteOne={handleDeleteOne}
                      onCopyWs={handleCopyWs}
                      onProbeRow={handleProbeRow}
                    />
                  ))}
                  {bottomSpacerHeight > 0 && (
                    <tr aria-hidden="true" className="veil-virtual-spacer">
                      <td colSpan={7} style={{ height: bottomSpacerHeight }} />
                    </tr>
                  )}
                </>
              )}
            </tbody>
          </table>
        </div>
      )}

      {/* 批量操作浮层栏 */}
      {selectedIds.size > 0 && (
        <div
          className="veil-panel fixed bottom-5 left-1/2 -translate-x-1/2 z-30 flex items-center gap-2.5 px-4 py-2 rounded-xl border shadow-2xl"
          style={{
            backgroundColor: "var(--surface-3)",
            borderColor: "var(--hairline-strong)",
          }}
        >
          <span className="text-[12px] font-medium text-[#f7f8f8] tabular-nums pr-1 border-r border-[#34343a]">
            已选 {selectedIds.size} 项
          </span>

          {selectedStoppedIds.length > 0 && (
            <button
              type="button"
              onClick={() => {
                onBatchStart(selectedStoppedIds);
                setSelectedIds(new Set());
              }}
              className="veil-btn-primary py-1 px-2.5 text-[12px] inline-flex items-center gap-1"
            >
              <Play className="w-3 h-3 fill-current" />
              <span>启动 ({selectedStoppedIds.length})</span>
            </button>
          )}

          {selectedRunningIds.length > 0 && (
            <button
              type="button"
              onClick={() => {
                onBatchStop(selectedRunningIds);
                setSelectedIds(new Set());
              }}
              className="veil-btn-secondary py-1 px-2.5 text-[12px] text-[#e5484d] inline-flex items-center gap-1"
            >
              <Square className="w-3 h-3 fill-current" />
              <span>停止 ({selectedRunningIds.length})</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => {
              onDeleteRequest(selectedAllIds, `选中的 ${selectedAllIds.length} 个环境`);
              setSelectedIds(new Set());
            }}
            className="veil-btn-secondary py-1 px-2.5 text-[12px] text-[#e5484d] inline-flex items-center gap-1"
          >
            <Trash2 className="w-3 h-3" />
            <span>删除</span>
          </button>

          <button
            type="button"
            onClick={() => setSelectedIds(new Set())}
            className="p-1 rounded hover:bg-[#191a1b] text-[#8a8f98] hover:text-[#f7f8f8] cursor-pointer"
            title="取消选择 (Esc)"
            aria-label="取消选择"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        </div>
      )}
    </section>
  );
});
