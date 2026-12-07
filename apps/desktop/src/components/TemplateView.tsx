import { Pencil, Plus, Sparkles, Trash2, Zap } from "lucide-react";
import { memo, useMemo, useState } from "react";
import type { ProfileTemplate } from "../types";

interface TemplateViewProps {
  templates: ProfileTemplate[];
  busyId: string | null;
  onCreateTemplateClick: () => void;
  onEditTemplateClick: (tpl: ProfileTemplate) => void;
  onDeleteTemplateClick: (id: string) => void;
  onQuickCreateProfile: (tpl: ProfileTemplate) => void;
  onApplyToNewProfile: (tpl: ProfileTemplate) => void;
}

type FilterScope = "all" | "builtin" | "custom";

export const TemplateView = memo(function TemplateView({
  templates,
  busyId,
  onCreateTemplateClick,
  onEditTemplateClick,
  onDeleteTemplateClick,
  onQuickCreateProfile,
  onApplyToNewProfile,
}: TemplateViewProps) {
  const [scope, setScope] = useState<FilterScope>("all");

  const filtered = useMemo(() => {
    return templates.filter((t) => {
      if (scope === "builtin") return t.is_builtin;
      if (scope === "custom") return !t.is_builtin;
      return true;
    });
  }, [templates, scope]);

  return (
    <section className="flex flex-col gap-4 h-full overflow-hidden">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <h1 className="text-base font-semibold text-[#f7f8f8] tracking-tight">
            环境模板
          </h1>
          <div className="flex items-center gap-1 p-1 rounded-full bg-[#0f1011] border border-[#23252a]">
            {(
              [
                { id: "all", label: "全部" },
                { id: "builtin", label: "内置预设" },
                { id: "custom", label: "自定义" },
              ] as const
            ).map(({ id, label }) => {
              const active = scope === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => setScope(id)}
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
          onClick={onCreateTemplateClick}
          className="veil-btn-primary inline-flex items-center gap-1.5"
        >
          <Plus className="w-4 h-4" />
          <span>新建模板</span>
        </button>
      </div>

      <div className="flex-1 overflow-y-auto pr-1">
        <div className="grid grid-cols-1 md:grid-cols-2 xl:grid-cols-3 gap-3.5">
          {filtered.map((tpl) => {
            const isBusy = busyId === tpl.id;
            const proxyLabel =
              tpl.proxy.protocol === "direct"
                ? "直连"
                : `${tpl.proxy.protocol.toUpperCase()} ${tpl.proxy.host}:${tpl.proxy.port}`;

            return (
              <article
                key={tpl.id}
                className="p-4 rounded-xl border flex flex-col justify-between gap-4 transition-colors hover:border-[#34343a]"
                style={{
                  backgroundColor: "var(--surface-1)",
                  borderColor: "var(--hairline)",
                }}
              >
                <div className="flex flex-col gap-2">
                  <div className="flex items-start justify-between gap-2">
                    <div className="min-w-0">
                      <div className="flex items-center gap-2">
                        <h2 className="text-[14px] font-medium text-[#f7f8f8] truncate">
                          {tpl.name}
                        </h2>
                        <span
                          className="shrink-0 text-[10px] px-2 py-0.5 rounded-full"
                          style={{
                            backgroundColor: tpl.is_builtin
                              ? "rgba(94, 106, 210, 0.16)"
                              : "var(--surface-3)",
                            color: tpl.is_builtin ? "#828fff" : "var(--ink-muted)",
                          }}
                        >
                          {tpl.is_builtin ? "预设" : "自定义"}
                        </span>
                      </div>
                      {tpl.description && (
                        <p className="text-[12px] text-[#8a8f98] mt-1 line-clamp-2">
                          {tpl.description}
                        </p>
                      )}
                    </div>

                    {!tpl.is_builtin && (
                      <div className="flex items-center gap-1 shrink-0">
                        <button
                          type="button"
                          onClick={() => onEditTemplateClick(tpl)}
                          className="veil-btn-secondary p-1.5"
                          aria-label={`编辑模板 ${tpl.name}`}
                        >
                          <Pencil className="w-3.5 h-3.5" />
                        </button>
                        <button
                          type="button"
                          onClick={() => onDeleteTemplateClick(tpl.id)}
                          className="veil-btn-secondary p-1.5 hover:text-[#e5484d]"
                          aria-label={`删除模板 ${tpl.name}`}
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    )}
                  </div>

                  <div className="flex flex-wrap gap-1.5 pt-1 font-mono-code text-[11px] text-[#d0d6e0]">
                    <span className="px-2 py-0.5 rounded bg-[#141516] border border-[#23252a]">
                      {tpl.os.toUpperCase()}
                    </span>
                    <span className="px-2 py-0.5 rounded bg-[#141516] border border-[#23252a]">
                      {tpl.timezone}
                    </span>
                    <span className="px-2 py-0.5 rounded bg-[#141516] border border-[#23252a]">
                      {proxyLabel}
                    </span>
                    {tpl.group_name && (
                      <span className="px-2 py-0.5 rounded bg-[#141516] border border-[#23252a]">
                        {tpl.group_name}
                      </span>
                    )}
                  </div>

                  {tpl.start_url && (
                    <div className="font-mono-code text-[11px] text-[#62666d] truncate">
                      {tpl.start_url}
                    </div>
                  )}
                </div>

                <div className="flex items-center gap-2 pt-2 border-t border-[#23252a]">
                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={() => onQuickCreateProfile(tpl)}
                    className="veil-btn-primary flex-1 inline-flex items-center justify-center gap-1.5 py-1.5 disabled:opacity-50"
                  >
                    <Zap className="w-3.5 h-3.5" />
                    <span>{isBusy ? "生成中..." : "一键创建"}</span>
                  </button>
                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={() => onApplyToNewProfile(tpl)}
                    className="veil-btn-secondary inline-flex items-center justify-center gap-1.5 py-1.5"
                  >
                    <Sparkles className="w-3.5 h-3.5" />
                    <span>微调新建</span>
                  </button>
                </div>
              </article>
            );
          })}
        </div>
      </div>
    </section>
  );
});
