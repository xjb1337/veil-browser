import {
  Copy,
  Cpu,
  Layers,
  LayoutTemplate,
  Pencil,
  Play,
  Plus,
  RefreshCw,
  Search,
  Square,
  Zap,
} from "lucide-react";
import { memo, useEffect, useMemo, useRef, useState } from "react";
import type { ProfileTemplate, ProfileWithStatus } from "../types";
import type { NavTab } from "./Sidebar";

interface CommandPaletteProps {
  open: boolean;
  profiles: ProfileWithStatus[];
  templates: ProfileTemplate[];
  runningCount: number;
  apiUrl: string;
  onClose: () => void;
  onCreateProfile: () => void;
  onStartProfile: (id: string) => void;
  onStopProfile: (id: string) => void;
  onEditProfile: (p: ProfileWithStatus) => void;
  onCopyCdp: (ws: string) => void;
  onStopAll: () => void;
  onQuickCreateTemplate: (tpl: ProfileTemplate) => void;
  onSwitchTab: (tab: NavTab) => void;
  onRescanKernels: () => void;
  onCopyApi: () => void;
}

interface PaletteItem {
  id: string;
  category: "profile" | "action" | "template";
  title: string;
  subtitle: string;
  keywords: string;
  running?: boolean;
  profile?: ProfileWithStatus;
  run: () => void;
}

