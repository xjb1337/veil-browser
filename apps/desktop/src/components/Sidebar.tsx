import { Check, Copy, Cpu, Layers, LayoutTemplate, Search, Square } from "lucide-react";
import { memo, useState } from "react";
import type { ApiInfo } from "../types";

export type NavTab = "profiles" | "templates" | "kernels";

interface SidebarProps {
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  apiInfo: ApiInfo | null;
  profileCount: number;
  templateCount: number;
  kernelCount: number;
  onOpenCommandPalette: () => void;
  onStopAll: () => void;
}

export const Sidebar = memo(function Sidebar({
  activeTab,
  onSelectTab,
  apiInfo,
  profileCount,
  templateCount,
  kernelCount,
  onOpenCommandPalette,
  onStopAll,
}: SidebarProps) {
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    if (!apiInfo) return;
    await navigator.clipboard.writeText(apiInfo.api_url);
    setCopied(true);
    setTimeout(() => setCopied(false), 1500);
  };

  const navItems: Array<{
    id: NavTab;
    label: string;
    icon: typeof Layers;
    count: number;
    shortcut: string;
  }> = [
    { id: "profiles", label: "环境列表", icon: Layers, count: profileCount, shortcut: "1" },
    {
      id: "templates",
      label: "环境模板",
      icon: LayoutTemplate,
      count: templateCount,
      shortcut: "2",
    },
    { id: "kernels", label: "内核管理", icon: Cpu, count: kernelCount, shortcut: "3" },
  ];

  const runningCount = apiInfo?.running_count ?? 0;

  return (
    <aside
      className="flex flex-col justify-between w-56 shrink-0 border-r select-none"
      style={{
        backgroundColor: "var(--surface-1)",
        borderColor: "var(--hairline)",
      }}
    >
      <div>
        <div
          className="flex items-center gap-2.5 px-4 h-14 border-b"
          style={{ borderColor: "var(--hairline)" }}
        >
          <svg
            width="22"
            height="22"
            viewBox="0 0 24 24"
            fill="none"
            aria-hidden="true"
          >
            <rect width="24" height="24" rx="6" fill="#5e6ad2" />
            <path
              d="M7 7.5L12 17L17 7.5"
              stroke="#f7f8f8"
              strokeWidth="2.2"
              strokeLinecap="round"
              strokeLinejoin="round"
            />
          </svg>
          <span className="text-sm font-semibold tracking-tight text-[#f7f8f8]">
            Veil Browser
          </span>
        </div>

        <div className="px-2.5 pt-2.5">
          <button
            type="button"
            onClick={onOpenCommandPalette}
            className="w-full flex items-center justify-between gap-2 px-2.5 py-1.5 rounded-lg border text-[12px] text-[#8a8f98] hover:text-[#f7f8f8] hover:border-[#34343a] transition-[border-color,color,background-color] duration-120 cursor-pointer"
            style={{
              backgroundColor: "var(--surface-2)",
              borderColor: "var(--hairline)",
            }}
          >
            <span className="flex items-center gap-2 truncate">
              <Search className="w-3.5 h-3.5 shrink-0" />
              <span>命令面板</span>
            </span>
            <kbd className="veil-kbd">Ctrl K</kbd>
          </button>
        </div>

        <nav className="p-2.5 flex flex-col gap-1" aria-label="主导航">
          {navItems.map(({ id, label, icon: Icon, count, shortcut }) => {
            const active = activeTab === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => onSelectTab(id)}
                className="group flex items-center justify-between px-3 py-2 rounded-lg text-[13px] font-medium transition-[background-color,color] duration-120 text-left cursor-pointer"
                style={{
                  backgroundColor: active ? "var(--surface-3)" : "transparent",
                  color: active ? "var(--ink)" : "var(--ink-subtle)",
                }}
                title={`${label} (快捷键 ${shortcut})`}
              >
                <span className="flex items-center gap-2.5">
                  <Icon className="w-4 h-4" />
                  <span>{label}</span>
                </span>
                <span
                  className="font-mono-code tabular-nums text-[11px] px-1.5 py-0.5 rounded"
                  style={{
                    backgroundColor: active
                      ? "var(--surface-4)"
                      : "var(--surface-2)",
                    color: active ? "var(--ink-muted)" : "var(--ink-tertiary)",
                  }}
                >
                  {count}
                </span>
              </button>
            );
          })}
        </nav>
      </div>

      <div
        className="veil-panel p-3 m-2.5 rounded-lg border"
        style={{
          backgroundColor: "var(--surface-2)",
          borderColor: "var(--hairline)",
        }}
      >
        <div className="flex items-center justify-between text-[11px] text-[#8a8f98] mb-1.5">
          <span className="flex items-center gap-1.5">
            <span
              className="inline-block w-1.5 h-1.5 rounded-full"
              style={{ backgroundColor: "var(--success)" }}
            />
            Local API
          </span>
          <span className="flex items-center gap-1.5 tabular-nums">
            <span className={runningCount > 0 ? "text-[#27a644] font-medium" : ""}>
              {runningCount} 运行中
            </span>
            {runningCount > 0 && (
              <button
                type="button"
                onClick={onStopAll}
                className="p-0.5 rounded hover:bg-[#191a1b] text-[#e5484d] cursor-pointer"
                title="停止全部运行中实例"
                aria-label="停止全部运行中实例"
              >
                <Square className="w-2.5 h-2.5 fill-current" />
              </button>
            )}
          </span>
        </div>

        <div className="flex items-center justify-between gap-2">
          <code className="font-mono-code text-[11px] text-[#d0d6e0] truncate">
            {apiInfo?.api_url ?? "http://127.0.0.1:47890"}
          </code>
          <button
            type="button"
            onClick={handleCopy}
            className="p-1 rounded hover:bg-[#191a1b] text-[#8a8f98] hover:text-[#f7f8f8] cursor-pointer"
            aria-label="复制 API 地址"
          >
            {copied ? (
              <Check className="w-3.5 h-3.5 text-[#27a644]" />
            ) : (
              <Copy className="w-3.5 h-3.5" />
            )}
          </button>
        </div>
      </div>
    </aside>
  );
});
