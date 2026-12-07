import { CheckCircle2, Info, X, XCircle } from "lucide-react";

export interface ToastItem {
  id: number;
  kind: "success" | "error" | "info";
  message: string;
}

interface ToastContainerProps {
  items: ToastItem[];
  onDismiss: (id: number) => void;
}

export function ToastContainer({ items, onDismiss }: ToastContainerProps) {
  if (items.length === 0) return null;

  return (
    <div
      aria-live="polite"
      className="fixed bottom-4 right-4 z-50 flex flex-col gap-2 max-w-sm pointer-events-none"
    >
      {items.map((item) => {
        const Icon =
          item.kind === "success"
            ? CheckCircle2
            : item.kind === "error"
            ? XCircle
            : Info;
        const iconColor =
          item.kind === "success"
            ? "#27a644"
            : item.kind === "error"
            ? "#e5484d"
            : "#828fff";

        return (
          <div
            key={item.id}
            className="veil-panel pointer-events-auto flex items-center justify-between gap-2.5 px-3.5 py-2.5 rounded-lg border shadow-2xl text-[12px]"
            style={{
              backgroundColor: "var(--surface-3)",
              borderColor: "var(--hairline-strong)",
              color: "var(--ink)",
            }}
          >
            <span className="flex items-center gap-2 min-w-0">
              <Icon className="w-4 h-4 shrink-0" style={{ color: iconColor }} />
              <span className="leading-snug truncate">{item.message}</span>
            </span>
            <button
              type="button"
              onClick={() => onDismiss(item.id)}
              className="p-0.5 rounded text-[#62666d] hover:text-[#f7f8f8] cursor-pointer shrink-0"
              aria-label="关闭提示"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          </div>
        );
      })}
    </div>
  );
}