export const CommandPalette = memo(function CommandPalette({
  open,
  profiles,
  templates,
  runningCount,
  apiUrl,
  onClose,
  onCreateProfile,
  onStartProfile,
  onStopProfile,
  onEditProfile,
  onCopyCdp,
  onStopAll,
  onQuickCreateTemplate,
  onSwitchTab,
  onRescanKernels,
  onCopyApi,
}: CommandPaletteProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);
  const [query, setQuery] = useState("");
  const [activeIndex, setActiveIndex] = useState(0);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (open) {
      setQuery("");
      setActiveIndex(0);
      if (!dialog.open) {
        dialog.showModal();
      }
      requestAnimationFrame(() => inputRef.current?.focus());
    } else if (dialog.open) {
      dialog.close();
    }
  }, [open]);

  // Native closedby="any" fallback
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
    const dialog = dialogRef.current;
    if (dialog) {
      dialog.returnValue = "";
    }
    onClose();
  };

  const allItems = useMemo<PaletteItem[]>(() => {
    const items: PaletteItem[] = [];

    for (const p of profiles) {
      const isRunning = p.runtime.running;
      const proxyStr =
        p.proxy.protocol === "direct"
          ? "Direct"
          : `${p.proxy.protocol.toUpperCase()} ${p.proxy.host}:${p.proxy.port}`;
      items.push({
        id: `profile:${p.id}`,
        category: "profile",
        title: p.name,
        subtitle: `${p.group_name} · ${p.fingerprint.os.toUpperCase()} · ${proxyStr}`,
        keywords: `${p.name} ${p.group_name} ${p.proxy.host} ${p.fingerprint.timezone} ${p.fingerprint.os} ${isRunning ? "stop running" : "start launch"}`,
        running: isRunning,
        profile: p,
        run: () => {
          onClose();
          if (isRunning) {
            onStopProfile(p.id);
          } else {
            onStartProfile(p.id);
          }
        },
      });
    }

    items.push({
      id: "action:new-profile",
      category: "action",
      title: "新建浏览器环境",
      subtitle: "创建隔离环境与自洽指纹 (N)",
      keywords: "new create profile 新建 环境",
      run: () => {
        onClose();
        onCreateProfile();
      },
    });

    if (runningCount > 0) {
      items.push({
        id: "action:stop-all",
        category: "action",
        title: `停止全部运行中实例 (${runningCount})`,
        subtitle: "并发关闭所有运行中的浏览器与代理网关",
        keywords: "stop all shutdown 停止 全部",
        run: () => {
          onClose();
          onStopAll();
        },
      });
    }

    items.push(
      {
        id: "action:tab-profiles",
        category: "action",
        title: "切换到 环境列表",
        subtitle: "查看与管理浏览器实例 (1)",
        keywords: "profiles tab list 列表",
        run: () => {
          onClose();
          onSwitchTab("profiles");
        },
      },
      {
        id: "action:tab-templates",
        category: "action",
        title: "切换到 环境模板",
        subtitle: "浏览 presets 与自定义模板 (2)",
        keywords: "templates tab 模板",
        run: () => {
          onClose();
          onSwitchTab("templates");
        },
      },
      {
        id: "action:tab-kernels",
        category: "action",
        title: "切换到 内核管理",
        subtitle: "管理 Chrome / Chromium 内核 (3)",
        keywords: "kernels tab chrome chromium 内核",
        run: () => {
          onClose();
          onSwitchTab("kernels");
        },
      },
      {
        id: "action:rescan-kernels",
        category: "action",
        title: "重新扫描本机 Chromium 内核",
        subtitle: "自动发现 Chrome / Chromium / Edge",
        keywords: "rescan kernel scan 扫描 内核",
        run: () => {
          onClose();
          onRescanKernels();
        },
      },
      {
        id: "action:copy-api",
        category: "action",
        title: "复制 Local API 地址",
        subtitle: apiUrl,
        keywords: "copy api url rest 复制 接口",
        run: () => {
          onClose();
          onCopyApi();
        },
      }
    );

    for (const tpl of templates) {
      items.push({
        id: `tpl:${tpl.id}`,
        category: "template",
        title: `一键创建：${tpl.name}`,
        subtitle: `${tpl.os.toUpperCase()} · ${tpl.timezone}`,
        keywords: `${tpl.name} ${tpl.description} ${tpl.os} ${tpl.timezone} template 模板 一键创建`,
        run: () => {
          onClose();
          onQuickCreateTemplate(tpl);
        },
      });
    }

    return items;
  }, [
    profiles,
    templates,
    runningCount,
    apiUrl,
    onClose,
    onCreateProfile,
    onStartProfile,
    onStopProfile,
    onStopAll,
    onQuickCreateTemplate,
    onSwitchTab,
    onRescanKernels,
    onCopyApi,
  ]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return allItems.slice(0, 14);
    const tokens = q.split(/\s+/).filter(Boolean);
    return allItems
      .filter((item) => {
        const hay = `${item.title} ${item.subtitle} ${item.keywords}`.toLowerCase();
        return tokens.every((tok) => hay.includes(tok));
      })
      .slice(0, 18);
  }, [allItems, query]);

  useEffect(() => {
    setActiveIndex(0);
  }, [query]);

  useEffect(() => {
    if (!open) return;
    const activeEl = listRef.current?.querySelector<HTMLElement>(
      `[data-palette-index="${activeIndex}"]`
    );
    activeEl?.scrollIntoView({ block: "nearest" });
  }, [activeIndex, open]);

  const handleKeyDown = (e: React.KeyboardEvent) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (filtered.length > 0) {
        setActiveIndex((prev) => (prev + 1) % filtered.length);
      }
    } else if (e.key === "ArrowUp") {
      e.preventDefault();
      if (filtered.length > 0) {
        setActiveIndex((prev) => (prev - 1 + filtered.length) % filtered.length);
      }
    } else if (e.key === "Enter") {
      e.preventDefault();
      const target = filtered[activeIndex];
      target?.run();
    }
  };

  return (
    <dialog
      ref={dialogRef}
      {...({ closedby: "any" } as Record<string, string>)}
      onClose={handleClose}
      aria-label="命令面板"
      className="veil-palette-dialog"
    >
      <div className="flex flex-col max-h-[68vh]" onKeyDown={handleKeyDown}>
        <div className="flex items-center gap-2.5 px-4 py-3 border-b border-[#23252a]">
          <Search className="w-4 h-4 text-[#8a8f98] shrink-0" />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="搜索环境、启动/停止实例，或执行快捷命令..."
            aria-label="搜索命令或环境"
            className="flex-1 bg-transparent text-[13px] text-[#f7f8f8] placeholder-[#62666d] focus:outline-none"
          />
          <kbd className="veil-kbd">Esc</kbd>
        </div>

        <div ref={listRef} className="overflow-y-auto p-1.5 flex flex-col gap-0.5">
          {filtered.length === 0 ? (
            <div className="py-10 text-center text-[12px] text-[#62666d]">
              未找到匹配项
            </div>
          ) : (
            filtered.map((item, idx) => {
              const selected = idx === activeIndex;
              return (
                <div
                  key={item.id}
                  data-palette-index={idx}
                  onMouseEnter={() => setActiveIndex(idx)}
                  onClick={() => item.run()}
                  className="flex items-center justify-between gap-3 px-3 py-2 rounded-lg cursor-pointer transition-[background-color] duration-100"
                  style={{
                    backgroundColor: selected ? "var(--surface-3)" : "transparent",
                  }}
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    {item.category === "profile" ? (
                      <span
                        className="w-2 h-2 rounded-full shrink-0"
                        style={{
                          backgroundColor: item.running
                            ? "var(--success)"
                            : "var(--ink-tertiary)",
                        }}
                      />
                    ) : item.category === "template" ? (
                      <Zap className="w-3.5 h-3.5 text-[#828fff] shrink-0" />
                    ) : item.id.includes("new") ? (
                      <Plus className="w-3.5 h-3.5 text-[#828fff] shrink-0" />
                    ) : item.id.includes("stop") ? (
                      <Square className="w-3.5 h-3.5 text-[#e5484d] shrink-0" />
                    ) : item.id.includes("rescan") ? (
                      <RefreshCw className="w-3.5 h-3.5 text-[#8a8f98] shrink-0" />
                    ) : item.id.includes("kernels") ? (
                      <Cpu className="w-3.5 h-3.5 text-[#8a8f98] shrink-0" />
                    ) : item.id.includes("templates") ? (
                      <LayoutTemplate className="w-3.5 h-3.5 text-[#8a8f98] shrink-0" />
                    ) : (
                      <Layers className="w-3.5 h-3.5 text-[#8a8f98] shrink-0" />
                    )}

                    <div className="min-w-0">
                      <div className="text-[13px] font-medium text-[#f7f8f8] truncate">
                        {item.title}
                      </div>
                      <div className="font-mono-code text-[11px] text-[#8a8f98] truncate">
                        {item.subtitle}
                      </div>
                    </div>
                  </div>

                  <div className="flex items-center gap-1.5 shrink-0">
                    {item.profile && (
                      <>
                        {item.running && item.profile.runtime.ws_endpoint && (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              onClose();
                              onCopyCdp(item.profile!.runtime.ws_endpoint!);
                            }}
                            className="p-1 rounded bg-[#18191a] border border-[#23252a] text-[#8a8f98] hover:text-[#f7f8f8] cursor-pointer"
                            title="复制 CDP wsEndpoint"
                          >
                            <Copy className="w-3 h-3" />
                          </button>
                        )}
                        {!item.running && (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              onClose();
                              onEditProfile(item.profile!);
                            }}
                            className="p-1 rounded bg-[#18191a] border border-[#23252a] text-[#8a8f98] hover:text-[#f7f8f8] cursor-pointer"
                            title="编辑环境"
                          >
                            <Pencil className="w-3 h-3" />
                          </button>
                        )}
                        <span
                          className="inline-flex items-center gap-1 text-[11px] px-1.5 py-0.5 rounded border"
                          style={{
                            borderColor: "var(--hairline-strong)",
                            color: item.running ? "#e5484d" : "#828fff",
                            backgroundColor: "var(--surface-2)",
                          }}
                        >
                          {item.running ? (
                            <>
                              <Square className="w-2.5 h-2.5 fill-current" />
                              <span>停止</span>
                            </>
                          ) : (
                            <>
                              <Play className="w-2.5 h-2.5 fill-current" />
                              <span>启动</span>
                            </>
                          )}
                        </span>
                      </>
                    )}
                    {selected && !item.profile && (
                      <kbd className="veil-kbd">Enter</kbd>
                    )}
                  </div>
                </div>
              );
            })
          )}
        </div>

        <div className="flex items-center justify-between px-3.5 py-2 border-t border-[#23252a] text-[11px] text-[#62666d]">
          <div className="flex items-center gap-3">
            <span className="inline-flex items-center gap-1">
              <kbd className="veil-kbd">↑↓</kbd> 选择
            </span>
            <span className="inline-flex items-center gap-1">
              <kbd className="veil-kbd">Enter</kbd> 执行
            </span>
          </div>
          <span>Ctrl+K</span>
        </div>
      </div>
    </dialog>
  );
});
