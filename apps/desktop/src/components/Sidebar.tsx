import { Check, Copy, Cpu, Layers, LayoutTemplate } from "lucide-react";
import { useState } from "react";
import type { ApiInfo } from "../types";

export type NavTab = "profiles" | "templates" | "kernels";

interface SidebarProps {
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  apiInfo: ApiInfo | null;
  profileCount: number;
  templateCount: number;
  kernelCount: number;
}

export function Sidebar({
  activeTab,
  onSelectTab,
  apiInfo,
  profileCount,
  templateCount,
  kernelCount,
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
  }> = [
    { id: "profiles", label: "环境列表", icon: Layers, count: profileCount },
    {
      id: "templates",
      label: "环境模板",
      icon: LayoutTemplate,
      count: templateCount,
    },
    { id: "kernels", label: "内核管理", icon: Cpu, count: kernelCount },
  ];

  return (
    <aside
      className="flex flex-col justify-between w-56 shrink-0 border-r"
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

        <nav className="p-2.5 flex flex-col gap-1" aria-label="主导航">
          {navItems.map(({ id, label, icon: Icon, count }) => {
            const active = activeTab === id;
            return (
              <button
                key={id}
                type="button"
                onClick={() => onSelectTab(id)}
                className="flex items-center justify-between px-3 py-2 rounded-lg text-[13px] font-medium transition-colors text-left cursor-pointer"
                style={{
                  backgroundColor: active ? "var(--surface-3)" : "transparent",
                  color: active ? "var(--ink)" : "var(--ink-subtle)",
                }}
              >
                <span className="flex items-center gap-2.5">
                  <Icon className="w-4 h-4" />
                  <span>{label}</span>
                </span>
                <span
                  className="font-mono-code text-[11px] px-1.5 py-0.5 rounded"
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
        className="p-3 m-2.5 rounded-lg border"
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
          <span>{apiInfo?.running_count ?? 0} 运行中</span>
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
}
